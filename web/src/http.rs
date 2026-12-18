//! Hardened HTTP/1.1 server for port 9013 (`11-BROWSER.md` & `03-SECURITY.md`).
//!
//! Security properties enforced:
//! - Immediate close if first byte is `0x16` (HTTPS ClientHello -> instant HTTP fallback).
//! - Strict `Host` allowlist (LAN IPs and `<name>.local`, preventing DNS rebinding).
//! - Strict `Origin` validation on POST requests.
//! - CSP `default-src 'self'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'`,
//!   `Referrer-Policy: no-referrer`, `Cache-Control: no-store`.
//! - Single-use 16-byte random ticket, one pending question at a time, 3 refusals in 10 min -> 10 min block.
//! - 10-minute silent reconnect by WebRTC DTLS certificate fingerprint.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch, Mutex};
use tracing::{debug, warn};

use crate::bridge::{
    estimate_mm, spawn_browser_bridge, BridgeCmd, BridgeNotification, BrowserPeerInfo,
    NegotiatedProfile, UdpMux,
};

const PAGE_HTML: &str = include_str!("assets/index.html");
const PAGE_CSS: &str = include_str!("assets/app.css");
const PAGE_JS: &str = include_str!("assets/app.js");

const CSP: &str =
    "default-src 'self'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'";

#[derive(Debug, Clone)]
pub struct WebConfig {
    pub computer_name: String,
    pub http_port: u16,
    pub rtc_port: u16,
    pub lan_ips: Vec<IpAddr>,
    pub local_host: Option<String>,
}

