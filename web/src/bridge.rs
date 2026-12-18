//! Per-browser `str0m` WebRTC <-> OpenDisplay loopback TCP bridge (`11-BROWSER.md`).

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::rtp::Extension;
use str0m::{Candidate, Event, Input, Output, Rtc, RtcConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{mpsc, oneshot, Mutex};
use tracing::{debug, info, warn};

/// Selected H.264 profile negotiated between browser capabilities and sender (`11-BROWSER.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NegotiatedProfile {
    High,
    Main,
    Baseline,
}

impl NegotiatedProfile {
    /// High (`64`) if browser lists it, else Main (`4d`), else Constrained Baseline (`42e0`).
    pub fn choose(browser_h264: &[String]) -> Self {
        let lower: Vec<String> = browser_h264
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if lower.iter().any(|p| p.starts_with("64")) {
            Self::High
        } else if lower.iter().any(|p| p.starts_with("4d")) {
            Self::Main
        } else {
            Self::Baseline
        }
    }

    pub fn profile_level_id(self) -> u32 {
        match self {
            Self::High => 0x64001f,
            Self::Main => 0x4d001f,
            Self::Baseline => 0x42e01f,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Main => "main",
            Self::Baseline => "baseline",
        }
    }
}

/// Estimate physical dimensions in mm from browser kind and CSS pixels (`11-BROWSER.md`).
pub fn estimate_mm(kind: &str, px_w: u32, px_h: u32, dpr: f64) -> (u32, u32) {
    let dpr = if dpr.is_finite() && dpr > 0.2 { dpr } else { 1.0 };
    let css_w = (px_w as f64) / dpr;
    let css_h = (px_h as f64) / dpr;
    let ppi = match kind.to_ascii_lowercase().as_str() {
        "mac" => 128.0,
        "ipad" => 132.0,
        "iphone" | "phone" => 160.0,
        _ => 110.0, // Chromebook, laptop, tablet fallback
    };
    let mm_w = ((css_w / ppi) * 25.4).round().clamp(80.0, 1200.0) as u32;
    let mm_h = ((css_h / ppi) * 25.4).round().clamp(60.0, 900.0) as u32;
    (mm_w, mm_h)
}

/// Strip optional OpenDisplay JSON telemetry header before the first Annex-B 4-byte start code (`00 00 00 01`).
pub fn extract_annex_b(frame: &[u8]) -> (&[u8], Option<u64>) {
    let mut cap_us = None;
    for i in 0..frame.len().saturating_sub(3) {
        if frame[i] == 0 && frame[i + 1] == 0 && frame[i + 2] == 0 && frame[i + 3] == 1 {
            if i > 0 {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&frame[..i]) {
                    cap_us = v.get("cap").and_then(|c| c.as_u64());
                }
            }
            return (&frame[i..], cap_us);
        }
    }
    (frame, None)
}

/// Events emitted from a browser bridge back to the engine.
#[derive(Debug, Clone)]
pub enum BridgeNotification {
    Connected {
        id: String,
    },
    Delay {
        id: String,
        delay_ms: u32,
        shown: u64,
    },
    ScaleChanged {
        id: String,
        scale: u32,
    },
    BrowserSilent {
        id: String,
    },
    Closed {
        id: String,
    },
}

/// Commands pushed into a running browser bridge task.
pub enum BridgeCmd {
    SetAnswer {
        answer_sdp: String,
        reply: oneshot::Sender<Result<()>>,
    },
    UdpPacket {
        from: SocketAddr,
        to: SocketAddr,
        data: Vec<u8>,
    },
    Stop,
}

pub struct BrowserPeerInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub width: u32,
    pub height: u32,
    pub dpr: f64,
    pub profile: NegotiatedProfile,
    pub loopback_addr: SocketAddr,
    pub offer_sdp: String,
    pub cmd_tx: mpsc::Sender<BridgeCmd>,
}

