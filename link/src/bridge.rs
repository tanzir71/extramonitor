//! Non-buffering TLS 1.3 TCP proxy bridge (`02-ARCHITECTURE.md`):
//! - Reads at most 32 KB ahead
//! - `TCP_NODELAY` on both sides
//! - `SO_SNDBUF = 256 KB` on the outer TLS socket
//! - Closes both sides immediately when either side closes
//! - Rewrites `hello.cursorPort` to the local UDP pointer relay port when active

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use socket2::SockRef;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::tls::{server_name, TrustStore};
use crate::identity::Identity;

const MAX_CHUNK: usize = 32 * 1024;
const OUTER_SNDBUF: usize = 256 * 1024;

pub fn tune_outer_socket(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    let sock = SockRef::from(stream);
    let _ = sock.set_send_buffer_size(OUTER_SNDBUF);
}

pub fn tune_inner_socket(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
}

/// Forward bytes bidirectionally with <= 32 KB buffer and immediate teardown on close.
pub async fn pump_duplex<A, B>(a: A, b: B) -> Result<()>
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    B: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut ar, mut aw) = tokio::io::split(a);
    let (mut br, mut bw) = tokio::io::split(b);

    let a_to_b = async move {
        let mut buf = vec![0u8; MAX_CHUNK];
        loop {
            let n = ar.read(&mut buf).await?;
            if n == 0 {
                let _ = bw.shutdown().await;
                return Ok::<(), std::io::Error>(());
            }
            bw.write_all(&buf[..n]).await?;
            bw.flush().await?;
        }
    };

    let b_to_a = async move {
        let mut buf = vec![0u8; MAX_CHUNK];
        loop {
            let n = br.read(&mut buf).await?;
            if n == 0 {
                let _ = aw.shutdown().await;
                return Ok::<(), std::io::Error>(());
            }
            aw.write_all(&buf[..n]).await?;
            aw.flush().await?;
        }
    };

    tokio::select! {
        r = a_to_b => { r?; }
        r = b_to_a => { r?; }
    }
    Ok(())
}

/// Start a local loopback listener that dials `remote_tls_addr` with mutual TLS 1.3
/// whenever the upstream sender connects locally. Returns the local `127.0.0.1:<port>` address.
pub async fn spawn_sender_proxy(
    identity: Arc<Identity>,
    trust: TrustStore,
    remote_tls_addr: SocketAddr,
) -> Result<SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let local_addr = listener.local_addr()?;
    let client_cfg = crate::tls::client_config(&identity, Some(trust))?;
    let connector = TlsConnector::from(client_cfg);

    tokio::spawn(async move {
        while let Ok((local_stream, _)) = listener.accept().await {
            tune_inner_socket(&local_stream);
            let conn = connector.clone();
            tokio::spawn(async move {
                let Ok(outer) = TcpStream::connect(remote_tls_addr).await else {
                    return;
                };
                tune_outer_socket(&outer);
                let Ok(tls_stream) = conn.connect(server_name(), outer).await else {
                    return;
                };
                let _ = pump_duplex(local_stream, tls_stream).await;
            });
        }
    });

    Ok(local_addr)
}

/// Start a TLS 1.3 receiver listener (e.g. port 9010) that forwards authenticated peers
/// to the local plain receiver (`127.0.0.1:9000`).
pub async fn spawn_receiver_proxy(
    bind_addr: SocketAddr,
    identity: Arc<Identity>,
    trust: TrustStore,
    local_receiver_addr: SocketAddr,
) -> Result<SocketAddr> {
    let listener = TcpListener::bind(bind_addr).await?;
    let bound = listener.local_addr()?;
    let server_cfg = crate::tls::server_config(&identity, Some(trust))?;
    let acceptor = TlsAcceptor::from(server_cfg);

    tokio::spawn(async move {
        while let Ok((outer, _)) = listener.accept().await {
            tune_outer_socket(&outer);
            let acc = acceptor.clone();
            tokio::spawn(async move {
                let Ok(tls_stream) = acc.accept(outer).await else {
                    return;
                };
                let Ok(local_stream) = TcpStream::connect(local_receiver_addr).await else {
                    return;
                };
                tune_inner_socket(&local_stream);
                let _ = pump_duplex(tls_stream, local_stream).await;
            });
        }
    });

    Ok(bound)
}
