// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! TLS: the certificate a client compares or trusts, and what happens without it.

use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error, NamedGroup,
    RootCertStore, SignatureScheme, StreamOwned,
};
use sha2::{Digest, Sha256};

use crate::net;
use crate::socket::{answer, dial, upgrade};

type Encrypted = StreamOwned<ClientConnection, TcpStream>;

fn store(file: &Path) -> Arc<RootCertStore> {
    let mut store = RootCertStore::empty();
    store
        .add(CertificateDer::from_pem_file(file).expect("certificate"))
        .expect("root");
    Arc::new(store)
}

/// Compares the certificate's SHA-256, as `docs/api.md` tells clients to; signatures are checked as usual.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    usual: Arc<WebPkiServerVerifier>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let seen: String = Sha256::digest(certificate.as_ref())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if seen == self.fingerprint {
            return Ok(ServerCertVerified::assertion());
        }
        Err(Error::InvalidCertificate(CertificateError::UnknownIssuer))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.usual
            .verify_tls12_signature(message, certificate, signed)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.usual
            .verify_tls13_signature(message, certificate, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.usual.supported_verify_schemes()
    }
}

fn verifier(file: &Path) -> Arc<WebPkiServerVerifier> {
    WebPkiServerVerifier::builder_with_provider(store(file), Arc::new(default_provider()))
        .build()
        .expect("verifier")
}

fn encrypted(
    address: std::net::SocketAddr,
    name: &'static str,
    verifier: Arc<dyn ServerCertVerifier>,
) -> Encrypted {
    let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .expect("TLS 1.3")
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let name = ServerName::try_from(name).expect("name");
    let connection = ClientConnection::new(Arc::new(config), name).expect("client");
    StreamOwned::new(connection, dial(address))
}

#[test]
fn a_client_compares_or_trusts_the_certificate() {
    let net = net("tls", r#""tls":true"#);
    assert!(net.state.tls);
    let token = net.token("laptop");
    let bearer = [("authorization", format!("Bearer {token}"))];
    let file = net.state.certificate_file.clone().expect("own certificate");
    let file = Path::new(&file);

    let pinned = |fingerprint: String| {
        Arc::new(Pinned {
            fingerprint,
            usual: verifier(file),
        })
    };
    let fingerprint = net.state.certificate_sha256.clone().expect("fingerprint");
    let stream = encrypted(net.address, "whatever.example", pinned(fingerprint));
    let mut far = upgrade(stream, net.address, &bearer).unwrap();
    far.hello("far/1.0");
    assert!(far.call("devices.list", None).is_ok());
    let group = far.socket.get_ref().conn.negotiated_key_exchange_group();
    assert_eq!(
        group.map(|group| group.name()),
        Some(NamedGroup::X25519MLKEM768),
        "recorded traffic, the token in it included, stays closed to later quantum computers"
    );

    // By the file and the name in it, as a client library does without code of its own.
    let stream = encrypted(net.address, "luzarix-emulator", verifier(file));
    let mut far = upgrade(stream, net.address, &bearer).unwrap();
    far.hello("far/1.0");

    // Not the one the client knows: it goes before the token leaves it.
    let stream = encrypted(net.address, "whatever.example", pinned("0".repeat(64)));
    assert!(upgrade(stream, net.address, &bearer).is_err());
    let stream = encrypted(net.address, "other.example", verifier(file));
    assert!(upgrade(stream, net.address, &bearer).is_err());
}

#[test]
fn plain_text_gets_no_answer_on_a_tls_port() {
    let net = net("plain", r#""tls":true"#);
    let token = net.token("laptop");
    let request = format!(
        "GET /lea/1 HTTP/1.1\r\n{}Host: 127.0.0.1\r\nAuthorization: Bearer {token}\r\n\r\n",
        crate::socket::UPGRADE
    );
    let text = answer(net.address, request.as_bytes());
    assert!(!text.contains("HTTP"), "{text:?}");
}
