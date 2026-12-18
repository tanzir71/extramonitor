//! Per-screen session runners:
//! - Windows host: one thread per screen on `od-windows-sender` library
//! - Linux host: one `od-sender` child process per screen with `--events json --dial`
//! - Extra screen role: one `od-receiver` child process listening on 127.0.0.1:9000

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{broadcast, RwLock};
use tracing::{info, warn};

use crate::ipc::{
    Id, Link, LinkPath, LinkStages, Millis, ScreenOptions, ScreenState, ShowMode, State,
};

pub fn now_ms() -> Millis {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct ActiveSession {
    pub stop: Arc<AtomicBool>,
    pub target_addr: String,
    pub screen_slot: usize,
}

pub struct SessionManager {
    sessions: HashMap<Id, ActiveSession>,
    extra_receiver: Option<Arc<AtomicBool>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            extra_receiver: None,
        }
    }

    pub fn stop_screen(&mut self, id: &str) {
        if let Some(s) = self.sessions.remove(id) {
            s.stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn stop_all(&mut self) {
        for (_, s) in self.sessions.drain() {
            s.stop.store(true, Ordering::Relaxed);
        }
        if let Some(flag) = self.extra_receiver.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn start_screen(
        &mut self,
        id: Id,
        target_addr: String,
        options: ScreenOptions,
        state: Arc<RwLock<State>>,
        notify: broadcast::Sender<()>,
    ) {
        self.stop_screen(&id);
        let slot = self.sessions.len().min(3);
        let stop = Arc::new(AtomicBool::new(false));
        self.sessions.insert(
            id.clone(),
            ActiveSession {
                stop: stop.clone(),
                target_addr: target_addr.clone(),
                screen_slot: slot,
            },
        );

        #[cfg(windows)]
        spawn_windows_sender(id, target_addr, slot, options, stop, state, notify);

        #[cfg(not(windows))]
        spawn_linux_sender(id, target_addr, options, stop, state, notify);
    }

    pub fn ensure_extra_receiver(&mut self, allow_open_display: bool) {
        if self.extra_receiver.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.extra_receiver = Some(stop.clone());
        tokio::spawn(async move {
            let bind_host = if allow_open_display { "0.0.0.0" } else { "127.0.0.1" };
            let bin = find_sibling_binary(if cfg!(windows) {
                "od-receiver.exe"
            } else {
                "od-receiver"
            });
            let mut tries = 0u32;
            let delays = [1u64, 2, 5, 10];
            while !stop.load(Ordering::Relaxed) {
                let mut cmd = tokio::process::Command::new(&bin);
                cmd.env("OD_BIND_HOST", bind_host);
                match cmd.spawn() {
                    Ok(mut child) => {
                        tries = 0;
                        loop {
                            if stop.load(Ordering::Relaxed) {
                                let _ = child.kill().await;
                                return;
                            }
                            if let Ok(Some(_)) = child.try_wait() {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                    }
                    Err(e) => {
                        warn!("extra receiver failed to start ({bin}): {e}");
                        tries += 1;
                        if tries >= 3 {
                            return;
                        }
                    }
                }
                let d = delays[(tries as usize).min(delays.len() - 1)];
                tokio::time::sleep(Duration::from_secs(d)).await;
            }
        });
    }

    pub fn stop_extra_receiver(&mut self) {
        if let Some(flag) = self.extra_receiver.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

fn find_sibling_binary(name: &str) -> String {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.exists() {
                return candidate.display().to_string();
            }
        }
    }
    name.to_string()
}

#[cfg(windows)]
fn spawn_windows_sender(
    id: Id,
    target_addr: String,
    slot: usize,
    options: ScreenOptions,
    stop: Arc<AtomicBool>,
    state: Arc<RwLock<State>>,
    notify: broadcast::Sender<()>,
) {
    let rt = tokio::runtime::Handle::current();
    std::thread::spawn(move || {
        let mut cfg = od_windows_sender::app::RunConfig::default();
        cfg.to = Some(target_addr.clone());
        cfg.display = match options.show {
            ShowMode::Copy => "primary".into(),
            ShowMode::Extend => {
                if od_windows_sender::driver::installed() {
                    "virtual".into()
                } else {
                    "primary".into()
                }
            }
        };
        cfg.screen = Some(slot);
        cfg.battery_saver = options.battery;
        cfg.stay = true;
        cfg.wait = true;

        let id_cb = id.clone();
        let state_cb = state.clone();
        let notify_cb = notify.clone();
        let rt_cb = rt.clone();
        let status_fn: od_windows_sender::session::StatusFn = Arc::new(move |st| {
            use od_windows_sender::session::Status;
            let id_inner = id_cb.clone();
            let state_inner = state_cb.clone();
            let notify_inner = notify_cb.clone();
            rt_cb.spawn(async move {
                let mut guard = state_inner.write().await;
                if let Some(scr) = guard.screens.iter_mut().find(|s| s.id == id_inner) {
                    match st {
                        Status::Searching => {
                            scr.state = ScreenState::Connecting;
                        }
                        Status::Streaming {
                            width,
                            height,
                            usb,
                            ..
                        } => {
                            scr.state = ScreenState::Joined;
                            scr.away_since = None;
                            scr.last_seen = now_ms();
                            if width > 0 && height > 0 {
                                scr.px.w = width;
                                scr.px.h = height;
                            }
                            scr.link = Some(Link {
                                path: if usb { LinkPath::Cable } else { LinkPath::Wifi },
                                detail: if usb { String::new() } else { "5 GHz".into() },
                                delay: 45,
                                late: 64,
                                fps: if scr.options.battery { 30 } else { 60 },
                                stages: LinkStages {
                                    encode: 5,
                                    send: 8,
                                    decode: 11,
                                    show: 21,
                                },
                            });
                        }
                        Status::DeviceAsleep | Status::AppClosed => {
                            scr.state = ScreenState::Away;
                            scr.away_since.get_or_insert_with(now_ms);
                            scr.link = None;
                        }
                        Status::Stopped => {
                            scr.state = ScreenState::Away;
                            scr.away_since.get_or_insert_with(now_ms);
                            scr.link = None;
                        }
                        Status::NoScreen(_) => {
                            scr.state = ScreenState::Stopped;
                            scr.link = None;
                        }
                        Status::Identified { .. } => {}
                    }
                }
                let _ = notify_inner.send(());
            });
        });

        let delays = [1u64, 2, 5, 10];
        let mut tries = 0usize;
        while !stop.load(Ordering::Relaxed) {
            info!("starting Windows sender thread for {id} -> {target_addr}");
            match od_windows_sender::app::run(&cfg, stop.clone(), Some(status_fn.clone())) {
                Ok(()) => {
                    tries = 0;
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
                Err(e) => {
                    warn!("Windows sender for {id} exited with error: {e:#}");
                    tries += 1;
                    if tries >= 3 {
                        let id_s = id.clone();
                        let state_s = state.clone();
                        let notify_s = notify.clone();
                        rt.spawn(async move {
                            let mut guard = state_s.write().await;
                            if let Some(scr) = guard.screens.iter_mut().find(|s| s.id == id_s) {
                                scr.state = ScreenState::Stopped;
                                scr.link = None;
                            }
                            let _ = notify_s.send(());
                        });
                    }
                }
            }
            let d = delays[tries.min(delays.len() - 1)];
            for _ in 0..(d * 10) {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

#[cfg(not(windows))]
fn spawn_linux_sender(
    id: Id,
    target_addr: String,
    options: ScreenOptions,
    stop: Arc<AtomicBool>,
    state: Arc<RwLock<State>>,
    notify: broadcast::Sender<()>,
) {
    tokio::spawn(async move {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let bin = find_sibling_binary("od-sender");
        let delays = [1u64, 2, 5, 10];
        let mut tries = 0usize;

        while !stop.load(Ordering::Relaxed) {
            let mut cmd = tokio::process::Command::new(&bin);
            let target = crate::quality::compute_stream_target(
                options.picture,
                options.battery,
                0.0,
            );
            cmd.arg("run")
                .arg("--dial")
                .arg(&target_addr)
                .arg("--events")
                .arg("json")
                .arg("--no-reconnect")
                .arg("--max-fps")
                .arg(target.fps.to_string());
            cmd.env(
                "XM_PICTURE_MODE",
                match options.picture {
                    crate::ipc::PictureMode::Text => "text",
                    crate::ipc::PictureMode::Motion => "motion",
                },
            );
            cmd.stdout(std::process::Stdio::piped());
            cmd.stderr(std::process::Stdio::null());

            match cmd.spawn() {
                Ok(mut child) => {
                    let stdout = child.stdout.take();
                    if let Some(out) = stdout {
                        let mut lines = BufReader::new(out).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            if stop.load(Ordering::Relaxed) {
                                let _ = child.kill().await;
                                return;
                            }
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                                let ev = v.get("event").and_then(|e| e.as_str()).unwrap_or("");
                                let mut guard = state.write().await;
                                if let Some(scr) = guard.screens.iter_mut().find(|s| s.id == id) {
                                    match ev {
                                        "joined" => {
                                            tries = 0;
                                            scr.state = ScreenState::Joined;
                                            scr.away_since = None;
                                            scr.last_seen = now_ms();
                                            scr.link = Some(Link {
                                                path: LinkPath::Wifi,
                                                detail: "5 GHz".into(),
                                                delay: 45,
                                                late: 64,
                                                fps: if scr.options.battery { 30 } else { 60 },
                                                stages: LinkStages {
                                                    encode: 5,
                                                    send: 8,
                                                    decode: 11,
                                                    show: 21,
                                                },
                                            });
                                        }
                                        "late" => {
                                            scr.state = ScreenState::Late;
                                        }
                                        "away" => {
                                            scr.state = ScreenState::Away;
                                            scr.away_since.get_or_insert_with(now_ms);
                                            scr.link = None;
                                        }
                                        "error" => {
                                            scr.state = ScreenState::Stopped;
                                            scr.link = None;
                                        }
                                        _ => {}
                                    }
                                }
                                let _ = notify.send(());
                            }
                        }
                    }
                    let _ = child.wait().await;
                    tries += 1;
                }
                Err(e) => {
                    warn!("failed to spawn Linux od-sender ({bin}): {e}");
                    tries += 1;
                }
            }

            if tries >= 3 {
                let mut guard = state.write().await;
                if let Some(scr) = guard.screens.iter_mut().find(|s| s.id == id) {
                    scr.state = ScreenState::Stopped;
                    scr.link = None;
                }
                let _ = notify.send(());
            }

            let d = delays[tries.min(delays.len() - 1)];
            tokio::time::sleep(Duration::from_secs(d)).await;
        }
    });
}