/// High-level event sent from `extramonitor-web` to `extramonitord`.
#[derive(Debug, Clone)]
pub enum WebEvent {
    Ask {
        ticket: String,
        id: String,
        name: String,
        kind: String,
        number: String,
    },
    Joined {
        id: String,
        name: String,
        kind: String,
        px: (u32, u32),
        mm: (u32, u32),
        profile: NegotiatedProfile,
        loopback_addr: SocketAddr,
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AskBody {
    kind: String,
    w: u32,
    h: u32,
    dpr: f64,
    #[serde(default)]
    h264: Vec<String>,
    reconnect_print: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnswerBody {
    answer: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AskResp {
    ticket: String,
    number: String,
    computer_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_offer: Option<String>,
}

#[derive(Debug, Clone)]
enum TicketDecision {
    Waiting,
    Accepted { offer: String },
    Rejected,
}

struct PendingTicket {
    id: String,
    name: String,
    kind: String,
    w: u32,
    h: u32,
    dpr: f64,
    h264: Vec<String>,
    decision_tx: watch::Sender<TicketDecision>,
    decision_rx: watch::Receiver<TicketDecision>,
    peer: Option<BrowserPeerInfo>,
    created_at: Instant,
}

struct SharedState {
    cfg: WebConfig,
    offering: bool,
    pending: HashMap<String, PendingTicket>,
    active_peers: HashMap<String, mpsc::Sender<BridgeCmd>>,
    /// Count of browser names per kind for "Mac", "Mac 2", etc. (`11-BROWSER.md`)
    name_counts: HashMap<String, u32>,
    /// Remembered DTLS fingerprints valid for 10 min silent reconnect (`03-SECURITY.md`)
    reconnect_prints: HashMap<String, (String, Instant)>,
    /// Recent refusal timestamps for 3-in-10-min rate limiting
    refusals: Vec<Instant>,
    blocked_until: Option<Instant>,
    mux: Arc<UdpMux>,
    event_tx: mpsc::UnboundedSender<WebEvent>,
    notif_tx: mpsc::UnboundedSender<BridgeNotification>,
}

impl SharedState {
    fn is_host_allowed(&self, host_header: &str) -> bool {
        let host = host_header.trim().to_ascii_lowercase();
        let host_no_port = host.split(':').next().unwrap_or("");
        for ip in &self.cfg.lan_ips {
            if host_no_port == ip.to_string() {
                return true;
            }
        }
        if let Some(lh) = &self.cfg.local_host {
            if host_no_port == lh.to_ascii_lowercase() {
                return true;
            }
        }
        false
    }

    fn next_name(&mut self, kind: &str) -> String {
        let clean = match kind.to_ascii_lowercase().as_str() {
            "mac" => "Mac",
            "ipad" => "iPad",
            "iphone" => "iPhone",
            "chromebook" => "Chromebook",
            "tablet" => "Tablet",
            "phone" => "Phone",
            _ => "Laptop",
        };
        let n = self.name_counts.entry(clean.to_string()).or_insert(0);
        *n += 1;
        if *n == 1 {
            clean.to_string()
        } else {
            format!("{clean} {n}")
        }
    }

    fn is_blocked(&mut self, now: Instant) -> bool {
        if let Some(until) = self.blocked_until {
            if now < until {
                return true;
            }
            self.blocked_until = None;
        }
        false
    }

    fn record_refusal(&mut self, now: Instant) {
        self.refusals
            .retain(|t| now.duration_since(*t) <= Duration::from_secs(600));
        self.refusals.push(now);
        if self.refusals.len() >= 3 {
            self.blocked_until = Some(now + Duration::from_secs(600));
            self.refusals.clear();
        }
    }
}

pub struct WebServer {
    shared: Arc<Mutex<SharedState>>,
    shutdown_tx: watch::Sender<bool>,
    pub http_addr: SocketAddr,
    pub rtc_addr: SocketAddr,
}

impl WebServer {
    pub async fn start(
        cfg: WebConfig,
        event_tx: mpsc::UnboundedSender<WebEvent>,
    ) -> Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", cfg.http_port)).await?;
        let http_addr = listener.local_addr()?;
        let mux = UdpMux::bind(cfg.rtc_port).await?;
        let rtc_addr = mux.local_addr;

        let (notif_tx, mut notif_rx) = mpsc::unbounded_channel::<BridgeNotification>();
        let shared = Arc::new(Mutex::new(SharedState {
            cfg,
            offering: true,
            pending: HashMap::new(),
            active_peers: HashMap::new(),
            name_counts: HashMap::new(),
            reconnect_prints: HashMap::new(),
            refusals: Vec::new(),
            blocked_until: None,
            mux,
            event_tx: event_tx.clone(),
            notif_tx,
        }));

        // Forward bridge notifications to engine events
        let sh_notif = shared.clone();
        tokio::spawn(async move {
            while let Some(n) = notif_rx.recv().await {
                match n {
                    BridgeNotification::Connected { .. } => {}
                    BridgeNotification::Delay {
                        id,
                        delay_ms,
                        shown,
                    } => {
                        let _ = event_tx.send(WebEvent::Delay {
                            id,
                            delay_ms,
                            shown,
                        });
                    }
                    BridgeNotification::ScaleChanged { id, scale } => {
                        let _ = event_tx.send(WebEvent::ScaleChanged { id, scale });
                    }
                    BridgeNotification::BrowserSilent { id } => {
                        let _ = event_tx.send(WebEvent::BrowserSilent { id });
                    }
                    BridgeNotification::Closed { id } => {
                        sh_notif.lock().await.active_peers.remove(&id);
                        let _ = event_tx.send(WebEvent::Closed { id });
                    }
                }
            }
        });

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let sh_srv = shared.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    res = listener.accept() => {
                        let Ok((stream, _peer)) = res else { break };
                        let sh = sh_srv.clone();
                        tokio::spawn(async move {
                            if let Err(e) = handle_conn(stream, sh).await {
                                debug!("http conn closed: {e}");
                            }
                        });
                    }
                }
            }
        });

