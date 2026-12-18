//! `extramonitord`: the ExtraMonitor background engine binary.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clap::Parser;
use tokio::sync::broadcast;
use tracing::{error, info};

use extramonitord::{build_initial_state, platform, store, transport, EngineRuntime};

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

    // Clean any orphaned virtual monitor from a previous crash before serving (`07-PROBLEMS.md`)
    let _ = platform::restore_displays();

    let persisted = store::load();
    let (notify, _) = broadcast::channel(64);
    let (shutdown, mut shutdown_rx) = broadcast::channel(4);

    let identity = Arc::new(
        extramonitor_link::identity::Identity::load_or_create(&store::data_dir())
            .expect("create or load ExtraMonitor ECDSA P-256 identity"),
    );

    let runtime = EngineRuntime::new(identity, persisted, notify.clone(), shutdown);

    info!("extramonitord listening on {}", transport::endpoint_name());

    rt.block_on(async move {
        // Start same-Wi-Fi mDNS advertisement & peer discovery immediately
        runtime.start_discovery().await;

        let rt_health = runtime.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                rt_health.run_health_tick().await;
            }
        });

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
        tokio::time::sleep(Duration::from_millis(80)).await;
    });

    let _ = SystemTime::now().duration_since(UNIX_EPOCH);
}
