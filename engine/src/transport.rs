//! IPC transport:
//! - Windows: `\\.\pipe\extramonitor-<session id>`
//! - Linux: `$XDG_RUNTIME_DIR/extramonitor.sock` (mode 0600)
//! Newline-delimited UTF-8 JSON.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{broadcast, RwLock};
use tracing::debug;

use crate::ipc::{Reply, RequestEnvelope, State};

pub fn endpoint_name() -> String {
    #[cfg(windows)]
    {
        let sid = current_session_id();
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

#[cfg(windows)]
fn current_session_id() -> u32 {
    unsafe {
        let mut sid = 0u32;
        let pid = windows::Win32::System::Threading::GetCurrentProcessId();
        let _ = windows::Win32::System::RemoteDesktop::ProcessIdToSessionId(pid, &mut sid);
        sid
    }
}

/// Send one request to a running `extramonitord` over the IPC pipe/socket and return its reply line.
pub async fn send_once(req_json: &str) -> Result<String> {
    let ep = endpoint_name();
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;
        let mut client = ClientOptions::new().open(&ep)?;
        client.write_all(req_json.as_bytes()).await?;
        client.write_all(b"\n").await?;
        client.flush().await?;
        let mut lines = BufReader::new(client).lines();
        while let Some(line) = lines.next_line().await? {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                if v.get("type").and_then(|t| t.as_str()) == Some("reply") {
                    return Ok(line);
                }
            }
        }
        anyhow::bail!("daemon closed IPC without a reply")
    }
    #[cfg(unix)]
    {
        use tokio::net::UnixStream;
        let mut client = UnixStream::connect(&ep).await?;
        client.write_all(req_json.as_bytes()).await?;
        client.write_all(b"\n").await?;
        client.flush().await?;
        let mut lines = BufReader::new(client).lines();
        while let Some(line) = lines.next_line().await? {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                if v.get("type").and_then(|t| t.as_str()) == Some("reply") {
                    return Ok(line);
                }
            }
        }
        anyhow::bail!("daemon closed IPC without a reply")
    }
}

pub type HandlerFn = Arc<
    dyn Fn(RequestEnvelope) -> std::pin::Pin<Box<dyn std::future::Future<Output = Reply> + Send>>
        + Send
        + Sync,
>;

pub async fn serve(
    state: Arc<RwLock<State>>,
    notify: broadcast::Sender<()>,
    handler: HandlerFn,
) -> Result<()> {
    let ep = endpoint_name();

    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ServerOptions;
        let mut first = true;
        loop {
            let mut opts = ServerOptions::new();
            if first {
                opts.first_pipe_instance(true);
                first = false;
            }
            let server = opts.create(&ep)?;
            server.connect().await?;
            let st = state.clone();
            let rx = notify.subscribe();
            let h = handler.clone();
            tokio::spawn(async move {
                if let Err(e) = handle_conn(server, st, rx, h).await {
                    debug!("ipc client ended: {e:#}");
                }
            });
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        use tokio::net::UnixListener;
        let _ = std::fs::remove_file(&ep);
        let listener = UnixListener::bind(&ep)?;
        let _ = std::fs::set_permissions(&ep, std::fs::Permissions::from_mode(0o600));
        loop {
            let (stream, _) = listener.accept().await?;
            let st = state.clone();
            let rx = notify.subscribe();
            let h = handler.clone();
            tokio::spawn(async move {
                if let Err(e) = handle_conn(stream, st, rx, h).await {
                    debug!("ipc client ended: {e:#}");
                }
            });
        }
    }
}

async fn handle_conn<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    state: Arc<RwLock<State>>,
    mut rx: broadcast::Receiver<()>,
    handler: HandlerFn,
) -> Result<()> {
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut lines = BufReader::new(read_half).lines();

    // Push initial full state on connect
    {
        let snap = serde_json::to_string(&*state.read().await)?;
        write_half.write_all(snap.as_bytes()).await?;
        write_half.write_all(b"\n").await?;
        write_half.flush().await?;
    }

    let mut last_push = tokio::time::Instant::now();
    loop {
        tokio::select! {
            res = lines.next_line() => {
                match res {
                    Ok(Some(line)) => {
                        if line.trim().is_empty() { continue; }
                        let reply = match serde_json::from_str::<RequestEnvelope>(&line) {
                            Ok(req) => handler(req).await,
                            Err(e) => Reply::err(0, format!("bad request: {e}")),
                        };
                        let rline = serde_json::to_string(&reply)?;
                        write_half.write_all(rline.as_bytes()).await?;
                        write_half.write_all(b"\n").await?;
                        write_half.flush().await?;
                    }
                    Ok(None) => return Ok(()),
                    Err(e) => return Err(e.into()),
                }
            }
            ev = rx.recv() => {
                match ev {
                    Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {
                        // Throttle state pushes to at most 10 per second
                        let elapsed = last_push.elapsed();
                        if elapsed < Duration::from_millis(100) {
                            tokio::time::sleep(Duration::from_millis(100) - elapsed).await;
                        }
                        let snap = serde_json::to_string(&*state.read().await)?;
                        write_half.write_all(snap.as_bytes()).await?;
                        write_half.write_all(b"\n").await?;
                        write_half.flush().await?;
                        last_push = tokio::time::Instant::now();
                    }
                    Err(broadcast::error::RecvError::Closed) => return Ok(()),
                }
            }
        }
    }
}
