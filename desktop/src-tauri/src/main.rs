#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, RwLock};

struct BridgeState {
    latest: Arc<RwLock<Option<Value>>>,
    tx: mpsc::UnboundedSender<(String, tokio::sync::oneshot::Sender<Result<Value, String>>)>,
    quitting: Arc<AtomicBool>,
}

fn ipc_endpoint() -> String {
    #[cfg(windows)]
    {
        let mut sid = 0u32;
        unsafe {
            let pid = windows::Win32::System::Threading::GetCurrentProcessId();
            let _ = windows::Win32::System::RemoteDesktop::ProcessIdToSessionId(pid, &mut sid);
        }
        format!(r"\\.\pipe\extramonitor-{sid}")
    }
    #[cfg(unix)]
    {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        dir.join("extramonitor.sock").display().to_string()
    }
}

fn spawn_sibling_engine(args: &[&str]) -> bool {
    let bin_name = if cfg!(windows) {
        "extramonitord.exe"
    } else {
        "extramonitord"
    };
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(bin_name));
            if let Some(p) = dir.parent().and_then(|d| d.parent()).and_then(|d| d.parent()) {
                candidates.push(p.join("engine/target/debug").join(bin_name));
                candidates.push(p.join("engine/target/release").join(bin_name));
            }
        }
    }
    for cand in candidates {
        if cand.exists() {
            let mut cmd = std::process::Command::new(&cand);
            for a in args {
                cmd.arg(a);
            }
            if cmd.spawn().is_ok() {
                return true;
            }
        }
    }
    let mut cmd = std::process::Command::new(bin_name);
    for a in args {
        cmd.arg(a);
    }
    cmd.spawn().is_ok()
}

fn open_or_focus_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("ExtraMonitor")
        .inner_size(960.0, 620.0)
        .min_inner_size(840.0, 560.0)
        .decorations(false)
        .resizable(true)
        .build();
}

#[tauri::command]
async fn get_state(state: tauri::State<'_, BridgeState>) -> Result<Value, String> {
    if let Some(v) = state.latest.read().await.clone() {
        Ok(v)
    } else {
        Err("waiting for engine".into())
    }
}

#[tauri::command]
async fn send_request(
    request: Value,
    state: tauri::State<'_, BridgeState>,
) -> Result<Value, String> {
    let line = serde_json::to_string(&request).map_err(|e| e.to_string())?;
    let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
    state
        .tx
        .send((line, reply_tx))
        .map_err(|_| "engine bridge closed".to_string())?;
    tokio::time::timeout(Duration::from_secs(10), reply_rx)
        .await
        .map_err(|_| "engine timed out".to_string())?
        .map_err(|_| "engine dropped reply".to_string())?
}

