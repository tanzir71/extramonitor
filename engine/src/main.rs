//! `extramonitord`: the ExtraMonitor background engine.

mod ipc;
mod layout;
mod platform;
mod runner;
mod store;
mod transport;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clap::Parser;
use tokio::sync::{broadcast, Mutex, RwLock};
use tracing::{error, info};

use crate::ipc::{
    Pairing, Problem, ProblemCode, Reply, RequestAction, RequestEnvelope, Role, ScreenKind,
    ScreenOptions, ScreenState, State, Wh, Xy,
};
use crate::layout::DeskRect;
use crate::runner::{now_ms, SessionManager};
use crate::store::StoredDevice;

#[derive(Parser, Debug)]
#[command(name = "extramonitord", version = env!("CARGO_PKG_VERSION"))]
struct Cli {
    /// Print one item and exit (e.g. `--say state`).
    #[arg(long, value_name = "WHAT")]
    say: Option<String>,
    /// Send a single JSON Request to the running engine over IPC and print the Reply.
    #[arg(long, value_name = "JSON")]
    send: Option<String>,
    /// Run one whitelisted elevated helper task and exit (`install-driver`, `remove-driver`, `firewall`, `usb-metric`).
    #[arg(long, value_name = "TASK")]
    elevated: Option<String>,
    /// Detach all virtual displays immediately and exit (safe from Safe Mode).
    #[arg(long)]
    restore: bool,
}

fn build_initial_state(persisted: &store::Persisted) -> State {
    let computer = platform::detect_computer(persisted.computer_name.as_deref());
    let setup = platform::detect_setup();
    let encoder = platform::detect_encoder();
    let mut state = State::new(computer, setup, encoder);
    state.role = persisted.role;
    state.settings = persisted.settings.clone();
    state.screens = persisted.devices.iter().map(StoredDevice::to_screen).collect();
    state.problem = compute_problem(&state, &HashSet::new(), None);
    state
}

fn compute_problem(
    state: &State,
    dismissed: &HashSet<ProblemCode>,
    debug_override: Option<&Problem>,
) -> Option<Problem> {
    if let Some(p) = debug_override {
        return Some(p.clone());
    }
    let mut candidates: Vec<Problem> = Vec::new();
    if state.role == Role::Main {
        match state.setup.driver {
            ipc::DriverStatus::Refused => candidates.push(Problem {
                code: ProblemCode::DriverRefused,
                screen: None,
                data: None,
            }),
            ipc::DriverStatus::Missing if state.screens.is_empty() => candidates.push(Problem {
                code: ProblemCode::DriverMissing,
                screen: None,
                data: None,
            }),
            _ => {}
        }
        if !state.setup.can_extend && state.computer.os == ipc::OsKind::Linux {
            candidates.push(Problem {
                code: ProblemCode::DesktopUnsupported,
                screen: None,
                data: None,
            });
        }
        if state.setup.needs_sign_out {
            candidates.push(Problem {
                code: ProblemCode::SignOut,
                screen: None,
                data: None,
            });
        }
        if state.setup.firewall == ipc::FirewallStatus::Blocked {
            candidates.push(Problem {
                code: ProblemCode::Firewall,
                screen: state.screens.first().map(|s| s.id.clone()),
                data: None,
            });
        }
        if let Some(late_s) = state.screens.iter().find(|s| s.state == ScreenState::Late) {
            candidates.push(Problem {
                code: ProblemCode::Late,
                screen: Some(late_s.id.clone()),
                data: None,
            });
        }
    }
    candidates.retain(|p| !dismissed.contains(&p.code));
    candidates.sort_by_key(|p| p.code.rank());
    candidates.into_iter().next()
}

struct EngineRuntime {
    identity: Arc<extramonitor_link::identity::Identity>,
    trust: extramonitor_link::tls::TrustStore,
    active_qr: Mutex<Option<extramonitor_link::pairing::QrOffer>>,
    state: Arc<RwLock<State>>,
    persisted: Mutex<store::Persisted>,
    sessions: Mutex<SessionManager>,
    dismissed: Mutex<HashSet<ProblemCode>>,
    debug_problem: Mutex<Option<Problem>>,
    logs: Mutex<Vec<String>>,
    notify: broadcast::Sender<()>,
    shutdown: broadcast::Sender<()>,
}

