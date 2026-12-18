//! Per-install ECDSA P-256 identity key and 20-year self-signed certificate.
//! Protected with DPAPI on Windows, mode 0600 on Linux (`03-SECURITY.md`).

use std::path::Path;

use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rcgen::{CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256};
use ring::digest;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

pub type CertPrint = [u8; 32];

#[derive(Clone)]
pub struct Identity {
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
    pub print: CertPrint,
}

impl Identity {
    pub fn generate() -> Result<Self> {
        let mut params = CertificateParams::new(vec!["extramonitor.local".to_string()])?;
        // 20-year validity
        params.not_before = rcgen::date_time_ymd(2025, 1, 1);
        params.not_after = rcgen::date_time_ymd(2046, 12, 31);
        let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
        let cert = params.self_signed(&key_pair)?;
        let cert_der = cert.der().to_vec();
        let key_der = key_pair.serialize_der();
        let print = cert_print(&cert_der);
        Ok(Self {
            cert_der,
            key_der,
            print,
        })
    }

    pub fn print_b64(&self) -> String {
        encode_print(&self.print)
    }

    pub fn rustls_cert(&self) -> CertificateDer<'static> {
        CertificateDer::from(self.cert_der.clone())
    }

    pub fn rustls_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone()))
    }

    /// Load existing identity from `dir` or generate and persist a new one.
    pub fn load_or_create(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let cert_path = dir.join("cert.der");

        #[cfg(windows)]
        let key_path = dir.join("key.dpapi");
        #[cfg(not(windows))]
        let key_path = dir.join("key.der");

        if cert_path.exists() && key_path.exists() {
            let cert_der = std::fs::read(&cert_path).context("read cert.der")?;
            let raw_key = std::fs::read(&key_path).context("read key")?;
            let key_der = unprotect_key(&raw_key)?;
            let print = cert_print(&cert_der);
            return Ok(Self {
                cert_der,
                key_der,
                print,
            });
        }

        let id = Self::generate()?;
        std::fs::write(&cert_path, &id.cert_der)?;
        let protected = protect_key(&id.key_der)?;
        std::fs::write(&key_path, &protected)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(id)
    }
}

pub fn cert_print(der: &[u8]) -> CertPrint {
    let d = digest::digest(&digest::SHA256, der);
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

pub fn encode_print(print: &CertPrint) -> String {
    URL_SAFE_NO_PAD.encode(print)
}

pub fn decode_print(s: &str) -> Result<CertPrint> {
    let bytes = URL_SAFE_NO_PAD.decode(s)?;
    if bytes.len() != 32 {
        anyhow::bail!("invalid print length: {}", bytes.len());
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

#[cfg(windows)]
fn protect_key(plain: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .context("DPAPI CryptProtectData")?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            output.pbData as *mut _,
        )));
        Ok(slice)
    }
}

#[cfg(windows)]
fn unprotect_key(blob: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: blob.len() as u32,
            pbData: blob.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .context("DPAPI CryptUnprotectData")?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            output.pbData as *mut _,
        )));
        Ok(slice)
    }
}

#[cfg(not(windows))]
fn protect_key(plain: &[u8]) -> Result<Vec<u8>> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn unprotect_key(blob: &[u8]) -> Result<Vec<u8>> {
    Ok(blob.to_vec())
}
