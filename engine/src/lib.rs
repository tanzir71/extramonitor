//! `extramonitord` library core: state, IPC contract, problem recovery, window restore, and runners.

pub mod discovery;
pub mod health;
pub mod ipc;
pub mod layout;
pub mod platform;
pub mod quality;
pub mod runner;
pub mod store;
pub mod transport;
pub mod usb_windows;
pub mod window_restore;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::{broadcast, Mutex, RwLock};

use crate::health::HealthTracker;
use crate::ipc::{
    DriverStatus, FirewallStatus, Link, LinkPath, LinkStages, Pairing, Problem, ProblemCode, Reply,
    RequestAction, RequestEnvelope, Role, Screen, ScreenKind, ScreenOptions, ScreenState,
    ScreenVia, State, Wh, Xy,
};
use crate::layout::DeskRect;
use crate::runner::{now_ms, SessionManager};
use crate::store::StoredDevice;
use crate::window_restore::WindowTracker;

pub fn build_initial_state(persisted: &store::Persisted) -> State {
    let computer = platform::detect_computer(persisted.computer_name.as_deref());
    let setup = platform::detect_setup();
    let encoder = platform::detect_encoder();
    let mut state = State::new(computer, setup, encoder);
    state.role = persisted.role;
    state.settings = persisted.settings.clone();
    if let Some(os_autostart) = platform::is_open_at_sign_in_enabled() {
        state.settings.open_at_sign_in = os_autostart;
    }
    state.screens = persisted.devices.iter().map(StoredDevice::to_screen).collect();
    let health = HealthTracker::new();
    state.problem = health.compute_problem(&state, &HashSet::new(), None);
    state
}

pub struct EngineRuntime {
    pub identity: Arc<extramonitor_link::identity::Identity>,
    pub trust: extramonitor_link::tls::TrustStore,
    pub active_qr: Mutex<Option<extramonitor_link::pairing::QrOffer>>,
    pub web_server: Mutex<Option<Arc<extramonitor_web::WebServer>>>,
    pub pending_web_ticket: Mutex<Option<String>>,
    pub discovery: Mutex<Option<Arc<discovery::DiscoveryHandle>>>,
    pub state: Arc<RwLock<State>>,
    pub persisted: Mutex<store::Persisted>,
    pub sessions: Mutex<SessionManager>,
    pub health: Mutex<HealthTracker>,
    pub windows: Mutex<WindowTracker>,
    pub clamshell_joined: AtomicBool,
    pub dismissed: Mutex<HashSet<ProblemCode>>,
    pub debug_problem: Mutex<Option<Problem>>,
    pub logs: Mutex<Vec<String>>,
    pub notify: broadcast::Sender<()>,
    pub shutdown: broadcast::Sender<()>,
}

impl EngineRuntime {
    pub fn new(
        identity: Arc<extramonitor_link::identity::Identity>,
        persisted: store::Persisted,
        notify: broadcast::Sender<()>,
        shutdown: broadcast::Sender<()>,
    ) -> Arc<Self> {
        let initial = build_initial_state(&persisted);
        let trust = extramonitor_link::tls::TrustStore::new();
        for dev in &persisted.devices {
            if let Some(p_b64) = &dev.print {
                if let Ok(p) = extramonitor_link::identity::decode_print(p_b64) {
                    trust.allow(p);
                }
            }
        }
        Arc::new(Self {
            identity,
            trust,
            active_qr: Mutex::new(None),
            web_server: Mutex::new(None),
            pending_web_ticket: Mutex::new(None),
            discovery: Mutex::new(None),
            state: Arc::new(RwLock::new(initial)),
            persisted: Mutex::new(persisted),
            sessions: Mutex::new(SessionManager::new()),
            health: Mutex::new(HealthTracker::new()),
            windows: Mutex::new(WindowTracker::new()),
            clamshell_joined: AtomicBool::new(false),
            dismissed: Mutex::new(HashSet::new()),
            debug_problem: Mutex::new(None),
            logs: Mutex::new(Vec::new()),
            notify,
            shutdown,
        })
    }

    pub async fn start_discovery(&self) {
        let (name, role) = {
            let st = self.state.read().await;
            (st.computer.name.clone(), st.role)
        };
        let self_print = self.identity.print_b64();
        let self_id = self_print.clone();
        let h = discovery::DiscoveryHandle::start(
            self_id,
            self_print,
            name,
            role,
            self.state.clone(),
            self.notify.clone(),
        );
        *self.discovery.lock().await = Some(h);
    }

