//! `extramonitor-web`: browser screen HTTP server (port 9013) + `str0m` WebRTC bridge (UDP 9014).

pub mod bridge;
pub mod http;

pub use bridge::{estimate_mm, extract_annex_b, NegotiatedProfile};
pub use http::{WebConfig, WebEvent, WebServer};
