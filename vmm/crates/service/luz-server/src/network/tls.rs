// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! TLS 1.3 of the network connections (ADR 0031): the user's certificate, or one the service makes once and keeps, which
//! clients compare by its SHA-256. The connection is worked on in memory; the sockets belong to `connection` and
//! `writer`.

use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use luz_platform::file::write_private;
use rcgen::{
    CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair, KeyUsagePurpose, SanType,
};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::NoServerSessionStorage;
use rustls::{ServerConfig, ServerConnection};
use sha2::{Digest, Sha256};

use crate::remote::hex;

/// The name in the service's own certificate, whatever the address: a client that trusts the file asks for it.
const OWN_NAME: &str = "luzarix-emulator";
const CERTIFICATE: &str = "certificate.pem";
const KEY: &str = "key.pem";

pub(super) struct Config {
    config: Arc<ServerConfig>,
    /// SHA-256 of the certificate in hex.
    pub(super) fingerprint: String,
    /// The service's own certificate.
    pub(super) own_file: Option<String>,
}

impl Config {
    /// The certificate the user `named`, else the service's own in `folder`.
    pub(super) fn load(
        named: Option<&(PathBuf, PathBuf)>,
        folder: &Path,
        listen: &SocketAddr,
        hosts: &[String],
    ) -> Result<Config, String> {
        let (certificate, key) = match named {
            Some((certificate, key)) => (certificate.clone(), key.clone()),
            None => own(folder, listen, hosts)?,
        };
        let shown = |path: &Path, why: String| format!("{}: {why}", path.display());
        let chain = CertificateDer::pem_file_iter(&certificate)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|e| shown(&certificate, e.to_string()))?;
        let first = chain
            .first()
            .ok_or_else(|| shown(&certificate, "no certificate in it".into()))?;
        let fingerprint = hex(&Sha256::digest(first.as_ref()));
        let private = PrivateKeyDer::from_pem_file(&key).map_err(|e| shown(&key, e.to_string()))?;
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .and_then(|builder| {
                builder
                    .with_no_client_auth()
                    .with_single_cert(chain, private)
            })
            .map_err(|e| shown(&certificate, e.to_string()))?;
        // Every connection makes its own handshake: nothing to resume, nothing to replay.
        config.session_storage = Arc::new(NoServerSessionStorage {});
        config.send_tls13_tickets = 0;
        config.max_early_data_size = 0;
        Ok(Config {
            config: Arc::new(config),
            fingerprint,
            own_file: named
                .is_none()
                .then(|| certificate.to_string_lossy().into_owned()),
        })
    }
}

/// The service's own certificate and key, made when neither exists. One without the other is an error: making both
/// again would leave clients that compare the first with a stranger.
fn own(folder: &Path, listen: &SocketAddr, hosts: &[String]) -> Result<(PathBuf, PathBuf), String> {
    let (certificate, key) = (folder.join(CERTIFICATE), folder.join(KEY));
    match (certificate.is_file(), key.is_file()) {
        (true, true) => {}
        (false, false) => {
            let (certificate, key) = make(listen, hosts)?;
            write_private(folder, KEY, key.as_bytes())
                .and_then(|()| write_private(folder, CERTIFICATE, certificate.as_bytes()))
                .map_err(|e| format!("the certificate cannot be kept: {e}"))?;
        }
        _ => {
            return Err(format!(
                "{CERTIFICATE} or {KEY} is missing in {}: delete the other one to have both made again, \
                 clients then need the new fingerprint",
                folder.display()
            ));
        }
    }
    Ok((certificate, key))
}

/// A certificate for this service alone, not an authority. Returns it and its key as PEM.
fn make(listen: &SocketAddr, hosts: &[String]) -> Result<(String, String), String> {
    let failed = |e: rcgen::Error| format!("the certificate cannot be made: {e}");
    let mut names = vec![OWN_NAME.to_string(), "localhost".into()];
    names.extend(hosts.iter().cloned());
    let mut params = CertificateParams::new(names).map_err(failed)?;
    if !listen.ip().is_unspecified() {
        params
            .subject_alt_names
            .push(SanType::IpAddress(listen.ip()));
    }
    params.distinguished_name.push(DnType::CommonName, OWN_NAME);
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let key = KeyPair::generate().map_err(failed)?;
    let certificate = params.self_signed(&key).map_err(failed)?;
    Ok((certificate.pem(), key.serialize_pem()))
}

/// The TLS side of one connection.
pub(super) struct Tls(ServerConnection);

impl Tls {
    pub(super) fn new(config: &Config) -> Option<Tls> {
        let mut connection = ServerConnection::new(config.config.clone()).ok()?;
        // What waits is bounded by the outbox; a limit here would cut long answers.
        connection.set_buffer_limit(None);
        Some(Tls(connection))
    }

    /// Takes what came from the socket and adds what it says to `plain`; `false`: the connection is over.
    pub(super) fn open(&mut self, mut wire: &[u8], plain: &mut Vec<u8>) -> bool {
        while !wire.is_empty() {
            if self.0.read_tls(&mut wire).is_err() {
                return false;
            }
            let Ok(state) = self.0.process_new_packets() else {
                return false;
            };
            let start = plain.len();
            plain.resize(start + state.plaintext_bytes_to_read(), 0);
            if self.0.reader().read_exact(&mut plain[start..]).is_err() {
                return false;
            }
            if state.peer_has_closed() {
                return !plain.is_empty();
            }
        }
        true
    }

    /// Seals `plain` and returns everything that has to go out, the handshake and alerts included.
    pub(super) fn seal(&mut self, plain: &[u8]) -> Vec<u8> {
        let mut wire = Vec::new();
        // Writing into memory does not fail.
        let _ = self.0.writer().write_all(plain);
        while self.0.wants_write() && self.0.write_tls(&mut wire).is_ok() {}
        wire
    }

    /// Says that nothing more comes.
    pub(super) fn close(&mut self) {
        self.0.send_close_notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_own_certificate_stays_the_same() {
        let folder = std::env::temp_dir().join(format!("luz-own-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        let listen = "192.0.2.1:7440".parse().unwrap();
        let load = || Config::load(None, &folder, &listen, &["pc.example".into()]);
        let first = load().unwrap();
        assert_eq!(first.fingerprint.len(), 64);
        assert_eq!(load().unwrap().fingerprint, first.fingerprint);

        let named = (folder.join(CERTIFICATE), folder.join(KEY));
        let by_name = Config::load(Some(&named), Path::new("nowhere"), &listen, &[]).unwrap();
        assert_eq!(by_name.fingerprint, first.fingerprint);
        assert!(by_name.own_file.is_none() && first.own_file.is_some());

        fs::remove_file(folder.join(KEY)).unwrap();
        assert!(load().is_err(), "not made again behind the clients' backs");
        fs::write(folder.join(KEY), "not a key").unwrap();
        assert!(load().is_err());
        fs::remove_dir_all(&folder).ok();
    }
}
