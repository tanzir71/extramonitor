//! Startup 10-frame encoder verification probe with driver-version caching (`04-ENGINE.md`).
//!
//! "Believe only a test. At first start encode 10 real pictures and decode the sizes back.
//!  Store which encoder worked, with the driver version, and test again when that changes.
//!  If none works, use x264 and raise `encoder-slow`."

use std::path::PathBuf;
use std::time::Instant;

use opendisplay_proto::video::{NalType, nal_units};
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use super::{Backend, Encoder, EncoderSettings};
use crate::backend::PixelFormat;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProbeCache {
    driver_version: String,
    backend: String,
    hardware: bool,
}

fn cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("extramonitor").join("encoder-probe.json")
}

/// Fingerprint the installed graphics driver version (kernel + Mesa/NVIDIA versions) so
/// driver upgrades automatically invalidate the probe cache.
pub fn current_driver_signature() -> String {
    let mut parts = Vec::new();
    if let Ok(rel) = std::fs::read_to_string("/proc/sys/kernel/osrelease") {
        parts.push(format!("kernel={}", rel.trim()));
    }
    if let Ok(nv) = std::fs::read_to_string("/proc/driver/nvidia/version") {
        if let Some(first) = nv.lines().next() {
            parts.push(format!("nvidia={}", first.trim()));
        }
    }
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("card") && !n.contains('-') {
                if let Ok(v) = std::fs::read_to_string(e.path().join("device/vendor")) {
                    parts.push(format!("{n}={}", v.trim()));
                }
            }
        }
    }
    if parts.is_empty() {
        "unknown".into()
    } else {
        parts.join(";")
    }
}

/// Encode 10 real 640×360 test pictures through `backend` and verify Annex-B NALUs + IDR SPS/PPS.
pub fn test_encode_10_frames(backend: Backend) -> bool {
    let w = 640u32;
    let h = 360u32;
    let settings = EncoderSettings {
        backend,
        bitrate_bps: 4_000_000,
        max_fps: 60.0,
        threads: 2,
    };
    let Ok(mut enc) = Encoder::new(w, h, settings) else {
        return false;
    };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let mut total_units = 0usize;
    let mut saw_idr_with_sps = false;

    for i in 0..10u8 {
        // Fill a simple moving gradient so each frame is real non-trivial pixels
        for (px_idx, chunk) in bgra.chunks_exact_mut(4).enumerate() {
            let v = ((px_idx as u32 + (i as u32) * 17) & 0xff) as u8;
            chunk[0] = v;
            chunk[1] = v.wrapping_add(40);
            chunk[2] = v.wrapping_add(90);
            chunk[3] = 255;
        }
        let Ok(units) = enc.encode_raw(&bgra, w * 4, PixelFormat::Xrgb8888, i == 0, Instant::now()) else {
            return false;
        };
        for u in units {
            if u.unit.annexb.is_empty() {
                return false;
            }
            if u.unit.is_idr {
                let has_sps = nal_units(&u.unit.annexb)
                    .any(|n| matches!(NalType::of(n), Some(NalType::Sps)));
                let has_pps = nal_units(&u.unit.annexb)
                    .any(|n| matches!(NalType::of(n), Some(NalType::Pps)));
                if has_sps && has_pps {
                    saw_idr_with_sps = true;
                }
            }
            total_units += 1;
        }
    }
    saw_idr_with_sps && total_units >= 8
}

/// Return the best verified encoder backend (using cache when driver version matches),
/// plus `true` if a hardware encoder passed the 10-frame test.
pub fn probe_and_cache() -> (Backend, bool) {
    let sig = current_driver_signature();
    let path = cache_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(cached) = serde_json::from_str::<ProbeCache>(&raw) {
            if cached.driver_version == sig {
                if let Some(b) = parse_backend(&cached.backend) {
                    debug!("encoder probe cache hit: {:?} (hardware={})", b, cached.hardware);
                    return (b, cached.hardware);
                }
            }
        }
    }

    let hw_order = [Backend::Vaapi, Backend::Nvenc, Backend::V4l2m2m];
    let mut chosen = (Backend::X264, false);
    for b in hw_order {
        if test_encode_10_frames(b) {
            info!("10-frame probe passed for hardware encoder {:?}", b);
            chosen = (b, true);
            break;
        }
    }
    if !chosen.1 && !test_encode_10_frames(Backend::X264) {
        chosen = (Backend::Openh264, false);
    }

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let rec = ProbeCache {
        driver_version: sig,
        backend: backend_name(chosen.0).into(),
        hardware: chosen.1,
    };
    if let Ok(json) = serde_json::to_string_pretty(&rec) {
        let _ = std::fs::write(&path, json);
    }
    chosen
}

fn backend_name(b: Backend) -> &'static str {
    match b {
        Backend::Vaapi => "vaapi",
        Backend::Nvenc => "nvenc",
        Backend::V4l2m2m => "v4l2m2m",
        Backend::X264 => "x264",
        Backend::Openh264 => "openh264",
        Backend::Auto => "auto",
    }
}

fn parse_backend(s: &str) -> Option<Backend> {
    match s {
        "vaapi" => Some(Backend::Vaapi),
        "nvenc" => Some(Backend::Nvenc),
        "v4l2m2m" => Some(Backend::V4l2m2m),
        "x264" => Some(Backend::X264),
        "openh264" => Some(Backend::Openh264),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_encodes_10_real_frames_with_valid_annex_b() {
        // Software x264 or openh264 must always pass the 10-frame test in CI/container
        assert!(
            test_encode_10_frames(Backend::X264) || test_encode_10_frames(Backend::Openh264),
            "at least one software H.264 backend must pass the 10-frame Annex-B probe"
        );
    }
}