/// Multiplexer sharing a single UDP socket (`9014`) across all active browser WebRTC sessions.
pub struct UdpMux {
    pub socket: Arc<UdpSocket>,
    pub local_addr: SocketAddr,
    peers: Arc<Mutex<Vec<(String, mpsc::Sender<BridgeCmd>)>>>,
}

impl UdpMux {
    pub async fn bind(port: u16) -> Result<Arc<Self>> {
        let sock = Arc::new(
            UdpSocket::bind(("0.0.0.0", port))
                .await
                .with_context(|| format!("bind WebRTC UDP port {port}"))?,
        );
        let local_addr = sock.local_addr()?;
        let peers: Arc<Mutex<Vec<(String, mpsc::Sender<BridgeCmd>)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let mux = Arc::new(Self {
            socket: sock.clone(),
            local_addr,
            peers: peers.clone(),
        });

        // Background UDP receive demux loop
        tokio::spawn(async move {
            let mut buf = vec![0u8; 65536];
            loop {
                match sock.recv_from(&mut buf).await {
                    Ok((n, from)) => {
                        let data = buf[..n].to_vec();
                        let mut guard = peers.lock().await;
                        guard.retain(|(_, tx)| !tx.is_closed());
                        for (_, tx) in guard.iter() {
                            let _ = tx.try_send(BridgeCmd::UdpPacket {
                                from,
                                to: local_addr,
                                data: data.clone(),
                            });
                        }
                    }
                    Err(e) => {
                        debug!("UDP mux stopped: {e}");
                        break;
                    }
                }
            }
        });

        Ok(mux)
    }

    pub async fn register(&self, id: String, tx: mpsc::Sender<BridgeCmd>) {
        let mut g = self.peers.lock().await;
        g.retain(|(existing, t)| existing != &id && !t.is_closed());
        g.push((id, tx));
    }

    pub async fn unregister(&self, id: &str) {
        self.peers.lock().await.retain(|(existing, _)| existing != id);
    }
}

/// Create and spawn a new browser WebRTC <-> OpenDisplay loopback TCP bridge.
pub async fn spawn_browser_bridge(
    id: String,
    name: String,
    kind: String,
    width: u32,
    height: u32,
    dpr: f64,
    browser_h264: &[String],
    lan_ips: &[IpAddr],
    mux: Arc<UdpMux>,
    notif_tx: mpsc::UnboundedSender<BridgeNotification>,
) -> Result<BrowserPeerInfo> {
    let profile = NegotiatedProfile::choose(browser_h264);
    let now = Instant::now();

    let mut cfg = RtcConfig::new()
        .set_ice_lite(true)
        .clear_codecs()
        .enable_h264(true);
    // Request playout-delay / abs-send-time extensions for zero jitter-buffer latency (`11-BROWSER.md`)
    cfg = cfg.set_extension(1, Extension::AbsoluteSendTime);

    let mut rtc = cfg.build(now);
    let udp_port = mux.local_addr.port();
    let mut local_cands: Vec<SocketAddr> = lan_ips
        .iter()
        .map(|ip| SocketAddr::new(*ip, udp_port))
        .collect();
    if local_cands.is_empty() {
        local_cands.push(SocketAddr::from(([127, 0, 0, 1], udp_port)));
    }
    for &addr in &local_cands {
        if let Ok(cand) = Candidate::host(addr, Protocol::Udp) {
            rtc.add_local_candidate(cand);
        }
    }

    let mut api = rtc.sdp_api();
    let mid = api.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let ptr_ch = api.add_channel_with_config(ChannelConfig {
        label: "pointer".into(),
        ordered: false,
        reliability: Reliability::MaxRetransmits { retransmits: 0 },
        negotiated: None,
        protocol: String::new(),
    });
    let ctrl_ch = api.add_channel("control".into());
    let (offer, pending) = api.apply().context("create WebRTC SDP offer")?;
    let offer_sdp = offer.to_sdp_string();

    // Open loopback OpenDisplay TCP listener for the engine to dial as a normal screen
    let tcp_listener = TcpListener::bind("127.0.0.1:0").await?;
    let loopback_addr = tcp_listener.local_addr()?;

    let (cmd_tx, cmd_rx) = mpsc::channel::<BridgeCmd>(256);
    mux.register(id.clone(), cmd_tx.clone()).await;

    let info = BrowserPeerInfo {
        id: id.clone(),
        name: name.clone(),
        kind: kind.clone(),
        width,
        height,
        dpr,
        profile,
        loopback_addr,
        offer_sdp,
        cmd_tx,
    };

    tokio::spawn(run_bridge_loop(
        id,
        width,
        height,
        dpr,
        profile,
        local_cands,
        rtc,
        Some(pending),
        mid,
        ptr_ch,
        ctrl_ch,
        tcp_listener,
        mux,
        cmd_rx,
        notif_tx,
    ));

    Ok(info)
}