    pub fn log_line(&self, msg: String) {
        if let Ok(mut g) = self.logs.try_lock() {
            g.push(msg);
            if g.len() > 400 {
                let drop_n = g.len() - 400;
                g.drain(..drop_n);
            }
        }
    }

    pub async fn recompute_problem(&self) {
        let dismissed = self.dismissed.lock().await;
        let dbg = self.debug_problem.lock().await;
        let health = self.health.lock().await;
        let mut st = self.state.write().await;
        st.problem = health.compute_problem(&st, &dismissed, dbg.as_ref());
    }

    /// Periodic 1-second health & resilience pass (`07-PROBLEMS.md`):
    /// - Dark-screen safety: detach virtual displays if all real monitors disappear.
    /// - `screen-off`: flag joined screen missing from active desktop for >2 s.
    /// - `late`: delay hysteresis (>100 ms median or >200 ms p95 for 5 s; 10 good s clears).
    /// - Window restore when a screen returns and `moveWindowsBack` is on.
    pub async fn run_health_tick(&self) {
        let now = Instant::now();
        let real_count = platform::active_real_display_count();
        let clamshell = self.clamshell_joined.load(Ordering::Relaxed);
        if window_restore::should_detach_all_virtual_for_dark_guard(real_count, clamshell) {
            let has_joined = {
                let st = self.state.read().await;
                st.screens.iter().any(|s| s.state == ScreenState::Joined)
            };
            if has_joined {
                self.log_line("dark-screen guard: all real displays gone, detaching virtual screens".into());
                self.sessions.lock().await.stop_all();
                let _ = platform::restore_displays();
            }
        }

        let inactive_virt = platform::inactive_virtual_monitors();
        let any_inactive = !inactive_virt.is_empty();

        let mut changed = false;
        {
            let mut st = self.state.write().await;
            let mut health = self.health.lock().await;
            let restore_enabled = st.settings.move_windows_back;
            let is_win = st.computer.os == ipc::OsKind::Windows;
            let mut returned_ids: Vec<String> = Vec::new();

            for scr in st.screens.iter_mut() {
                if scr.state == ScreenState::Joined || scr.state == ScreenState::Late {
                    // Check screen-off on Windows when extending onto virtual monitor
                    let is_virt_only = is_win
                        && scr.options.show == ipc::ShowMode::Extend
                        && any_inactive
                        && platform::active_virtual_rects().is_empty();
                    health.tick_screen_off(&scr.id, is_virt_only, now);

                    // Check late hysteresis
                    if let Some(link) = &scr.link {
                        let is_late = health.tick_delay(&scr.id, link.delay, link.late, now);
                        let target = if is_late {
                            ScreenState::Late
                        } else {
                            ScreenState::Joined
                        };
                        if scr.state != target {
                            scr.state = target;
                            changed = true;
                        }
                    }

                    // If we had moved windows saved while away, restore them now
                    if restore_enabled && scr.moved_windows.unwrap_or(0) > 0 {
                        returned_ids.push(scr.id.clone());
                        scr.moved_windows = None;
                        changed = true;
                    }
                } else {
                    health.tick_screen_off(&scr.id, false, now);
                }
            }

            drop(health);
            drop(st);

            if !returned_ids.is_empty() {
                let mut wt = self.windows.lock().await;
                for id in returned_ids {
                    let restored = wt.restore_live(&id);
                    if restored > 0 {
                        self.log_line(format!("restored {restored} window(s) onto screen {id}"));
                    }
                }
            }
        }

        let prev_problem = self.state.read().await.problem.clone();
        self.recompute_problem().await;
        let next_problem = self.state.read().await.problem.clone();
        if changed || prev_problem != next_problem {
            let _ = self.notify.send(());
        }
    }

