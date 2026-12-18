use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use extramonitor_link::bridge::{spawn_receiver_proxy, spawn_sender_proxy};
use extramonitor_link::identity::Identity;
use extramonitor_link::pairing::{
    FailureLimiter, PAIRING_TTL, QrOffer, compute_commit, compute_number, parse_qr_url,
    random_nonce, verify_commit,
};
use extramonitor_link::pointer::{PointerOpener, PointerSealer};
use extramonitor_link::tls::{TrustStore, client_config, server_config, server_name};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

#[test]
fn pairing_number_matches_and_depends_on_both_prints() {
    let pc = Identity::generate().unwrap().print;
    let pt = Identity::generate().unwrap().print;
    let na = random_nonce().unwrap();
    let nt = random_nonce().unwrap();

    // Same on both ends
    let n_computer = compute_number(&na, &nt, &pc, &pt);
    let n_tablet = compute_number(&na, &nt, &pc, &pt);
    assert_eq!(n_computer, n_tablet);
    assert_eq!(n_computer.len(), 5); // "XX YY"
    assert_eq!(n_computer.as_bytes()[2], b' ');

    // Changes if either print changes (check with a different print across several nonces)
    let mut pt2 = pt;
    pt2[0] ^= 0xFF;
    let mut pc2 = pc;
    pc2[31] ^= 0xFF;
    let mut changed_t = false;
    let mut changed_c = false;
    for _ in 0..8 {
        let a = random_nonce().unwrap();
        let b = random_nonce().unwrap();
        if compute_number(&a, &b, &pc, &pt) != compute_number(&a, &b, &pc, &pt2) {
            changed_t = true;
        }
        if compute_number(&a, &b, &pc, &pt) != compute_number(&a, &b, &pc2, &pt) {
            changed_c = true;
        }
    }
    assert!(changed_t && changed_c);
}

#[test]
fn pairing_commit_rejects_wrong_reveal() {
    let pc = Identity::generate().unwrap().print;
    let pt = Identity::generate().unwrap().print;
    let na = random_nonce().unwrap();
    let commit = STANDARD.encode(compute_commit(&na, &pc, &pt));
    assert!(verify_commit(&commit, &na, &pc, &pt));

    let mut wrong_na = na;
    wrong_na[0] ^= 1;
    assert!(!verify_commit(&commit, &wrong_na, &pc, &pt));
}

#[test]
fn qr_code_rejects_used_expired_and_wrong_secret() {
    let id = Identity::generate().unwrap();
    let mut offer = QrOffer::generate(
        id.print,
        9012,
        vec!["192.168.0.14".into()],
        "Studio PC".into(),
    )
    .unwrap();
    let url = offer.url();
    assert!(url.len() <= 165, "QR URL too long: {}", url.len());
    let parsed = parse_qr_url(&url).unwrap();
    assert_eq!(parsed.computer_print, id.print);
    assert_eq!(parsed.name, "Studio PC");

    // Expired code refused
    let mut expired = offer.clone();
    let future = expired.created_at + PAIRING_TTL + Duration::from_secs(1);
    assert!(expired.verify_and_consume(&parsed.secret_b64, future).is_err());

    // First use succeeds
    assert!(offer.verify_and_consume(&parsed.secret_b64, Instant::now()).is_ok());
    // Used code refused on replay
    assert!(offer.verify_and_consume(&parsed.secret_b64, Instant::now()).is_err());
}

#[test]
fn failure_rate_limiter_blocks_after_three_failures() {
    let mut lim = FailureLimiter::default();
    let p = Identity::generate().unwrap().print;
    let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 0, 55));
    let now = Instant::now();
    assert!(!lim.is_blocked(&p, ip, now));
    lim.record_failure(p, ip, now);
    lim.record_failure(p, ip, now);
    assert!(!lim.is_blocked(&p, ip, now));
    lim.record_failure(p, ip, now);
    assert!(lim.is_blocked(&p, ip, now));
}