impl EngineRuntime {
    fn log_line(&self, msg: String) {
        if let Ok(mut g) = self.logs.try_lock() {
            g.push(msg);
            if g.len() > 400 {
                let drop_n = g.len() - 400;
                g.drain(..drop_n);
            }
        }
    }

    async fn recompute_problem(&self) {
        let dismissed = self.dismissed.lock().await;
        let dbg = self.debug_problem.lock().await;
        let mut st = self.state.write().await;
        st.problem = compute_problem(&st, &dismissed, dbg.as_ref());
    }

    async fn handle_request(self: Arc<Self>, req: RequestEnvelope) -> Reply {
        let n = req.n;
        match req.action {
            RequestAction::SetRole { role } => {
                {
                    let mut p = self.persisted.lock().await;
                    p.role = role;
                    let _ = store::save(&p);
                }
                {
                    let mut st = self.state.write().await;
                    st.role = role;
                    let allow = st.settings.allow_open_display;
                    drop(st);
                    let mut sm = self.sessions.lock().await;
                    if role == Role::Extra {
                        sm.stop_all();
                        sm.ensure_extra_receiver(allow);
                    } else {
                        sm.stop_extra_receiver();
                    }
                }
                self.recompute_problem().await;
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::AddScreen => {
                let mut st = self.state.write().await;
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
                    addrs,
                    st.computer.name.clone(),
                ) {
                    Ok(offer) => {
                        let url = offer.url();
                        *self.active_qr.lock().await = Some(offer);
                        url
                    }
                    Err(_) => format!("https://tanzir71.github.io/extramonitor/join/#v1~{}~invalid~9012~{addr}~PC", self.identity.print_b64()),
                };
                st.pairing = Some(Pairing::Offer {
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
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::AnswerPairing { accept } => {
                let mut st = self.state.write().await;
                st.pairing = None;
                let _ = self.notify.send(());
                Reply::ok(n, Some(if accept { "accepted".into() } else { "declined".into() }))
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
                    let mut sm = self.sessions.lock().await;
                    sm.start_screen(id, addr, opts, self.state.clone(), self.notify.clone());
                    let _ = self.notify.send(());
                    Reply::ok(n, None)
                } else {
                    Reply::err(n, "screen address unknown")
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
                    at: Xy { x: main_right, y: 60.0 },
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
                self.sessions.lock().await.stop_screen(&id);
                {
                    let mut st = self.state.write().await;
                    if let Some(scr) = st.screens.iter_mut().find(|s| s.id == id) {
                        scr.state = ScreenState::Away;
                        scr.away_since = Some(now_ms());
                        scr.link = None;
                    }
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Place { id, at } => {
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
                {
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
                        if let Some(v) = options.show { scr.options.show = v; }
                        if let Some(v) = options.picture { scr.options.picture = v; }
                        if let Some(v) = options.scale { scr.options.scale = v; }
                        if let Some(v) = options.turn { scr.options.turn = v; }
                        if let Some(v) = options.touch { scr.options.touch = v; }
                        if let Some(v) = options.battery { scr.options.battery = v; }
                    }
                }
                {
                    let mut p = self.persisted.lock().await;
                    if let Some(d) = p.devices.iter_mut().find(|d| d.id == id) {
                        if let Some(v) = options.show { d.options.show = v; }
                        if let Some(v) = options.picture { d.options.picture = v; }
                        if let Some(v) = options.scale { d.options.scale = v; }
                        if let Some(v) = options.turn { d.options.turn = v; }
                        if let Some(v) = options.touch { d.options.touch = v; }
                        if let Some(v) = options.battery { d.options.battery = v; }
                        let _ = store::save(&p);
                    }
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Forget { id } => {
                self.sessions.lock().await.stop_screen(&id);
                self.state.write().await.screens.retain(|s| s.id != id);
                {
                    let mut p = self.persisted.lock().await;
                    p.devices.retain(|d| d.id != id);
                    let _ = store::save(&p);
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::SetSettings { settings } => {
                {
                    let mut st = self.state.write().await;
                    if let Some(v) = settings.open_at_sign_in { st.settings.open_at_sign_in = v; }
                    if let Some(v) = settings.move_windows_back { st.settings.move_windows_back = v; }
                    if let Some(v) = settings.allow_open_display { st.settings.allow_open_display = v; }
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
                self.state.write().await.computer.name = clean.clone();
                {
                    let mut p = self.persisted.lock().await;
                    p.computer_name = Some(clean);
                    let _ = store::save(&p);
                }
                let _ = self.notify.send(());
                Reply::ok(n, None)
            }
            RequestAction::Fix { code, screen: _ } => {
                match code {
                    ProblemCode::DesktopUnsupported => {
                        let mut st = self.state.write().await;
                        st.role = Role::Extra;
                    }
                    ProblemCode::ScreenOff => {
                        let _ = platform::restore_displays();
                    }
                    ProblemCode::DriverMissing | ProblemCode::DriverRefused => {
                        let _ = platform::run_elevated_task("install-driver");
                        self.state.write().await.setup = platform::detect_setup();
                    }
                    ProblemCode::Firewall => {
                        let _ = platform::run_elevated_task("firewall");
                        self.state.write().await.setup = platform::detect_setup();
                    }
                    _ => {
                        self.dismissed.lock().await.insert(code);
                    }
                }
                *self.debug_problem.lock().await = None;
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
                let _ = platform::run_elevated_task("remove-driver");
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

fn main() {
    #[cfg(windows)]
    od_windows_sender::app::set_dpi_awareness();

    let cli = Cli::parse();

    if cli.restore {
        if let Err(e) = platform::restore_displays() {
            eprintln!("restore failed: {e:#}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(task) = cli.elevated.as_deref() {
        if let Err(e) = platform::run_elevated_task(task) {
            eprintln!("elevated task failed: {e:#}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(what) = cli.say.as_deref() {
        match what {
            "state" => {
                let persisted = store::load();
                let state = build_initial_state(&persisted);
                println!("{}", serde_json::to_string(&state).unwrap());
                return;
            }
            other => {
                eprintln!("unknown --say target: {other}");
                std::process::exit(2);
            }
        }
    }

    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");

    if let Some(req_json) = cli.send {
        match rt.block_on(transport::send_once(&req_json)) {
            Ok(reply) => {
                println!("{reply}");
                return;
            }
            Err(e) => {
                eprintln!("send failed: {e:#}");
                std::process::exit(1);
            }
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();

    let _guard = match platform::SingleInstance::acquire() {
        Ok(g) => g,
        Err(e) => {
            error!("{e:#}");
            std::process::exit(1);
        }
    };

    // Clean any orphaned virtual monitor from a previous crash before serving
    let _ = platform::restore_displays();

    let persisted = store::load();
    let initial = build_initial_state(&persisted);
    let (notify, _) = broadcast::channel(64);
    let (shutdown, mut shutdown_rx) = broadcast::channel(4);

    let identity = Arc::new(
        extramonitor_link::identity::Identity::load_or_create(&store::data_dir())
            .expect("create or load ExtraMonitor ECDSA P-256 identity"),
    );
    let trust = extramonitor_link::tls::TrustStore::new();
    for dev in &persisted.devices {
        if let Some(p_b64) = &dev.print {
            if let Ok(p) = extramonitor_link::identity::decode_print(p_b64) {
                trust.allow(p);
            }
        }
    }

    let runtime = Arc::new(EngineRuntime {
        identity,
        trust,
        active_qr: Mutex::new(None),
        state: Arc::new(RwLock::new(initial)),
        persisted: Mutex::new(persisted),
        sessions: Mutex::new(SessionManager::new()),
        dismissed: Mutex::new(HashSet::new()),
        debug_problem: Mutex::new(None),
        logs: Mutex::new(Vec::new()),
        notify: notify.clone(),
        shutdown,
    });

    info!("extramonitord listening on {}", transport::endpoint_name());

    rt.block_on(async move {
        let rt_handler = runtime.clone();
        let handler: transport::HandlerFn = Arc::new(move |req| {
            let r = rt_handler.clone();
            Box::pin(async move { r.handle_request(req).await })
        });
        let st = runtime.state.clone();
        tokio::select! {
            res = transport::serve(st, notify, handler) => {
                if let Err(e) = res {
                    error!("ipc server error: {e:#}");
                }
            }
            _ = shutdown_rx.recv() => {
                info!("extramonitord shutting down cleanly");
            }
            _ = tokio::signal::ctrl_c() => {
                info!("extramonitord interrupted");
                runtime.sessions.lock().await.stop_all();
                let _ = platform::restore_displays();
            }
        }
        // Small grace period so the final reply flushes
        tokio::time::sleep(Duration::from_millis(80)).await;
    });

    let _ = SystemTime::now().duration_since(UNIX_EPOCH);
}
