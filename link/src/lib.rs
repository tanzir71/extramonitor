//! `extramonitor-link`: mutual TLS 1.3 transport, identity keys, QR/number pairing,
//! non-buffering TCP proxy bridge, and ChaCha20-Poly1305 UDP pointer relay.

pub mod bridge;
pub mod identity;
pub mod pairing;
pub mod pointer;
pub mod tls;
pub mod usb_aoa;
