//! Pairing protocols (`03-SECURITY.md`):
//! - QR code pairing (`v1~<f>~<s>~9012~<a>~<n>`, single-use, 5 min expiry, constant-time compare)
//! - Matching number pairing (SHA-256 commit-reveal over `Na`, `Nt`, `Pc`, `Pt`, rate-limited)

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::digest;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;

use crate::identity::{CertPrint, decode_print, encode_print};

pub const PAIRING_TTL: Duration = Duration::from_secs(300);
pub const NUMBER_TIMEOUT: Duration = Duration::from_secs(60);
pub const FAILURE_WINDOW: Duration = Duration::from_secs(600);
pub const MAX_FAILURES: usize = 3;

#[derive(Debug, Clone)]
pub struct QrOffer {
    pub computer_print: CertPrint,
    pub secret: [u8; 16],
    pub port: u16,
    pub addresses: Vec<String>,
    pub name: String,
    pub created_at: Instant,
    pub used: bool,
}

impl QrOffer {
    pub fn generate(computer_print: CertPrint, port: u16, addresses: Vec<String>, name: String) -> Result<Self> {
        let rng = SystemRandom::new();
        let mut secret = [0u8; 16];
        rng.fill(&mut secret).map_err(|_| anyhow::anyhow!("rng failed"))?;
        Ok(Self {
            computer_print,
            secret,
            port,
            addresses: addresses.into_iter().take(3).collect(),
            name: truncate_utf8(&name, 32),
            created_at: Instant::now(),
            used: false,
        })
    }

    pub fn url(&self) -> String {
        let f = encode_print(&self.computer_print);
        let s = URL_SAFE_NO_PAD.encode(self.secret);
        let a = self.addresses.join(",");
        let n = percent_encode(&self.name);
        format!("https://tanzir71.github.io/extramonitor/join/#v1~{f}~{s}~{}~{a}~{n}", self.port)
    }

    pub fn verify_and_consume(&mut self, supplied_secret_b64: &str, now: Instant) -> Result<()> {
        if self.used {
            bail!("pairing code already used");
        }
        if now.duration_since(self.created_at) >= PAIRING_TTL {
            bail!("pairing code expired");
        }
        let supplied = URL_SAFE_NO_PAD.decode(supplied_secret_b64)?;
        if supplied.len() != 16 {
            bail!("invalid pairing secret length");
        }
        let eq: bool = self.secret.ct_eq(&supplied).into();
        if !eq {
            bail!("pairing secret mismatch");
        }
        self.used = true;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQr {
    pub computer_print: CertPrint,
    pub secret_b64: String,
    pub port: u16,
    pub addresses: Vec<String>,
    pub name: String,
}

pub fn parse_qr_url(url: &str) -> Result<ParsedQr> {
    let frag = url.split_once('#').map(|(_, f)| f).unwrap_or(url);
    let parts: Vec<&str> = frag.split('~').collect();
    if parts.len() < 6 || parts[0] != "v1" {
        bail!("invalid pairing QR format");
    }
    let computer_print = decode_print(parts[1])?;
    let secret_bytes = URL_SAFE_NO_PAD.decode(parts[2])?;
    if secret_bytes.len() != 16 {
        bail!("invalid pairing secret");
    }
    let port: u16 = parts[3].parse()?;
    let addresses: Vec<String> = parts[4]
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if addresses.is_empty() {
        bail!("no address in pairing QR");
    }
    let name = percent_decode(parts[5]);
    Ok(ParsedQr {
        computer_print,
        secret_b64: parts[2].to_string(),
        port,
        addresses,
        name,
    })
}

/// Compute `SHA256("extramonitor-commit-v1" || Na || Pc || Pt)` (`03-SECURITY.md`).
pub fn compute_commit(na: &[u8; 32], pc: &CertPrint, pt: &CertPrint) -> [u8; 32] {
    let mut ctx = digest::Context::new(&digest::SHA256);
    ctx.update(b"extramonitor-commit-v1");
    ctx.update(na);
    ctx.update(pc);
    ctx.update(pt);
    let d = ctx.finish();
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

pub fn verify_commit(commit_b64: &str, na: &[u8; 32], pc: &CertPrint, pt: &CertPrint) -> bool {
    let Ok(expected) = STANDARD.decode(commit_b64) else {
        return false;
    };
    if expected.len() != 32 {
        return false;
    }
    let actual = compute_commit(na, pc, pt);
    bool::from(actual.ct_eq(&expected))
}

/// Compute the 4-digit pairing number formatted as `"38 14"` / `"04 07"` (`03-SECURITY.md`).
pub fn compute_number(na: &[u8; 32], nt: &[u8; 32], pc: &CertPrint, pt: &CertPrint) -> String {
    let mut ctx = digest::Context::new(&digest::SHA256);
    ctx.update(b"extramonitor-number-v1");
    ctx.update(na);
    ctx.update(nt);
    ctx.update(pc);
    ctx.update(pt);
    let d = ctx.finish();
    let b = d.as_ref();
    let raw = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) % 10_000;
    format!("{:02} {:02}", raw / 100, raw % 100)
}

pub fn random_nonce() -> Result<[u8; 32]> {
    let rng = SystemRandom::new();
    let mut n = [0u8; 32];
    rng.fill(&mut n).map_err(|_| anyhow::anyhow!("rng failed"))?;
    Ok(n)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum PairingMessage {
    #[serde(rename = "pairCode")]
    PairCode { s: String, id: String, name: String, kind: String },
    #[serde(rename = "pairStart")]
    PairStart { id: String, name: String, kind: String, commit: String },
    #[serde(rename = "pairNonce")]
    PairNonce { id: String, name: String, kind: String, n: String },
    #[serde(rename = "pairReveal")]
    PairReveal { n: String },
    #[serde(rename = "pairDone")]
    PairDone {
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

/// Rate limiter: after 3 failures in 10 minutes, ignore that print and IP for 10 minutes.
#[derive(Default)]
pub struct FailureLimiter {
    by_print: HashMap<CertPrint, Vec<Instant>>,
    by_ip: HashMap<IpAddr, Vec<Instant>>,
}

impl FailureLimiter {
    pub fn is_blocked(&mut self, print: &CertPrint, ip: IpAddr, now: Instant) -> bool {
        self.prune(now);
        self.by_print.get(print).is_some_and(|v| v.len() >= MAX_FAILURES)
            || self.by_ip.get(&ip).is_some_and(|v| v.len() >= MAX_FAILURES)
    }

    pub fn record_failure(&mut self, print: CertPrint, ip: IpAddr, now: Instant) {
        self.prune(now);
        self.by_print.entry(print).or_default().push(now);
        self.by_ip.entry(ip).or_default().push(now);
    }

    fn prune(&mut self, now: Instant) {
        self.by_print.retain(|_, v| {
            v.retain(|t| now.duration_since(*t) < FAILURE_WINDOW);
            !v.is_empty()
        });
        self.by_ip.retain(|_, v| {
            v.retain(|t| now.duration_since(*t) < FAILURE_WINDOW);
            !v.is_empty()
        });
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    let mut end = 0;
    for (idx, ch) in s.char_indices() {
        if idx + ch.len_utf8() > max_bytes {
            break;
        }
        end = idx + ch.len_utf8();
    }
    s[..end].to_string()
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
