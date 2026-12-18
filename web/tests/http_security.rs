//! Milestone 7 security & lifecycle tests for `extramonitor-web` HTTP 9013 server (`03-SECURITY.md` & `11-BROWSER.md`).

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use extramonitor_web::{WebConfig, WebEvent, WebServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

async fn start_test_server() -> (WebServer, mpsc::UnboundedReceiver<WebEvent>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let cfg = WebConfig {
        computer_name: "Studio PC".into(),
        http_port: 0,
        rtc_port: 0,
        lan_ips: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        local_host: Some("studio-pc.local".into()),
    };
    let srv = WebServer::start(cfg, tx).await.unwrap();
    (srv, rx)
}

async fn raw_http(port: u16, req: &[u8]) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(req).await.unwrap();
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut out)).await;
    String::from_utf8_lossy(&out).into_owned()
}

#[tokio::test]
async fn tls_0x16_first_byte_closes_immediately() {
    let (srv, _rx) = start_test_server().await;
    let mut s = TcpStream::connect(("127.0.0.1", srv.http_addr.port()))
        .await
        .unwrap();
    // TLS ClientHello starts with 0x16
    s.write_all(&[0x16, 0x03, 0x01, 0x00, 0x05]).await.unwrap();
    let mut buf = [0u8; 32];
    let n = tokio::time::timeout(Duration::from_millis(500), s.read(&mut buf))
        .await
        .expect("server must close immediately on 0x16")
        .unwrap();
    assert_eq!(n, 0, "must receive EOF with 0 bytes on HTTPS attempt");
    srv.shutdown().await;
}

#[tokio::test]
async fn host_and_origin_headers_enforced_and_csp_exact() {
    let (srv, _rx) = start_test_server().await;
    let port = srv.http_addr.port();

    // DNS rebinding attempt with foreign Host header => 403
    let evil = raw_http(
        port,
        format!("GET / HTTP/1.1\r\nHost: evil.example:{port}\r\n\r\n").as_bytes(),
    )
    .await;
    assert!(evil.starts_with("HTTP/1.1 403"), "expected 403, got {evil}");

    // Allowed host => 200 with exact CSP, Referrer-Policy, Cache-Control, and <60 KB total
    let ok = raw_http(
        port,
        format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes(),
    )
    .await;
    assert!(ok.starts_with("HTTP/1.1 200"));
    assert!(ok.contains(
        "Content-Security-Policy: default-src 'self'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'"
    ));
    assert!(ok.contains("Referrer-Policy: no-referrer"));
    assert!(ok.contains("Cache-Control: no-store"));

    let css = raw_http(
        port,
        format!("GET /app.css HTTP/1.1\r\nHost: studio-pc.local:{port}\r\n\r\n").as_bytes(),
    )
    .await;
    assert!(css.starts_with("HTTP/1.1 200"));

    let js = raw_http(
        port,
        format!("GET /app.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes(),
    )
    .await;
    assert!(js.starts_with("HTTP/1.1 200"));
    assert!(
        ok.len() + css.len() + js.len() < 60_000,
        "browser page assets must stay under 60 KB"
    );

    // Cross-origin POST => 403
    let body = r#"{"kind":"Mac","w":1920,"h":1080,"dpr":2,"h264":["42e01f"]}"#;
    let bad_origin = raw_http(
        port,
        format!(
            "POST /ask HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://attacker.test\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
    .await;
    assert!(bad_origin.starts_with("HTTP/1.1 403"));

    srv.shutdown().await;
}

#[tokio::test]
async fn three_refusals_block_and_shutdown_closes_port() {
    let (srv, mut rx) = start_test_server().await;
    let port = srv.http_addr.port();
    let body = r#"{"kind":"Mac","w":1920,"h":1080,"dpr":2,"h264":["42e01f"]}"#;

    for _ in 0..3 {
        let resp = raw_http(
            port,
            format!(
                "POST /ask HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 200"), "resp={resp}");
        let ev = rx.recv().await.unwrap();
        let WebEvent::Ask { ticket, .. } = ev else {
            panic!("expected Ask event");
        };
        srv.answer_ticket(&ticket, false).await.unwrap();
    }

    // 4th attempt within 10 minutes must be blocked with 429
    let blocked = raw_http(
        port,
        format!(
            "POST /ask HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
    .await;
    assert!(blocked.starts_with("HTTP/1.1 429"), "expected 429, got {blocked}");

    srv.shutdown().await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(
        TcpStream::connect(("127.0.0.1", port)).await.is_err(),
        "port 9013 must be closed after shutdown"
    );
}
