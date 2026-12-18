//! ChaCha20-Poly1305 sealed UDP pointer relay (`03-SECURITY.md`).
//! Nonce = 4 zero bytes + 8-byte big-endian counter; counter sent in clear in front.

use anyhow::{Result, bail};
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};

pub struct PointerSealer {
    key: LessSafeKey,
    counter: u64,
}

impl PointerSealer {
    pub fn new(raw_key: &[u8; 32]) -> Result<Self> {
        let ub = UnboundKey::new(&CHACHA20_POLY1305, raw_key)
            .map_err(|_| anyhow::anyhow!("bad pointer key"))?;
        Ok(Self {
            key: LessSafeKey::new(ub),
            counter: 0,
        })
    }

    /// Seal `plaintext` into `[8-byte BE counter][ciphertext + 16-byte tag]`.
    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        self.counter = self.counter.checked_add(1).ok_or_else(|| anyhow::anyhow!("counter wrap"))?;
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..12].copy_from_slice(&self.counter.to_be_bytes());
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut buf = plaintext.to_vec();
        self.key
            .seal_in_place_append_tag(nonce, Aad::empty(), &mut buf)
            .map_err(|_| anyhow::anyhow!("seal failed"))?;
        let mut packet = Vec::with_capacity(8 + buf.len());
        packet.extend_from_slice(&self.counter.to_be_bytes());
        packet.extend_from_slice(&buf);
        Ok(packet)
    }
}

pub struct PointerOpener {
    key: LessSafeKey,
    highest: u64,
}

impl PointerOpener {
    pub fn new(raw_key: &[u8; 32]) -> Result<Self> {
        let ub = UnboundKey::new(&CHACHA20_POLY1305, raw_key)
            .map_err(|_| anyhow::anyhow!("bad pointer key"))?;
        Ok(Self {
            key: LessSafeKey::new(ub),
            highest: 0,
        })
    }

    /// Open a sealed datagram, dropping any tampered or out-of-order/replay packet (`counter <= highest`).
    pub fn open(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        if packet.len() < 8 + 16 {
            bail!("pointer datagram too short");
        }
        let counter = u64::from_be_bytes(packet[0..8].try_into().unwrap());
        if counter <= self.highest {
            bail!("stale or replayed pointer datagram");
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..12].copy_from_slice(&packet[0..8]);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut buf = packet[8..].to_vec();
        let plain = self
            .key
            .open_in_place(nonce, Aad::empty(), &mut buf)
            .map_err(|_| anyhow::anyhow!("pointer authentication failed"))?;
        let len = plain.len();
        buf.truncate(len);
        self.highest = counter;
        Ok(buf)
    }
}