fn start_ipc_loop(
    app: AppHandle,
    latest: Arc<RwLock<Option<Value>>>,
    mut rx: mpsc::UnboundedReceiver<(String, tokio::sync::oneshot::Sender<Result<Value, String>>)>,
) {
    tauri::async_runtime::spawn(async move {
        let ep = ipc_endpoint();
        let mut tried_spawn = false;
        loop {
            match connect_ipc(&ep).await {
                Ok(stream) => {
                    tried_spawn = false;
                    let (r, mut w) = tokio::io::split(stream);
                    let mut lines = BufReader::new(r).lines();
                    let mut pending: std::collections::HashMap<
                        u64,
                        tokio::sync::oneshot::Sender<Result<Value, String>>,
                    > = std::collections::HashMap::new();

                    loop {
                        tokio::select! {
                            line = lines.next_line() => {
                                match line {
                                    Ok(Some(text)) => {
                                        if let Ok(v) = serde_json::from_str::<Value>(&text) {
                                            match v.get("type").and_then(|t| t.as_str()) {
                                                Some("state") => {
                                                    *latest.write().await = Some(v.clone());
                                                    let _ = app.emit("engine-state", v);
                                                }
                                                Some("reply") => {
                                                    if let Some(n) = v.get("n").and_then(|x| x.as_u64()) {
                                                        if let Some(tx) = pending.remove(&n) {
                                                            let _ = tx.send(Ok(v));
                                                        }
                                                    }
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                    _ => break,
                                }
                            }
                            req = rx.recv() => {
                                let Some((line, reply_tx)) = req else { return; };
                                let n = serde_json::from_str::<Value>(&line)
                                    .ok()
                                    .and_then(|v| v.get("n").and_then(|x| x.as_u64()))
                                    .unwrap_or(0);
                                if w.write_all(line.as_bytes()).await.is_err()
                                    || w.write_all(b"\n").await.is_err()
                                    || w.flush().await.is_err()
                                {
                                    let _ = reply_tx.send(Err("engine disconnected".into()));
                                    break;
                                }
                                pending.insert(n, reply_tx);
                            }
                        }
                    }
                    for (_, tx) in pending.drain() {
                        let _ = tx.send(Err("engine disconnected".into()));
                    }
                }
                Err(_) => {
                    if !tried_spawn {
                        tried_spawn = true;
                        let _ = spawn_sibling_engine(&[]);
                    }
                    tokio::time::sleep(Duration::from_millis(600)).await;
                }
            }
        }
    });
}

#[cfg(windows)]
async fn connect_ipc(
    ep: &str,
) -> Result<tokio::net::windows::named_pipe::NamedPipeClient, std::io::Error> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(ep)
}

#[cfg(unix)]
async fn connect_ipc(ep: &str) -> Result<tokio::net::UnixStream, std::io::Error> {
    tokio::net::UnixStream::connect(ep).await
}

fn main() {
    if std::env::args().any(|a| a == "--restore") {
        let _ = spawn_sibling_engine(&["--restore"]);
        return;
    }
    let start_in_tray = std::env::args().any(|a| a == "--tray");

    let latest: Arc<RwLock<Option<Value>>> = Arc::new(RwLock::new(None));
    let (tx, rx) = mpsc::unbounded_channel();
    let quitting = Arc::new(AtomicBool::new(false));

    let bridge = BridgeState {
        latest: latest.clone(),
        tx: tx.clone(),
        quitting: quitting.clone(),
    };

    let app = tauri::Builder::default()
        .manage(bridge)
        .invoke_handler(tauri::generate_handler![get_state, send_request])
        .setup(move |app| {
            let handle = app.handle().clone();
            start_ipc_loop(handle.clone(), latest.clone(), rx);

            let open_item = MenuItem::with_id(app, "open", "Open the desk", true, None::<&str>)?;
            let add_item = MenuItem::with_id(app, "add", "Add a screen", true, None::<&str>)?;
            let pause_item = MenuItem::with_id(app, "pause", "Pause everything", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &add_item, &pause_item, &quit_item])?;

            let tx_menu = tx.clone();
            let q_menu = quitting.clone();
            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("ExtraMonitor")
                .on_menu_event(move |app, ev| match ev.id.as_ref() {
                    "open" => open_or_focus_window(app),
                    "add" => {
                        open_or_focus_window(app);
                        let (rtx, _) = tokio::sync::oneshot::channel();
                        let _ = tx_menu.send((r#"{"n":9001,"do":"addScreen"}"#.into(), rtx));
                    }
                    "pause" => {
                        let (rtx, _) = tokio::sync::oneshot::channel();
                        let _ = tx_menu.send((r#"{"n":9002,"do":"pause","on":true}"#.into(), rtx));
                    }
                    "quit" => {
                        q_menu.store(true, Ordering::Relaxed);
                        let (rtx, _) = tokio::sync::oneshot::channel();
                        let _ = tx_menu.send((r#"{"n":9003,"do":"quit"}"#.into(), rtx));
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        open_or_focus_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            if start_in_tray {
                // Launched at sign-in (`--tray`): destroy the initial webview window so the app sits silently in the tray.
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.close();
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error building ExtraMonitor window");

    app.run(move |handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let st = handle.state::<BridgeState>();
            if !st.quitting.load(Ordering::Relaxed) {
                // Closing the window destroys the webview (zero webview memory) while tray stays alive.
                api.prevent_exit();
            }
        }
    });
}
