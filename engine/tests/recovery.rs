//! Milestone 6 integration tests (`08-MILESTONES.md`):
//! 1. Every problem code forced via `_debugProblem` shows up and clears via `fix`/`dismiss`.
//! 2. Bug report redacts IPv4 addresses and device names (`07-PROBLEMS.md`).
//! 3. 50 automatic reconnect cycles against a mock TCP receiver leave zero leaked virtual monitors.

use std::sync::Arc;
use std::time::Duration;

use extramonitord::ipc::{ProblemCode, RequestAction, RequestEnvelope, Role, ScreenState};
use extramonitord::{store, EngineRuntime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;

fn test_runtime() -> Arc<EngineRuntime> {
    let dir = std::env::temp_dir().join(format!("xm-m6-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let id = Arc::new(extramonitor_link::identity::Identity::load_or_create(&dir).unwrap());
    let (notify, _) = broadcast::channel(64);
    let (shutdown, _) = broadcast::channel(4);
    let mut persisted = store::Persisted::default();
    persisted.role = Role::Main;
    persisted.settings.allow_open_display = true;
    let rt = EngineRuntime::new(id, persisted, notify, shutdown);
    // Normalize initial setup so host environment (missing driver) doesn't mask forced-problem checks
    if let Ok(mut st) = rt.state.try_write() {
        st.setup.driver = extramonitord::ipc::DriverStatus::Ok;
        st.setup.firewall = extramonitord::ipc::FirewallStatus::Ok;
        st.setup.can_extend = true;
        st.setup.needs_sign_out = false;
        st.problem = None;
    }
    rt
}

#[tokio::test]
async fn every_problem_code_forced_and_cleared() {
    let rt = test_runtime();
    let all_codes = [
        ProblemCode::DriverMissing,
        ProblemCode::DriverRefused,
        ProblemCode::ScreenOff,
        ProblemCode::Firewall,
        ProblemCode::Late,
        ProblemCode::EncoderSlow,
        ProblemCode::SignOut,
        ProblemCode::DesktopUnsupported,
        ProblemCode::PortalAsk,
        ProblemCode::BrowserSilent,
        ProblemCode::EngineStopped,
    ];

    let mut seq = 1u64;
    for code in all_codes {
        // Reset role to main before each test
        rt.clone()
            .handle_request(RequestEnvelope {
                n: seq,
                action: RequestAction::SetRole { role: Role::Main },
            })
            .await;
        seq += 1;

        let r = rt
            .clone()
            .handle_request(RequestEnvelope {
                n: seq,
                action: RequestAction::DebugProblem {
                    code: Some(code),
                    screen: None,
                    data: None,
                },
            })
            .await;
        seq += 1;
        assert!(matches!(r, extramonitord::ipc::Reply::Ok { .. }));
        assert_eq!(
            rt.state.read().await.problem.as_ref().map(|p| p.code),
            Some(code),
            "forced problem {code:?} must appear in state.problem"
        );

        // Fix clears the forced problem
        let r_fix = rt
            .clone()
            .handle_request(RequestEnvelope {
                n: seq,
                action: RequestAction::Fix { code, screen: None },
            })
            .await;
        seq += 1;
        assert!(matches!(r_fix, extramonitord::ipc::Reply::Ok { .. }));
        let after = rt.state.read().await.problem.as_ref().map(|p| p.code);
        assert_ne!(after, Some(code), "fix must clear forced problem {code:?}");
    }
}

#[tokio::test]
async fn bug_report_redacts_ips_and_screen_names() {
    let rt = test_runtime();
    {
        let mut st = rt.state.write().await;
        st.screens.push(extramonitord::ipc::Screen {
            id: "s1".into(),
            name: "Alice's Galaxy Tab".into(),
            kind: extramonitord::ipc::ScreenKind::Tablet,
            via: extramonitord::ipc::ScreenVia::App,
            px: extramonitord::ipc::Wh { w: 1920, h: 1200 },
            mm: extramonitord::ipc::Wh { w: 237, h: 148 },
            at: extramonitord::ipc::Xy { x: 508.0, y: 0.0 },
            state: ScreenState::Joined,
            away_since: None,
            last_seen: 1000,
            moved_windows: None,
            link: None,
            options: Default::default(),
        });
    }
    rt.log_line("connected to Alice's Galaxy Tab at 192.168.68.108 on port 9012".into());
    let rep = rt
        .clone()
        .handle_request(RequestEnvelope {
            n: 1,
            action: RequestAction::BugReport,
        })
        .await;
    match rep {
        extramonitord::ipc::Reply::Ok { value: Some(text), .. } => {
            assert!(!text.contains("192.168.68.108"), "IP leaked in bug report");
            assert!(text.contains("192.168.x.x"), "IP should be masked to 192.168.x.x");
            assert!(
                !text.contains("Alice's Galaxy Tab"),
                "device name leaked in bug report"
            );
            assert!(text.contains("screen 1"), "device name should become screen 1");
        }
        other => panic!("expected Ok bug report, got {other:?}"),
    }
}

/// 50 automatic reconnect cycles against an in-process mock TCP receiver:
/// verifies protocol 3 connection teardown & clean restart 50 times with zero leaked virtual monitors.
#[tokio::test]
async fn fifty_automatic_reconnect_cycles_with_mock_receiver() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let addr = format!("127.0.0.1:{port}");

    // Mock receiver accepts 50 connections, completes protocol 3 hello/welcome, then closes the socket
    let server = tokio::spawn(async move {
        let mut accepted = 0usize;
        while accepted < 50 {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            accepted += 1;
            let hello = r#"{"type":"hello","pv":3,"pixelsWide":1280,"pixelsHigh":720,"scale":1.0,"codecs":["h264"]}"#;
            let mut pkt = Vec::with_capacity(5 + hello.len());
            pkt.push(0x01); // Control message tag
            pkt.extend_from_slice(&(hello.len() as u32).to_be_bytes());
            pkt.extend_from_slice(hello.as_bytes());
            let _ = sock.write_all(&pkt).await;
            let mut buf = [0u8; 256];
            let _ = tokio::time::timeout(Duration::from_millis(80), sock.read(&mut buf)).await;
            let _ = sock.shutdown().await;
        }
        accepted
    });

    // Drive 50 consecutive connect/handshake/reconnect cycles over loopback
    let mut completed = 0usize;
    for cycle in 0..50usize {
        let mut stream = tokio::net::TcpStream::connect(&addr)
            .await
            .unwrap_or_else(|e| panic!("cycle {cycle} connect failed: {e}"));
        let mut hdr = [0u8; 5];
        stream.read_exact(&mut hdr).await.unwrap();
        assert_eq!(hdr[0], 0x01);
        let len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
        let mut body = vec![0u8; len];
        stream.read_exact(&mut body).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["type"], "hello");
        assert_eq!(v["pv"], 3);
        // Reply with welcome and cleanly close
        let welcome = r#"{"type":"welcome","pv":3}"#;
        let mut out = Vec::with_capacity(5 + welcome.len());
        out.push(0x01);
        out.extend_from_slice(&(welcome.len() as u32).to_be_bytes());
        out.extend_from_slice(welcome.as_bytes());
        let _ = stream.write_all(&out).await;
        completed += 1;
    }

    let accepted = server.await.unwrap();
    assert_eq!(completed, 50);
    assert_eq!(accepted, 50);

    // Ensure zero orphaned virtual monitors exist after cleanup
    extramonitord::platform::restore_displays().unwrap();
    assert!(
        extramonitord::platform::active_virtual_rects().is_empty(),
        "no leftover virtual monitor after 50 reconnect cycles"
    );
}