        Ok(Self {
            shared,
            shutdown_tx,
            http_addr,
            rtc_addr,
        })
    }

    pub async fn set_offering(&self, offering: bool) {
        self.shared.lock().await.offering = offering;
    }

    /// Answer a pending browser join request (`desktop-15-browser-asks`).
    pub async fn answer_ticket(&self, ticket: &str, accept: bool) -> Result<()> {
        let now = Instant::now();
        let (id, name, kind, w, h, dpr, h264, lan_ips, mux, notif_tx, event_tx) = {
            let mut st = self.shared.lock().await;
            if !accept {
                st.record_refusal(now);
                if let Some(p) = st.pending.remove(ticket) {
                    let _ = p.decision_tx.send(TicketDecision::Rejected);
                }
                return Ok(());
            }
            let Some(p) = st.pending.get(ticket) else {
                anyhow::bail!("unknown or expired browser ticket");
            };
            (
                p.id.clone(),
                p.name.clone(),
                p.kind.clone(),
                p.w,
                p.h,
                p.dpr,
                p.h264.clone(),
                st.cfg.lan_ips.clone(),
                st.mux.clone(),
                st.notif_tx.clone(),
                st.event_tx.clone(),
            )
        };

        let peer = spawn_browser_bridge(
            id.clone(),
            name.clone(),
            kind.clone(),
            w,
            h,
            dpr,
            &h264,
            &lan_ips,
            mux,
            notif_tx,
        )
        .await?;

        let offer_sdp = peer.offer_sdp.clone();
        let loopback_addr = peer.loopback_addr;
        let profile = peer.profile;
        let mm = estimate_mm(&kind, w, h, dpr);

        {
            let mut st = self.shared.lock().await;
            st.active_peers.insert(id.clone(), peer.cmd_tx.clone());
            if let Some(p) = st.pending.get_mut(ticket) {
                let tx = p.decision_tx.clone();
                p.peer = Some(peer);
                let _ = tx.send(TicketDecision::Accepted { offer: offer_sdp });
            }
        }

        let _ = event_tx.send(WebEvent::Joined {
            id,
            name,
            kind,
            px: (w.max(640), h.max(360)),
            mm,
            profile,
            loopback_addr,
        });
        Ok(())
    }

    pub async fn active_count(&self) -> usize {
        self.shared.lock().await.active_peers.len()
    }

    pub async fn stop_peer(&self, id: &str) {
        if let Some(tx) = self.shared.lock().await.active_peers.remove(id) {
            let _ = tx.send(BridgeCmd::Stop).await;
        }
    }

    pub async fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
        let peers: Vec<mpsc::Sender<BridgeCmd>> = self
            .shared
            .lock()
            .await
            .active_peers
            .drain()
            .map(|(_, tx)| tx)
            .collect();
        for tx in peers {
            let _ = tx.send(BridgeCmd::Stop).await;
        }
    }
}

fn random_hex(n_bytes: usize) -> String {
    let mut b = vec![0u8; n_bytes];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn random_4digit() -> String {
    let mut b = [0u8; 4];
    let _ = getrandom::fill(&mut b);
    let n = u32::from_be_bytes(b) % 10_000;
    format!("{:02} {:02}", n / 100, n % 100)
}

fn extract_fingerprint(sdp: &str) -> Option<String> {
    for line in sdp.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("a=fingerprint:sha-256 ") {
            return Some(rest.trim().to_string());
        }
    }
    None
}