    async fn ensure_web_server(self: &Arc<Self>, pc_name: String, addrs: Vec<String>) {
        if let Some(existing) = self.web_server.lock().await.as_ref() {
            existing.set_offering(true).await;
            return;
        }
        let lan_ips: Vec<std::net::IpAddr> = addrs
            .iter()
            .filter_map(|s| s.parse::<std::net::IpAddr>().ok())
            .collect();
        let local_host = Some(format!("{}.local", platform::hostname().to_ascii_lowercase()));
        let cfg = extramonitor_web::WebConfig {
            computer_name: pc_name,
            http_port: 9013,
            rtc_port: 9014,
            lan_ips,
            local_host,
        };
        let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
        match extramonitor_web::WebServer::start(cfg, ev_tx).await {
            Ok(srv) => {
                *self.web_server.lock().await = Some(Arc::new(srv));
                let rt = self.clone();
                tokio::spawn(async move {
                    while let Some(ev) = ev_rx.recv().await {
                        rt.handle_web_event(ev).await;
                    }
                });
            }
            Err(e) => {
                self.log_line(format!("browser server failed to start on 9013: {e:#}"));
            }
        }
    }

    async fn maybe_close_web_server(&self) {
        let should_close = {
            let g = self.web_server.lock().await;
            if let Some(srv) = g.as_ref() {
                srv.set_offering(false).await;
                srv.active_count().await == 0
            } else {
                false
            }
        };
        if should_close {
            if let Some(srv) = self.web_server.lock().await.take() {
                srv.shutdown().await;
            }
        }
    }

    async fn handle_web_event(self: &Arc<Self>, ev: extramonitor_web::WebEvent) {
        match ev {
            extramonitor_web::WebEvent::Ask {
                ticket,
                id,
                name,
                kind,
                number,
            } => {
                *self.pending_web_ticket.lock().await = Some(ticket);
                let sk = match kind.to_ascii_lowercase().as_str() {
                    "iphone" | "phone" => ScreenKind::Phone,
                    "ipad" | "tablet" => ScreenKind::Tablet,
                    _ => ScreenKind::Laptop,
                };
                self.state.write().await.pairing = Some(Pairing::Compare {
                    id,
                    name,
                    kind: sk,
                    via: ScreenVia::Browser,
                    number,
                });
                let _ = self.notify.send(());
            }
            extramonitor_web::WebEvent::Joined {
                id,
                name,
                kind,
                px,
                mm,
                profile,
                loopback_addr,
            } => {
                let sk = match kind.to_ascii_lowercase().as_str() {
                    "iphone" | "phone" => ScreenKind::Phone,
                    "ipad" | "tablet" => ScreenKind::Tablet,
                    _ => ScreenKind::Laptop,
                };
                let main_right = {
                    let st = self.state.read().await;
                    st.computer
                        .displays
                        .first()
                        .map(|d| d.at.x + d.mm.w as f64)
                        .unwrap_or(508.0)
                };
                let opts = ScreenOptions::default();
                let scr = Screen {
                    id: id.clone(),
                    name,
                    kind: sk,
                    via: ScreenVia::Browser,
                    px: Wh { w: px.0, h: px.1 },
                    mm: Wh { w: mm.0, h: mm.1 },
                    at: Xy {
                        x: main_right,
                        y: 60.0,
                    },
                    state: ScreenState::Joined,
                    away_since: None,
                    last_seen: now_ms(),
                    moved_windows: None,
                    link: Some(Link {
                        path: LinkPath::Wifi,
                        detail: "in a browser".into(),
                        delay: 40,
                        late: 60,
                        fps: 60,
                        stages: LinkStages {
                            encode: 6,
                            send: 8,
                            decode: 12,
                            show: 14,
                        },
                    }),
                    options: opts.clone(),
                };
                {
                    let mut st = self.state.write().await;
                    st.screens.retain(|s| s.id != id);
                    st.screens.push(scr);
                    st.pairing = None;
                }
                // Dial the bridge's loopback OpenDisplay TCP endpoint with the negotiated H.264 profile
                unsafe {
                    std::env::set_var("XM_H264_PROFILE", profile.as_str());
                }
                self.sessions.lock().await.start_screen(
                    id,
                    loopback_addr.to_string(),
                    opts,
                    self.state.clone(),
                    self.notify.clone(),
                );
                let _ = self.notify.send(());
            }
            extramonitor_web::WebEvent::Delay { id, delay_ms, .. } => {
                let mut st = self.state.write().await;
                if let Some(scr) = st.screens.iter_mut().find(|s| s.id == id) {
                    if let Some(link) = scr.link.as_mut() {
                        link.delay = delay_ms;
                        link.late = delay_ms.saturating_add(20);
                    }
                }
                let _ = self.notify.send(());
            }
            extramonitor_web::WebEvent::ScaleChanged { id, scale } => {
                let mut st = self.state.write().await;
                if let Some(scr) = st.screens.iter_mut().find(|s| s.id == id) {
                    scr.options.scale = scale;
                }
                let _ = self.notify.send(());
            }
            extramonitor_web::WebEvent::BrowserSilent { id } => {
                self.health.lock().await.browser_silent_screen = Some(id);
                self.recompute_problem().await;
                let _ = self.notify.send(());
            }
            extramonitor_web::WebEvent::Closed { id } => {
                self.sessions.lock().await.stop_screen(&id);
                self.health.lock().await.clear_screen(&id);
                self.state.write().await.screens.retain(|s| s.id != id);
                self.recompute_problem().await;
                self.maybe_close_web_server().await;
                let _ = self.notify.send(());
            }
        }
    }

