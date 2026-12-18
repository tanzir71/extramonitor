//! Live Milestone 7 browser E2E test harness:
//! Binds port 9013 (HTTP) and 9014 (WebRTC UDP) on the PC's real LAN IP,
//! auto-accepts browser `/ask` requests, streams a real Annex-B H.264 clip
//! over the OpenDisplay loopback TCP bridge, logs received touch/pointer events,
//! and supports cutting/reconnecting + clean shutdown.

use std::net::IpAddr;
use std::time::Duration;

use extramonitor_web::{WebConfig, WebEvent, WebServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

/// Split an Annex-B H.264 file with AUD (`00 00 00 01 09`) NAL units into individual access units.
fn split_access_units(data: &[u8]) -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    for i in 0..data.len().saturating_sub(4) {
        if data[i] == 0
            && data[i + 1] == 0
            && data[i + 2] == 0
            && data[i + 3] == 1
            && (data[i + 4] & 0x1f) == 9
        {
            starts.push(i);
        }
    }
    if starts.is_empty() {
        return vec![data.to_vec()];
    }
    let mut out = Vec::new();
    for w in starts.windows(2) {
        out.push(data[w[0]..w[1]].to_vec());
    }
    if let Some(&last) = starts.last() {
        out.push(data[last..].to_vec());
    }
    out
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let lan_ip: IpAddr = args
        .get(1)
        .expect("usage: e2e_harness <LAN_IP> <H264_CLIP_PATH> [DURATION_SECS] [CUT_AT_SECS]")
        .parse()?;
    let clip_path = args.get(2).expect("missing H264 clip path");
    let duration_secs: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20);
    let cut_at_secs: Option<u64> = args.get(4).and_then(|s| s.parse().ok());

    let clip_bytes = std::fs::read(clip_path)?;
    let frames = std::sync::Arc::new(split_access_units(&clip_bytes));
    println!(
        "HARNESS_INIT lan_ip={lan_ip} frames={} clip_bytes={}",
        frames.len(),
        clip_bytes.len()
    );

    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let cfg = WebConfig {
        computer_name: "Studio PC".into(),
        http_port: 9013,
        rtc_port: 9014,
        lan_ips: vec![lan_ip],
        local_host: Some("studio-pc.local".into()),
    };
    let srv = std::sync::Arc::new(WebServer::start(cfg, ev_tx).await?);
    println!("HARNESS_READY http={} rtc={}", srv.http_addr, srv.rtc_addr);

    let srv_ev = srv.clone();
    let frames_ev = frames.clone();
    let active_peer_id = std::sync::Arc::new(tokio::sync::Mutex::new(None::<String>));
    let active_peer_ev = active_peer_id.clone();

    tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            match ev {
                WebEvent::Ask {
                    ticket,
                    name,
                    kind,
                    number,
                    ..
                } => {
                    println!("EVENT_ASK name={name} kind={kind} number={number}");
                    let _ = srv_ev.answer_ticket(&ticket, true).await;
                }
                WebEvent::Joined {
                    id,
                    name,
                    profile,
                    loopback_addr,
                    ..
                } => {
                    println!(
                        "EVENT_JOINED id={id} name={name} profile={:?} loopback={loopback_addr}",
                        profile
                    );
                    *active_peer_ev.lock().await = Some(id.clone());
                    let frames_c = frames_ev.clone();
                    tokio::spawn(async move {
                        let Ok(sock) = TcpStream::connect(loopback_addr).await else {
                            return;
                        };
                        let _ = sock.set_nodelay(true);
                        let (mut rd, mut wr) = sock.into_split();

                        // Read control messages from bridge (hello + touch/key/kf)
                        tokio::spawn(async move {
                            let mut hdr = [0u8; 5];
                            while rd.read_exact(&mut hdr).await.is_ok() {
                                let len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
                                let mut body = vec![0u8; len];
                                if rd.read_exact(&mut body).await.is_err() {
                                    break;
                                }
                                let txt = String::from_utf8_lossy(&body);
                                if txt.contains("\"touch\"") || txt.contains("\"pencil\"") {
                                    println!("EVENT_INPUT {txt}");
                                }
                            }
                        });

                        // Stream valid Annex-B H.264 frames at 30 fps
                        let mut tick = tokio::time::interval(Duration::from_millis(33));
                        let mut idx = 0usize;
                        let t0 = std::time::Instant::now();
                        loop {
                            tick.tick().await;
                            let au = &frames_c[idx % frames_c.len()];
                            idx += 1;
                            let cap = t0.elapsed().as_micros() as u64;
                            let prefix = format!(r#"{{"cap":{cap}}}"#);
                            let total = prefix.len() + au.len();
                            let mut pkt = Vec::with_capacity(5 + total);
                            pkt.push(0x02);
                            pkt.extend_from_slice(&(total as u32).to_be_bytes());
                            pkt.extend_from_slice(prefix.as_bytes());
                            pkt.extend_from_slice(au);
                            if wr.write_all(&pkt).await.is_err() {
                                break;
                            }
                        }
                    });
                }
                WebEvent::Delay { id, delay_ms, shown } => {
                    println!("EVENT_DELAY id={id} delay_ms={delay_ms} shown={shown}");
                }
                WebEvent::Closed { id } => {
                    println!("EVENT_CLOSED id={id}");
                }
                _ => {}
            }
        }
    });

    if let Some(cut_s) = cut_at_secs {
        tokio::time::sleep(Duration::from_secs(cut_s)).await;
        if let Some(id) = active_peer_id.lock().await.clone() {
            println!("HARNESS_CUT_LINK id={id}");
            srv.stop_peer(&id).await;
        }
        tokio::time::sleep(Duration::from_secs(duration_secs.saturating_sub(cut_s))).await;
    } else {
        tokio::time::sleep(Duration::from_secs(duration_secs)).await;
    }

    println!("HARNESS_SHUTDOWN");
    srv.shutdown().await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    Ok(())
}