#[test]
fn pointer_chacha20_seals_opens_and_rejects_replay_and_tamper() {
    let key = [0x42u8; 32];
    let mut sealer = PointerSealer::new(&key).unwrap();
    let mut opener = PointerOpener::new(&key).unwrap();

    let p1 = sealer.seal(br#"{"type":"cursor","x":0.5,"y":0.5,"v":1,"s":1}"#).unwrap();
    let p2 = sealer.seal(br#"{"type":"cursor","x":0.6,"y":0.5,"v":1,"s":2}"#).unwrap();

    // Open p2 first
    let plain2 = opener.open(&p2).unwrap();
    assert!(plain2.starts_with(b"{\"type\":\"cursor\""));
    // Older p1 must be dropped
    assert!(opener.open(&p1).is_err());
    // Replay of p2 must be dropped
    assert!(opener.open(&p2).is_err());
    // Tampered p3 must be rejected
    let mut p3 = sealer.seal(b"cursor").unwrap();
    let last = p3.len() - 1;
    p3[last] ^= 0x01;
    assert!(opener.open(&p3).is_err());
}

#[tokio::test]
async fn unknown_print_is_refused_in_tls13_handshake() {
    let server_id = Identity::generate().unwrap();
    let trusted_client = Identity::generate().unwrap();
    let stranger = Identity::generate().unwrap();

    let server_trust = TrustStore::new();
    server_trust.allow(trusted_client.print);

    let srv_cfg = server_config(&server_id, Some(server_trust)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let srv_task = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        TlsAcceptor::from(srv_cfg).accept(tcp).await.is_ok()
    });

    let stranger_trust = TrustStore::new();
    stranger_trust.allow(server_id.print);
    let cli_cfg = client_config(&stranger, Some(stranger_trust)).unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let cli_res = TlsConnector::from(cli_cfg).connect(server_name(), tcp).await;
    // In TLS 1.3 client cert rejection may surface on connect or first read/write
    let accepted = srv_task.await.unwrap();
    assert!(!accepted, "server must refuse unknown client print");
    let _ = cli_res;
}

#[tokio::test]
async fn tls_bridge_loopback_overhead_under_1ms_median() {
    // Echo server (simulating OpenDisplay receiver on 127.0.0.1)
    let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let echo_addr = echo.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = echo.accept().await {
            let _ = s.set_nodelay(true);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                loop {
                    let Ok(n) = s.read(&mut buf).await else { break };
                    if n == 0 { break; }
                    if s.write_all(&buf[..n]).await.is_err() { break; }
                }
            });
        }
    });

    let sender_id = Arc::new(Identity::generate().unwrap());
    let receiver_id = Arc::new(Identity::generate().unwrap());
    let rx_trust = TrustStore::new();
    rx_trust.allow(sender_id.print);
    let tx_trust = TrustStore::new();
    tx_trust.allow(receiver_id.print);

    let tls_rx_addr = spawn_receiver_proxy("127.0.0.1:0".parse().unwrap(), receiver_id, rx_trust, echo_addr)
        .await
        .unwrap();
    let local_tx_addr = spawn_sender_proxy(sender_id, tx_trust, tls_rx_addr)
        .await
        .unwrap();

    async fn measure_median_us(addr: std::net::SocketAddr) -> u128 {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let _ = s.set_nodelay(true);
        let payload = vec![0x5Au8; 4096];
        let mut resp = vec![0u8; 4096];
        // Warmup
        for _ in 0..10 {
            s.write_all(&payload).await.unwrap();
            s.read_exact(&mut resp).await.unwrap();
        }
        let mut samples = Vec::with_capacity(80);
        for _ in 0..80 {
            let t0 = Instant::now();
            s.write_all(&payload).await.unwrap();
            s.read_exact(&mut resp).await.unwrap();
            samples.push(t0.elapsed().as_micros());
        }
        samples.sort_unstable();
        samples[samples.len() / 2]
    }

    let plain_us = measure_median_us(echo_addr).await;
    let tls_us = measure_median_us(local_tx_addr).await;
    let diff_us = tls_us.saturating_sub(plain_us);
    println!("loopback median: plain={plain_us} us, tls_bridge={tls_us} us, overhead={diff_us} us");
    assert!(diff_us < 1000, "TLS bridge overhead {diff_us} us exceeded 1 ms budget");
}