#[allow(clippy::too_many_arguments)]
async fn run_bridge_loop(
    id: String,
    width: u32,
    height: u32,
    dpr: f64,
    profile: NegotiatedProfile,
    local_cands: Vec<SocketAddr>,
    mut rtc: Rtc,
    mut pending: Option<str0m::change::SdpPendingOffer>,
    mid: Mid,
    ptr_ch: ChannelId,
    ctrl_ch: ChannelId,
    tcp_listener: TcpListener,
    mux: Arc<UdpMux>,
    mut cmd_rx: mpsc::Receiver<BridgeCmd>,
    notif_tx: mpsc::UnboundedSender<BridgeNotification>,
) {
    // Channel for frames coming from OpenDisplay TCP sender -> WebRTC (bounded to 2 for backpressure, `11-BROWSER.md`)
    let (vid_tx, mut vid_rx) = mpsc::channel::<(Vec<u8>, Option<u64>)>(2);
    // Channel for cursor JSON coming from OpenDisplay TCP sender -> WebRTC `pointer` channel
    let (cur_tx, mut cur_rx) = mpsc::channel::<String>(32);
    // Channel for control messages going WebRTC -> OpenDisplay TCP sender (`kf`, `touch`, `scroll`, `pencil`, `key`, `closing`)
    let (od_ctrl_tx, mut od_ctrl_rx) = mpsc::unbounded_channel::<String>();

    let od_id = id.clone();
    let tcp_task = tokio::spawn(async move {
        let Ok((mut stream, _)) = tcp_listener.accept().await else {
            return;
        };
        let _ = stream.set_nodelay(true);
        // Send OpenDisplay protocol 3 `hello` describing this browser screen
        let hello = serde_json::json!({
            "type": "hello",
            "pv": 3,
            "id": od_id,
            "pixelsWide": width.max(640),
            "pixelsHigh": height.max(360),
            "scale": dpr.max(1.0),
            "codecs": ["h264"],
            "h264Profile": profile.as_str(),
            "panel": {
                "pixelsWide": width.max(640),
                "pixelsHigh": height.max(360),
                "scale": dpr.max(1.0),
                "refreshRates": [60]
            },
            "videoCaps": [{
                "codec": "h264",
                "profile": profile.as_str(),
                "maxWide": width.max(640),
                "maxHigh": height.max(360),
                "maxFps": 60
            }]
        });
        let hello_bytes = hello.to_string().into_bytes();
        let mut init_pkt = Vec::with_capacity(5 + hello_bytes.len());
        init_pkt.push(0x01);
        init_pkt.extend_from_slice(&(hello_bytes.len() as u32).to_be_bytes());
        init_pkt.extend_from_slice(&hello_bytes);
        if stream.write_all(&init_pkt).await.is_err() {
            return;
        }

        let (mut rd, mut wr) = stream.into_split();
        let writer_task = tokio::spawn(async move {
            while let Some(json) = od_ctrl_rx.recv().await {
                let bytes = json.into_bytes();
                let mut pkt = Vec::with_capacity(5 + bytes.len());
                pkt.push(0x01);
                pkt.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                pkt.extend_from_slice(&bytes);
                if wr.write_all(&pkt).await.is_err() {
                    break;
                }
            }
        });

        let mut hdr = [0u8; 5];
        loop {
            if rd.read_exact(&mut hdr).await.is_err() {
                break;
            }
            let tag = hdr[0];
            let len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
            if len > 16 * 1024 * 1024 {
                break;
            }
            let mut body = vec![0u8; len];
            if rd.read_exact(&mut body).await.is_err() {
                break;
            }
            match tag {
                0x01 => {
                    // Control message from OpenDisplay sender (`ping`, `cursor`, `cursorImg`, `welcome`)
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) {
                        match v.get("type").and_then(|t| t.as_str()) {
                            Some("ping") => {
                                let seq = v.get("seq").and_then(|s| s.as_u64()).unwrap_or(0);
                                let _ = cur_tx.try_send(format!(r#"{{"_pong":{seq}}}"#));
                            }
                            Some("cursor") => {
                                let _ = cur_tx.try_send(String::from_utf8_lossy(&body).into_owned());
                            }
                            _ => {}
                        }
                    }
                }
                0x02 => {
                    // Video frame (strip JSON telemetry prefix before Annex B start code)
                    let (annex, cap_us) = extract_annex_b(&body);
                    // Backpressure: if >2 pictures wait, `send().await` slows reading from the engine (`11-BROWSER.md`)
                    if vid_tx.send((annex.to_vec(), cap_us)).await.is_err() {
                        break;
                    }
                }
                _ => {}
            }
        }
        writer_task.abort();
    });

    let start_instant = Instant::now();
    let mut negotiated_pt: Option<Pt> = None;
    let mut ice_connected = false;
    let mut first_video_sent_at: Option<Instant> = None;
    let mut browser_shown_frames: u64 = 0;
    let mut tried_baseline_fallback = false;
    let mut raised_silent = false;
    let mut clock_tick = tokio::time::interval(Duration::from_secs(2));
    let mut frame_seq: u64 = 0;

    loop {
        // Drain str0m outputs until Timeout
        let timeout = loop {
            match rtc.poll_output() {
                Ok(Output::Timeout(t)) => break t,
                Ok(Output::Transmit(tx)) => {
                    let _ = mux.socket.send_to(&tx.contents, tx.destination).await;
                }
                Ok(Output::Event(ev)) => match ev {
                    Event::IceConnectionStateChange(st) => {
                        debug!("browser {id} ICE state: {st:?}");
                        if matches!(
                            st,
                            str0m::IceConnectionState::Connected
                                | str0m::IceConnectionState::Completed
                        ) && !ice_connected
                        {
                            ice_connected = true;
                            let _ = notif_tx.send(BridgeNotification::Connected { id: id.clone() });
                            // Request initial keyframe upon joining (`11-BROWSER.md`)
                            let _ = od_ctrl_tx.send(r#"{"type":"kf"}"#.into());
                        } else if matches!(st, str0m::IceConnectionState::Disconnected) {
                            let _ = od_ctrl_tx.send(r#"{"type":"closing"}"#.into());
                        }
                    }
                    Event::KeyframeRequest(_) => {
                        let _ = od_ctrl_tx.send(r#"{"type":"kf"}"#.into());
                    }
                    Event::ChannelData(cd) => {
                        if cd.id == ctrl_ch {
                            if let Ok(txt) = std::str::from_utf8(&cd.data) {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt) {
                                    match v.get("type").and_then(|t| t.as_str()) {
                                        Some("videoStats") => {
                                            if let Some(s) = v.get("shown").and_then(|x| x.as_u64()) {
                                                browser_shown_frames = s;
                                            }
                                            if let Some(d) =
                                                v.get("displayLagMs").and_then(|x| x.as_u64())
                                            {
                                                let _ = notif_tx.send(BridgeNotification::Delay {
                                                    id: id.clone(),
                                                    delay_ms: d as u32,
                                                    shown: browser_shown_frames,
                                                });
                                            }
                                        }
                                        Some("clockPong") => {
                                            if let Some(s) = v.get("shown").and_then(|x| x.as_u64()) {
                                                browser_shown_frames = s;
                                            }
                                        }
                                        Some("scale") => {
                                            if let Some(sc) =
                                                v.get("scale").and_then(|x| x.as_u64())
                                            {
                                                let _ = notif_tx.send(
                                                    BridgeNotification::ScaleChanged {
                                                        id: id.clone(),
                                                        scale: sc as u32,
                                                    },
                                                );
                                            }
                                        }
                                        Some("closing") => {
                                            let _ = od_ctrl_tx.send(r#"{"type":"closing"}"#.into());
                                            let _ = notif_tx
                                                .send(BridgeNotification::Closed { id: id.clone() });
                                            tcp_task.abort();
                                            mux.unregister(&id).await;
                                            return;
                                        }
                                        _ => {
                                            // Forward touch, scroll, pencil, proximity, key directly to OpenDisplay sender
                                            let _ = od_ctrl_tx.send(txt.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                },
                Err(e) => {
                    warn!("str0m error for {id}: {e}");
                    break Instant::now() + Duration::from_secs(1);
                }
            }
        };

        // Check 3-second silent browser rule (`11-BROWSER.md`)
        if let Some(t0) = first_video_sent_at {
            if browser_shown_frames == 0 && t0.elapsed() >= Duration::from_secs(3) {
                if !tried_baseline_fallback {
                    tried_baseline_fallback = true;
                    // Ask sender for Constrained Baseline at 1920x1200 once
                    let _ = od_ctrl_tx.send(
                        r#"{"type":"kf","profile":"baseline","maxWide":1920,"maxHigh":1200}"#.into(),
                    );
                    first_video_sent_at = Some(Instant::now());
                } else if !raised_silent {
                    raised_silent = true;
                    let _ = notif_tx.send(BridgeNotification::BrowserSilent { id: id.clone() });
                }
            }
        }

        let sleep_dur = timeout.saturating_duration_since(Instant::now());
        tokio::select! {
            _ = tokio::time::sleep(sleep_dur) => {
                let _ = rtc.handle_input(Input::Timeout(Instant::now()));
            }
            _ = clock_tick.tick() => {
                if ice_connected {
                    if let Some(mut ch) = rtc.channel(ctrl_ch) {
                        let ping = format!(r#"{{"type":"clockPing","t":{}}}"#, start_instant.elapsed().as_millis());
                        let _ = ch.write(false, ping.as_bytes());
                    }
                }
            }
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    BridgeCmd::SetAnswer { answer_sdp, reply } => {
                        let res = match str0m::change::SdpAnswer::from_sdp_string(&answer_sdp) {
                            Ok(ans) => {
                                if let Some(pend) = pending.take() {
                                    rtc.sdp_api()
                                        .accept_answer(pend, ans)
                                        .map_err(|e| anyhow::anyhow!("accept_answer: {e}"))
                                } else {
                                    Err(anyhow::anyhow!("no pending SDP offer"))
                                }
                            }
                            Err(e) => Err(anyhow::anyhow!("parse answer SDP: {e}")),
                        };
                        if res.is_ok() {
                            if let Some(w) = rtc.writer(mid) {
                                // Pick payload type matching the negotiated profile (or first H.264 PT)
                                let want = profile.profile_level_id();
                                negotiated_pt = w
                                    .payload_params()
                                    .find(|p| p.spec().format.profile_level_id == Some(want))
                                    .or_else(|| w.payload_params().next())
                                    .map(|p| p.pt());
                                info!("browser {id} negotiated H.264 profile {:?} PT {:?}", profile, negotiated_pt);
                            }
                        }
                        let _ = reply.send(res);
                    }
                    BridgeCmd::UdpPacket { from, to, data } => {
                        // Match against configured ICE host candidate addresses (Windows binds 0.0.0.0)
                        let mut delivered = false;
                        for &cand_addr in &local_cands {
                            if let Ok(recv) = Receive::new(Protocol::Udp, from, cand_addr, &data) {
                                let input = Input::Receive(Instant::now(), recv);
                                if rtc.accepts(&input) {
                                    let _ = rtc.handle_input(input);
                                    delivered = true;
                                    break;
                                }
                            }
                        }
                        if !delivered {
                            if let Ok(recv) = Receive::new(Protocol::Udp, from, to, &data) {
                                let input = Input::Receive(Instant::now(), recv);
                                if rtc.accepts(&input) {
                                    let _ = rtc.handle_input(input);
                                }
                            }
                        }
                    }
                    BridgeCmd::Stop => {
                        let _ = od_ctrl_tx.send(r#"{"type":"closing"}"#.into());
                        break;
                    }
                }
            }
            Some((annex_b, cap_us)) = vid_rx.recv() => {
                if ice_connected {
                    if let (Some(pt), Some(w)) = (negotiated_pt, rtc.writer(mid)) {
                        let now = Instant::now();
                        let ts90k = cap_us
                            .map(|u| (u * 90) / 1000)
                            .unwrap_or_else(|| {
                                frame_seq += 1;
                                (start_instant.elapsed().as_micros() as u64 * 90) / 1000
                            });
                        let media_time = MediaTime::new(ts90k, Frequency::NINETY_KHZ);
                        if w.write(pt, now, media_time, annex_b).is_ok() && first_video_sent_at.is_none() {
                            first_video_sent_at = Some(now);
                        }
                    }
                }
            }
            Some(cur_json) = cur_rx.recv() => {
                if cur_json.contains("\"_pong\"") {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&cur_json) {
                        let seq = v["_pong"].as_u64().unwrap_or(0);
                        let _ = od_ctrl_tx.send(format!(r#"{{"type":"pong","seq":{seq}}}"#));
                    }
                } else if ice_connected {
                    if let Some(mut ch) = rtc.channel(ptr_ch) {
                        let _ = ch.write(false, cur_json.as_bytes());
                    }
                }
            }
        }
    }

    tcp_task.abort();
    mux.unregister(&id).await;
    let _ = notif_tx.send(BridgeNotification::Closed { id });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_profile_negotiation_prefers_high_then_main_then_baseline() {
        assert_eq!(
            NegotiatedProfile::choose(&["42e01f".into(), "64001f".into()]),
            NegotiatedProfile::High
        );
        // Chrome with --disable-accelerated-video-decode omits High (64*)
        assert_eq!(
            NegotiatedProfile::choose(&["4d001f".into(), "42e01f".into()]),
            NegotiatedProfile::Main
        );
        assert_eq!(
            NegotiatedProfile::choose(&["42e01f".into()]),
            NegotiatedProfile::Baseline
        );
    }

    #[test]
    fn strips_json_telemetry_header_before_annex_b() {
        let mut frame = br#"{"cap":1234567,"idr":true}"#.to_vec();
        frame.extend_from_slice(&[0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xe0]);
        let (annex, cap) = extract_annex_b(&frame);
        assert_eq!(cap, Some(1234567));
        assert_eq!(&annex[..5], &[0x00, 0x00, 0x00, 0x01, 0x67]);
    }

    #[test]
    fn estimates_mm_from_browser_kind_table() {
        let (w_mac, _) = estimate_mm("Mac", 2880, 1800, 2.0);
        assert!(w_mac > 250 && w_mac < 320); // ~286 mm (13-14" MacBook)
        let (w_ipad, _) = estimate_mm("iPad", 2388, 1668, 2.0);
        assert!(w_ipad > 210 && w_ipad < 260); // ~230 mm (11" iPad)
    }
}