    pub async fn handle_request(self: Arc<Self>, req: RequestEnvelope) -> Reply {
        let n = req.n;
        match req.action {
            RequestAction::SetRole { role } => {
                {
                    let mut p = self.persisted.lock().await;
                    p.role = role;
                    let _ = store::save(&p);
                }
                let pc_name = {
                    let mut st = self.state.write().await;
                    st.role = role;
                    let allow = st.settings.allow_open_display;
                    let name = st.computer.name.clone();
                    drop(st);
                    let mut sm = self.sessions.lock().await;
                    if role == Role::Extra {
                        sm.stop_all();
                        sm.ensure_extra_receiver(allow);
                    } else {
                        sm.stop_extra_receiver();
                    }
                    name
                };
                if let Some(d) = self.discovery.lock().await.as_ref() {
                    d.advertise(&pc_name, role).await;
                    d.refresh_nearby_view(&self.state).await;
                }
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::AddScreen => {
                let (pc_name, addrs, addr, browser, expires, qr) = {
                    let st = self.state.read().await;
                    let addrs = if st.computer.addresses.is_empty() {
                        vec!["127.0.0.1".into()]
                    } else {
                        st.computer.addresses.clone()
                    };
                    let addr = addrs[0].clone();
                    let browser = format!("{addr}:9013");
                    let expires = now_ms() + 300_000;
                    let qr = match extramonitor_link::pairing::QrOffer::generate(
                        self.identity.print,
                        9012,
                        addrs.clone(),
                        st.computer.name.clone(),
                    ) {
                        Ok(offer) => {
                            let url = offer.url();
                            *self.active_qr.lock().await = Some(offer);
                            url
                        }
                        Err(_) => format!(
                            "https://tanzir71.github.io/extramonitor/join/#v1~{}~invalid~9012~{addr}~PC",
                            self.identity.print_b64()
                        ),
                    };
                    (st.computer.name.clone(), addrs, addr, browser, expires, qr)
                };
                self.ensure_web_server(pc_name, addrs).await;
                self.state.write().await.pairing = Some(Pairing::Offer {
                    qr,
                    address: addr,
                    browser,
                    expires,
                });
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::CancelPairing => {
                self.state.write().await.pairing = None;
                *self.active_qr.lock().await = None;
                if let Some(ticket) = self.pending_web_ticket.lock().await.take() {
                    if let Some(srv) = self.web_server.lock().await.as_ref() {
                        let _ = srv.answer_ticket(&ticket, false).await;
                    }
                }
                self.maybe_close_web_server().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::AnswerPairing { accept } => {
                if let Some(ticket) = self.pending_web_ticket.lock().await.take() {
                    if let Some(srv) = self.web_server.lock().await.as_ref() {
                        let _ = srv.answer_ticket(&ticket, accept).await;
                    }
                }
                self.state.write().await.pairing = None;
                if !accept {
                    self.maybe_close_web_server().await;
                }
                let _ = self.notify.send(());
                Reply::ok(
                    n,
                    Some(if accept {
                        "accepted".into()
                    } else {
                        "declined".into()
                    }),
                )
            }
            RequestAction::Connect { id } => {
                let (addr_opt, opts) = {
                    let p = self.persisted.lock().await;
                    let dev = p.devices.iter().find(|d| d.id == id);
                    (
                        dev.and_then(|d| d.addresses.first().cloned()),
                        dev.map(|d| d.options.clone()).unwrap_or_default(),
                    )
                };
                if let Some(addr) = addr_opt {
                    if platform::active_real_display_count() == 0 {
                        self.clamshell_joined.store(true, Ordering::Relaxed);
                    }
                    let mut sm = self.sessions.lock().await;
                    sm.start_screen(id, addr, opts, self.state.clone(), self.notify.clone());
                    let _ = self.notify.send(());
                    Reply::ok(n, None)
                } else {
                    // Check auto-discovered Wi-Fi peers so users never have to type an IP address
                    let peer_opt = if let Some(d) = self.discovery.lock().await.as_ref() {
                        d.lookup(&id).await
                    } else {
                        None
                    };
                    if let Some(peer) = peer_opt {
                        let options = ScreenOptions::default();
                        let main_right = {
                            let st = self.state.read().await;
                            st.computer
                                .displays
                                .first()
                                .map(|d| d.at.x + d.mm.w as f64)
                                .unwrap_or(508.0)
                        };
                        let dev = StoredDevice {
                            id: peer.id.clone(),
                            name: peer.name.clone(),
                            kind: peer.kind,
                            print: peer.print.clone(),
                            addresses: vec![peer.address.clone()],
                            px: Wh { w: 1920, h: 1200 },
                            mm: Wh { w: 237, h: 148 },
                            at: Xy {
                                x: main_right,
                                y: 60.0,
                            },
                            last_seen: now_ms(),
                            options: options.clone(),
                        };
                        {
                            let mut p = self.persisted.lock().await;
                            p.devices.retain(|d| d.id != dev.id);
                            p.devices.push(dev.clone());
                            let _ = store::save(&p);
                        }
                        {
                            let mut st = self.state.write().await;
                            let mut s = dev.to_screen();
                            s.state = ScreenState::Connecting;
                            s.away_since = None;
                            st.screens.retain(|x| x.id != s.id);
                            st.screens.push(s);
                        }
                        if platform::active_real_display_count() == 0 {
                            self.clamshell_joined.store(true, Ordering::Relaxed);
                        }
                        self.sessions.lock().await.start_screen(
                            peer.id.clone(),
                            peer.address.clone(),
                            options,
                            self.state.clone(),
                            self.notify.clone(),
                        );
                        if let Some(d) = self.discovery.lock().await.as_ref() {
                            d.refresh_nearby_view(&self.state).await;
                        }
                        self.log_line(format!(
                            "connected to discovered Wi-Fi device {} ({})",
                            peer.name, peer.address
                        ));
                        let _ = self.notify.send(());
                        Reply::ok(n, Some(peer.id))
                    } else {
                        Reply::err(n, "screen address unknown")
                    }
                }
            }
            RequestAction::ConnectAddress { address } => {
                let allow = self.state.read().await.settings.allow_open_display;
                if !allow {
                    return Reply::err(
                        n,
                        "plain OpenDisplay connections are off; turn on Let OpenDisplay apps connect in settings",
                    );
                }
                let id = uuid::Uuid::new_v4().to_string();
                let addr = if address.contains(':') {
                    address
                } else {
                    format!("{address}:9000")
                };
                let options = ScreenOptions::default();
                let main_right = {
                    let st = self.state.read().await;
                    st.computer
                        .displays
                        .first()
                        .map(|d| d.at.x + d.mm.w as f64)
                        .unwrap_or(508.0)
                };
                let now = now_ms();
                let dev = StoredDevice {
                    id: id.clone(),
                    name: addr.clone(),
                    kind: ScreenKind::Tablet,
                    print: None,
                    addresses: vec![addr.clone()],
                    px: Wh { w: 1920, h: 1200 },
                    mm: Wh { w: 237, h: 148 },
                    at: Xy {
                        x: main_right,
                        y: 60.0,
                    },
                    last_seen: now,
                    options: options.clone(),
                };
                {
                    let mut p = self.persisted.lock().await;
                    p.devices.push(dev.clone());
                    let _ = store::save(&p);
                }
                {
                    let mut st = self.state.write().await;
                    let mut s = dev.to_screen();
                    s.state = ScreenState::Connecting;
                    s.away_since = None;
                    st.screens.push(s);
                }
                self.sessions.lock().await.start_screen(
                    id.clone(),
                    addr,
                    options,
                    self.state.clone(),
                    self.notify.clone(),
                );
                self.log_line(format!("connectAddress started session {id}"));
                let _ = self.notify.send(());
                Reply::ok(n, Some(id))
            }
            RequestAction::Disconnect { id } => {
                // Capture windows on the virtual screen before detaching (`04-ENGINE.md`)
                let move_back = self.state.read().await.settings.move_windows_back;
                let mut moved_count: Option<u32> = None;
                if move_back {
                    if let Some((_, rect)) = platform::active_virtual_rects().first() {
                        let count = self.windows.lock().await.capture_live(&id, *rect);
                        if count > 0 {
                            moved_count = Some(count);
                        }
                    }
                }
                self.sessions.lock().await.stop_screen(&id);
                if moved_count.is_some() {
                    self.windows.lock().await.snapshot_relocated_live(&id);
                }
                self.health.lock().await.clear_screen(&id);
                {
                    let mut st = self.state.write().await;
                    if let Some(scr) = st.screens.iter_mut().find(|s| s.id == id) {
                        scr.state = ScreenState::Away;
                        scr.away_since = Some(now_ms());
                        scr.moved_windows = moved_count;
                        scr.link = None;
                    }
                }
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Place { id, at } => {
                // Never save a layout in which only virtual screens are active (`07-PROBLEMS.md`)
                let real_count = platform::active_real_display_count();
                let mut st = self.state.write().await;
                let anchors: Vec<DeskRect> = st
                    .computer
                    .displays
                    .iter()
                    .map(|d| DeskRect {
                        x: d.at.x,
                        y: d.at.y,
                        w: d.mm.w as f64,
                        h: d.mm.h as f64,
                        px_w: d.px.w,
                        px_h: d.px.h,
                        px_x: 0,
                        px_y: 0,
                    })
                    .collect();
                let mut placed_mm = at;
                if let Some(scr) = st.screens.iter_mut().find(|s| s.id == id) {
                    if let Some(snapped) = layout::snap_and_place(at, scr.mm, scr.px, &anchors) {
                        scr.at = snapped.mm_at;
                        placed_mm = snapped.mm_at;
                    } else {
                        scr.at = at;
                    }
                }
                drop(st);
                if window_restore::can_save_layout(real_count) {
                    let mut p = self.persisted.lock().await;
                    if let Some(d) = p.devices.iter_mut().find(|d| d.id == id) {
                        d.at = placed_mm;
                        let _ = store::save(&p);
                    }
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::SetOptions { id, options } => {
                {
                    let mut st = self.state.write().await;
                    if let Some(scr) = st.screens.iter_mut().find(|s| s.id == id) {
                        if let Some(v) = options.show {
                            scr.options.show = v;
                        }
                        if let Some(v) = options.picture {
                            scr.options.picture = v;
                        }
                        if let Some(v) = options.scale {
                            scr.options.scale = v;
                        }
                        if let Some(v) = options.turn {
                            scr.options.turn = v;
                        }
                        if let Some(v) = options.touch {
                            scr.options.touch = v;
                        }
                        if let Some(v) = options.battery {
                            scr.options.battery = v;
                        }
                    }
                }
                {
                    let mut p = self.persisted.lock().await;
                    if let Some(d) = p.devices.iter_mut().find(|d| d.id == id) {
                        if let Some(v) = options.show {
                            d.options.show = v;
                        }
                        if let Some(v) = options.picture {
                            d.options.picture = v;
                        }
                        if let Some(v) = options.scale {
                            d.options.scale = v;
                        }
                        if let Some(v) = options.turn {
                            d.options.turn = v;
                        }
                        if let Some(v) = options.touch {
                            d.options.touch = v;
                        }
                        if let Some(v) = options.battery {
                            d.options.battery = v;
                        }
                        let _ = store::save(&p);
                    }
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Forget { id } => {
                self.sessions.lock().await.stop_screen(&id);
                self.health.lock().await.clear_screen(&id);
                self.state.write().await.screens.retain(|s| s.id != id);
                {
                    let mut p = self.persisted.lock().await;
                    p.devices.retain(|d| d.id != id);
                    let _ = store::save(&p);
                }
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::SetSettings { settings } => {
                if let Some(v) = settings.open_at_sign_in {
                    if let Err(e) = platform::set_open_at_sign_in(v) {
                        return Reply::err(n, format!("could not update open at sign-in: {e:#}"));
                    }
                }
                {
                    let mut st = self.state.write().await;
                    if let Some(v) = settings.open_at_sign_in {
                        st.settings.open_at_sign_in = v;
                    }
                    if let Some(v) = settings.move_windows_back {
                        st.settings.move_windows_back = v;
                    }
                    if let Some(v) = settings.allow_open_display {
                        st.settings.allow_open_display = v;
                    }
                }
                {
                    let mut p = self.persisted.lock().await;
                    let st = self.state.read().await;
                    p.settings = st.settings.clone();
                    let _ = store::save(&p);
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Rename { name } => {
                let clean = name.trim().to_string();
                if clean.is_empty() {
                    return Reply::err(n, "name cannot be empty");
                }
                let role = {
                    let mut st = self.state.write().await;
                    st.computer.name = clean.clone();
                    st.role
                };
                {
                    let mut p = self.persisted.lock().await;
                    p.computer_name = Some(clean.clone());
                    let _ = store::save(&p);
                }
                if let Some(d) = self.discovery.lock().await.as_ref() {
                    d.advertise(&clean, role).await;
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Fix { code, screen } => {
                let is_debug = self
                    .debug_problem
                    .lock()
                    .await
                    .as_ref()
                    .map(|p| p.code == code)
                    .unwrap_or(false);
                if is_debug {
                    // Forced problem clears cleanly via fix (Milestone 6 check)
                    *self.debug_problem.lock().await = None;
                    if code == ProblemCode::DesktopUnsupported {
                        self.state.write().await.role = Role::Extra;
                    }
                    self.recompute_problem().await;
                    let _ = self.notify.send(());
                    return Reply::ok(n, Some(format!("fixed:{code:?}")));
                }
                match code {
                    ProblemCode::DesktopUnsupported => {
                        let mut st = self.state.write().await;
                        st.role = Role::Extra;
                    }
                    ProblemCode::ScreenOff => {
                        let (w, h) = {
                            let st = self.state.read().await;
                            screen
                                .as_deref()
                                .and_then(|id| st.screens.iter().find(|s| s.id == id))
                                .map(|s| (s.px.w, s.px.h))
                                .unwrap_or((1920, 1200))
                        };
                        let _ = platform::attach_screen_off(w, h);
                        if let Some(id) = screen.as_deref() {
                            self.health
                                .lock()
                                .await
                                .mark_screen_off_fixed(id, Instant::now());
                        }
                    }
                    ProblemCode::DriverMissing | ProblemCode::DriverRefused => {
                        let status =
                            tokio::task::spawn_blocking(platform::install_driver_and_wait)
                                .await
                                .unwrap_or(DriverStatus::Refused);
                        let mut st = self.state.write().await;
                        st.setup.driver = status;
                        if status == DriverStatus::Ok {
                            st.setup.can_extend = true;
                            st.setup.driver_version = Some("VDD 25.7.23".into());
                            st.setup.firewall = FirewallStatus::Ok;
                        }
                    }
                    ProblemCode::Firewall => {
                        let _ = tokio::task::spawn_blocking(|| {
                            platform::run_elevated_task("firewall")
                        })
                        .await;
                        self.health.lock().await.firewall_suspect_screen = None;
                        self.state.write().await.setup = platform::detect_setup();
                    }
                    ProblemCode::BrowserSilent => {
                        self.health.lock().await.browser_silent_screen = None;
                    }
                    ProblemCode::PortalAsk => {
                        self.health.lock().await.portal_ask_active = false;
                    }
                    _ => {
                        self.dismissed.lock().await.insert(code);
                    }
                }
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Dismiss { code } => {
                self.dismissed.lock().await.insert(code);
                *self.debug_problem.lock().await = None;
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::RemoveDriver => {
                let _ = tokio::task::spawn_blocking(|| {
                    platform::run_elevated_task("remove-driver")
                })
                .await;
                self.state.write().await.setup = platform::detect_setup();
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Pause { on } => {
                if on {
                    self.sessions.lock().await.stop_all();
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::BugReport => {
                let st = self.state.read().await;
                let logs = self.logs.lock().await;
                let report = platform::build_bug_report(&st, &logs);
                Reply::ok(n, Some(report))
            }
            RequestAction::Quit => {
                self.sessions.lock().await.stop_all();
                let _ = platform::restore_displays();
                let _ = self.shutdown.send(());
                Reply::ok(n, None)
            }
            RequestAction::DebugProblem { code, screen, data } => {
                *self.debug_problem.lock().await = code.map(|c| Problem {
                    code: c,
                    screen,
                    data,
                });
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
        }
    }
}