async fn handle_conn(mut stream: TcpStream, shared: Arc<Mutex<SharedState>>) -> Result<()> {
    // 1. Check first byte: if 0x16 (TLS ClientHello / HTTPS), close immediately (`11-BROWSER.md` line 38)
    let mut first = [0u8; 1];
    if tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut first))
        .await
        .is_err()
    {
        return Ok(());
    }
    if first[0] == 0x16 {
        let _ = stream.shutdown().await;
        return Ok(());
    }

    // Read HTTP request header (up to 64 KB)
    let mut buf = Vec::with_capacity(4096);
    buf.push(first[0]);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = find_double_crlf(&buf) {
            break pos;
        }
        if buf.len() > 65536 {
            send_resp(&mut stream, 413, "text/plain", b"Too Large").await?;
            return Ok(());
        }
        let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut tmp)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => return Ok(()),
        };
        buf.extend_from_slice(&tmp[..n]);
    };

    let head_str = std::str::from_utf8(&buf[..header_end])?;
    let mut lines = head_str.split("\r\n");
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    let mut host = String::new();
    let mut origin: Option<String> = None;
    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vv = v.trim();
            match kl.as_str() {
                "host" => host = vv.to_string(),
                "origin" => origin = Some(vv.to_string()),
                "content-length" => content_len = vv.parse().unwrap_or(0),
                _ => {}
            }
        }
    }

    // 2. Host check (anti-DNS-rebinding, `03-SECURITY.md`)
    {
        let st = shared.lock().await;
        if !st.is_host_allowed(&host) {
            send_resp(&mut stream, 403, "text/plain", b"Forbidden host").await?;
            return Ok(());
        }
    }

    // 3. Origin check on POST (`03-SECURITY.md`)
    if method == "POST" {
        if let Some(orig) = &origin {
            let expected = format!("http://{}", host.to_ascii_lowercase());
            if orig.to_ascii_lowercase() != expected {
                send_resp(&mut stream, 403, "text/plain", b"Forbidden origin").await?;
                return Ok(());
            }
        }
    }

    // Read body if present
    let body_start = header_end + 4;
    let mut body = if buf.len() > body_start {
        buf[body_start..].to_vec()
    } else {
        Vec::new()
    };
    if content_len > 128 * 1024 {
        send_resp(&mut stream, 413, "text/plain", b"Body too large").await?;
        return Ok(());
    }
    while body.len() < content_len {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);

    // Route
    match (method, path) {
        ("GET", "/") => {
            send_resp(&mut stream, 200, "text/html; charset=utf-8", PAGE_HTML.as_bytes()).await?;
        }
        ("GET", "/favicon.ico") => {
            send_resp(&mut stream, 200, "image/x-icon", b"").await?;
        }
        ("GET", "/app.css") => {
            send_resp(&mut stream, 200, "text/css; charset=utf-8", PAGE_CSS.as_bytes()).await?;
        }
        ("GET", "/app.js") => {
            send_resp(
                &mut stream,
                200,
                "application/javascript; charset=utf-8",
                PAGE_JS.as_bytes(),
            )
            .await?;
        }
        ("POST", "/ask") => {
            let Ok(req) = serde_json::from_slice::<AskBody>(&body) else {
                send_resp(&mut stream, 400, "application/json", br#"{"error":"bad json"}"#).await?;
                return Ok(());
            };
            let now = Instant::now();

            // Check silent 10-min reconnect by remembered WebRTC fingerprint (`03-SECURITY.md` / `11-BROWSER.md`)
            let maybe_reconnect = {
                let mut st = shared.lock().await;
                st.reconnect_prints
                    .retain(|_, (_, t)| now.duration_since(*t) <= Duration::from_secs(600));
                if let Some(fp) = &req.reconnect_print {
                    st.reconnect_prints.get(fp).map(|(name, _)| {
                        (
                            name.clone(),
                            st.cfg.computer_name.clone(),
                            st.cfg.lan_ips.clone(),
                            st.mux.clone(),
                            st.notif_tx.clone(),
                            st.event_tx.clone(),
                        )
                    })
                } else {
                    None
                }
            };

            if let Some((name, pc_name, lan_ips, mux, notif_tx, event_tx)) = maybe_reconnect {
                let ticket = random_hex(16);
                let id = uuid::Uuid::new_v4().to_string();
                let peer = spawn_browser_bridge(
                    id.clone(),
                    name.clone(),
                    req.kind.clone(),
                    req.w,
                    req.h,
                    req.dpr,
                    &req.h264,
                    &lan_ips,
                    mux,
                    notif_tx,
                )
                .await?;
                let offer_sdp = peer.offer_sdp.clone();
                let loopback_addr = peer.loopback_addr;
                let profile = peer.profile;
                let mm = estimate_mm(&req.kind, req.w, req.h, req.dpr);
                {
                    let mut st = shared.lock().await;
                    st.active_peers.insert(id.clone(), peer.cmd_tx.clone());
                    let (dtx, drx) = watch::channel(TicketDecision::Accepted {
                        offer: offer_sdp.clone(),
                    });
                    st.pending.insert(
                        ticket.clone(),
                        PendingTicket {
                            id: id.clone(),
                            name: name.clone(),
                            kind: req.kind.clone(),
                            w: req.w,
                            h: req.h,
                            dpr: req.dpr,
                            h264: req.h264,
                            decision_tx: dtx,
                            decision_rx: drx,
                            peer: Some(peer),
                            created_at: now,
                        },
                    );
                }
                let _ = event_tx.send(WebEvent::Joined {
                    id,
                    name,
                    kind: req.kind,
                    px: (req.w.max(640), req.h.max(360)),
                    mm,
                    profile,
                    loopback_addr,
                });
                let resp = serde_json::to_vec(&AskResp {
                    ticket,
                    number: String::new(),
                    computer_name: pc_name,
                    auto_offer: Some(offer_sdp),
                })?;
                send_resp(&mut stream, 200, "application/json", &resp).await?;
                return Ok(());
            }

            let resp = {
                let mut st = shared.lock().await;
                if st.is_blocked(now) {
                    send_resp(
                        &mut stream,
                        429,
                        "application/json",
                        br#"{"error":"too many refusals"}"#,
                    )
                    .await?;
                    return Ok(());
                }
                if !st.offering && st.active_peers.is_empty() {
                    send_resp(
                        &mut stream,
                        403,
                        "application/json",
                        br#"{"error":"not accepting new screens right now"}"#,
                    )
                    .await?;
                    return Ok(());
                }
                // Prune stale unanswered tickets (>120s)
                st.pending
                    .retain(|_, p| now.duration_since(p.created_at) < Duration::from_secs(120));
                // One pending question at a time (`03-SECURITY.md`)
                let waiting_exists = st
                    .pending
                    .values()
                    .any(|p| matches!(*p.decision_rx.borrow(), TicketDecision::Waiting));
                if waiting_exists {
                    send_resp(
                        &mut stream,
                        429,
                        "application/json",
                        br#"{"error":"another browser is already asking"}"#,
                    )
                    .await?;
                    return Ok(());
                }

                let ticket = random_hex(16);
                let number = random_4digit();
                let id = uuid::Uuid::new_v4().to_string();
                let name = st.next_name(&req.kind);
                let (dtx, drx) = watch::channel(TicketDecision::Waiting);
                let pc_name = st.cfg.computer_name.clone();
                st.pending.insert(
                    ticket.clone(),
                    PendingTicket {
                        id: id.clone(),
                        name: name.clone(),
                        kind: req.kind.clone(),
                        w: req.w,
                        h: req.h,
                        dpr: req.dpr,
                        h264: req.h264,
                        decision_tx: dtx,
                        decision_rx: drx,
                        peer: None,
                        created_at: now,
                    },
                );
                let _ = st.event_tx.send(WebEvent::Ask {
                    ticket: ticket.clone(),
                    id,
                    name,
                    kind: req.kind,
                    number: number.clone(),
                });
                AskResp {
                    ticket,
                    number,
                    computer_name: pc_name,
                    auto_offer: None,
                }
            };
            let bytes = serde_json::to_vec(&resp)?;
            send_resp(&mut stream, 200, "application/json", &bytes).await?;
        }
        ("GET", p) if p.starts_with("/ask/") => {
            let ticket = &p["/ask/".len()..];
            let mut rx = {
                let st = shared.lock().await;
                let Some(pend) = st.pending.get(ticket) else {
                    send_resp(&mut stream, 404, "application/json", br#"{"state":"no"}"#).await?;
                    return Ok(());
                };
                pend.decision_rx.clone()
            };
            // Long-poll up to 25 s (`11-BROWSER.md`)
            let current = rx.borrow().clone();
            let decision = if matches!(current, TicketDecision::Waiting) {
                let _ = tokio::time::timeout(Duration::from_secs(25), rx.changed()).await;
                rx.borrow().clone()
            } else {
                current
            };
            let json = match decision {
                TicketDecision::Waiting => serde_json::json!({"state": "waiting"}),
                TicketDecision::Rejected => serde_json::json!({"state": "no"}),
                TicketDecision::Accepted { offer } => {
                    serde_json::json!({"state": "yes", "offer": offer})
                }
            };
            send_resp(&mut stream, 200, "application/json", json.to_string().as_bytes()).await?;
        }
        ("POST", p) if p.starts_with("/answer/") => {
            let ticket = &p["/answer/".len()..];
            let Ok(ans) = serde_json::from_slice::<AnswerBody>(&body) else {
                send_resp(&mut stream, 400, "application/json", br#"{"error":"bad json"}"#).await?;
                return Ok(());
            };
            let fp = extract_fingerprint(&ans.answer);
            // Single-use ticket: remove on answer (`11-BROWSER.md`)
            let peer_opt = {
                let mut st = shared.lock().await;
                let pend = st.pending.remove(ticket);
                if let Some(p) = pend {
                    if let Some(fp_str) = fp {
                        st.reconnect_prints
                            .insert(fp_str, (p.name.clone(), Instant::now()));
                    }
                    p.peer
                } else {
                    None
                }
            };
            let Some(peer) = peer_opt else {
                send_resp(
                    &mut stream,
                    404,
                    "application/json",
                    br#"{"error":"ticket used or expired"}"#,
                )
                .await?;
                return Ok(());
            };
            let (rtx, rrx) = oneshot::channel();
            let _ = peer
                .cmd_tx
                .send(BridgeCmd::SetAnswer {
                    answer_sdp: ans.answer,
                    reply: rtx,
                })
                .await;
            match tokio::time::timeout(Duration::from_secs(5), rrx).await {
                Ok(Ok(Ok(()))) => {
                    send_resp(&mut stream, 200, "application/json", br#"{"ok":true}"#).await?;
                }
                _ => {
                    warn!("WebRTC accept_answer failed for ticket");
                    send_resp(
                        &mut stream,
                        400,
                        "application/json",
                        br#"{"error":"invalid SDP answer"}"#,
                    )
                    .await?;
                }
            }
        }
        _ => {
            send_resp(&mut stream, 404, "text/plain", b"Not Found").await?;
        }
    }

    Ok(())
}

fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn send_resp(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Content-Security-Policy: {CSP}\r\n\
         Referrer-Policy: no-referrer\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}
