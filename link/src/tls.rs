//! Mutual TLS 1.3 configuration with custom certificate print verifiers (`03-SECURITY.md`).
//! Verifies the TLS 1.3 handshake signature AND exact SHA-256 certificate print.
//! No resumption, no 0-RTT, no hostname/date checks.

use std::collections::HashSet;
use std::sync::{Arc, RwLock};

use anyhow::Result;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, Error,
    ServerConfig, SignatureScheme,
};

use crate::identity::{CertPrint, Identity, cert_print};

#[derive(Debug, Clone, Default)]
pub struct TrustStore {
    allowed: Arc<RwLock<HashSet<CertPrint>>>,
}

impl TrustStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allow(&self, print: CertPrint) {
        self.allowed.write().unwrap().insert(print);
    }

    pub fn remove(&self, print: &CertPrint) {
        self.allowed.write().unwrap().remove(print);
    }

    pub fn contains(&self, print: &CertPrint) -> bool {
        self.allowed.read().unwrap().contains(print)
    }
}

fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Server-side verifier: checks client cert print against `TrustStore` (or records it during pairing).
#[derive(Debug)]
struct PrintClientVerifier {
    provider: Arc<CryptoProvider>,
    store: Option<TrustStore>,
}

impl ClientCertVerifier for PrintClientVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> std::result::Result<ClientCertVerified, Error> {
        let print = cert_print(end_entity.as_ref());
        if let Some(store) = &self.store {
            if !store.contains(&print) {
                return Err(Error::InvalidCertificate(CertificateError::UnknownIssuer));
            }
        }
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, Error> {
        Err(Error::InvalidCertificate(CertificateError::BadSignature))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Client-side verifier: checks server cert print against `TrustStore` (or records it during pairing).
#[derive(Debug)]
struct PrintServerVerifier {
    provider: Arc<CryptoProvider>,
    store: Option<TrustStore>,
}

impl ServerCertVerifier for PrintServerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, Error> {
        let print = cert_print(end_entity.as_ref());
        if let Some(store) = &self.store {
            if !store.contains(&print) {
                return Err(Error::InvalidCertificate(CertificateError::UnknownIssuer));
            }
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, Error> {
        Err(Error::InvalidCertificate(CertificateError::BadSignature))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Build TLS 1.3 mutual-auth `ServerConfig`. `store = None` is ONLY for pairing (TCP 9012).
pub fn server_config(identity: &Identity, store: Option<TrustStore>) -> Result<Arc<ServerConfig>> {
    let provider = ring_provider();
    let verifier = Arc::new(PrintClientVerifier {
        provider: provider.clone(),
        store,
    });
    let mut cfg = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![identity.rustls_cert()], identity.rustls_key())?;
    cfg.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
    cfg.max_early_data_size = 0;
    Ok(Arc::new(cfg))
}

/// Build TLS 1.3 mutual-auth `ClientConfig`. `store = None` is ONLY for pairing (TCP 9012).
pub fn client_config(identity: &Identity, store: Option<TrustStore>) -> Result<Arc<ClientConfig>> {
    let provider = ring_provider();
    let verifier = Arc::new(PrintServerVerifier {
        provider: provider.clone(),
        store,
    });
    let mut cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(vec![identity.rustls_cert()], identity.rustls_key())?;
    cfg.resumption = rustls::client::Resumption::disabled();
    cfg.enable_early_data = false;
    Ok(Arc::new(cfg))
}

pub fn server_name() -> ServerName<'static> {
    ServerName::try_from("extramonitor.local").unwrap()
}

/// Extract the verified peer certificate print from an active TLS connection.
pub fn peer_print(certs: Option<&[CertificateDer<'_>]>) -> Option<CertPrint> {
    certs.and_then(|c| c.first()).map(|c| cert_print(c.as_ref()))
}
