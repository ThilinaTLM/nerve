//! `tls/`: the CA phones installed once, and the leaf for this machine's
//! addresses. Files the old server wrote are kept.

use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;

use nerve_storage::files::{self, Durability, WriteOptions};
use rcgen::string::PrintableString;
use rcgen::{
    BasicConstraints, CertificateParams, DnType, DnValue, ExtendedKeyUsagePurpose, IsCa, Issuer,
    KeyPair, KeyUsagePurpose, PKCS_RSA_SHA256, RsaKeySize, SanType, SerialNumber,
};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use time::{Duration, OffsetDateTime};
use x509_parser::extensions::GeneralName;

use crate::access::random;

const CA_NAME: &str = "Nerve Local Development CA";
const SERVER_NAME: &str = "Nerve LAN HTTPS";
const CA_DAYS: i64 = 3650;
/// iOS refuses longer lived server certificates.
const SERVER_DAYS: i64 = 825;
const RENEW_WITHIN_DAYS: i64 = 30;

const CA_KEY: &str = "nerve-local-ca-key.pem";
const CA_CERT: &str = "nerve-local-ca.pem";
const CA_PUBLIC_KEY: &str = "nerve-local-ca-public-key.pem";
const SERVER_KEY: &str = "lan-server-key.pem";
const SERVER_CERT: &str = "lan-server-cert.pem";

#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    #[error("Cannot write the certificate: {0}")]
    Io(#[from] std::io::Error),
    #[error("Cannot make the certificate: {0}")]
    Certificate(#[from] rcgen::Error),
    #[error("Cannot use the certificate: {0}")]
    Config(String),
}

#[derive(Debug, Clone)]
pub struct Material {
    pub key_pem: String,
    pub cert_pem: String,
    pub ca_cert_pem: String,
    /// The names and addresses the leaf covers; the first one goes in URLs.
    pub hosts: Vec<String>,
}

impl Material {
    pub fn primary_host(&self) -> &str {
        self.hosts.first().map_or("localhost", String::as_str)
    }

    /// HTTP/1.1 only, as the old listener.
    pub fn server_config(&self) -> Result<Arc<rustls::ServerConfig>, TlsError> {
        let invalid = |error: &dyn std::fmt::Display| TlsError::Config(error.to_string());
        let chain = CertificateDer::pem_slice_iter(self.cert_pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| invalid(&error))?;
        let key = PrivateKeyDer::from_pem_slice(self.key_pem.as_bytes())
            .map_err(|error| invalid(&error))?;
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let mut config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| invalid(&error))?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|error| invalid(&error))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }
}

/// Trimmed, without duplicates, with this machine's own names.
pub fn normalize_hosts(hosts: &[String]) -> Vec<String> {
    let mut normalized: Vec<String> = Vec::new();
    for host in hosts.iter().map(|host| host.trim()) {
        if !host.is_empty() && !normalized.iter().any(|known| known == host) {
            normalized.push(host.to_owned());
        }
    }
    for own in ["localhost", "127.0.0.1"] {
        if !normalized.iter().any(|known| known == own) {
            normalized.push(own.to_owned());
        }
    }
    normalized
}

/// Loads what is there and makes what is missing or about to expire. Blocking:
/// generating RSA keys takes a while.
pub fn ensure(home: &Path, hosts: &[String]) -> Result<Material, TlsError> {
    let hosts = normalize_hosts(hosts);
    let directory = home.join("tls");
    files::ensure_private_dir(&directory)?;

    let (issuer, ca_cert_pem) = match load_ca(&directory) {
        Some(loaded) => loaded,
        None => create_ca(&directory)?,
    };
    let (key_pem, cert_pem) = match load_server(&directory, &hosts) {
        Some(loaded) => loaded,
        None => create_server(&issuer, &hosts)?,
    };
    write(&directory.join(SERVER_KEY), &key_pem, 0o600)?;
    write(&directory.join(SERVER_CERT), &cert_pem, 0o644)?;
    write(&directory.join(CA_CERT), &ca_cert_pem, 0o644)?;
    Ok(Material {
        key_pem,
        cert_pem,
        ca_cert_pem,
        hosts,
    })
}

fn write(path: &Path, text: &str, mode: u32) -> Result<(), TlsError> {
    let options = WriteOptions {
        mode: Some(mode),
        durability: Durability::File,
    };
    files::atomic_write_blocking(path, text.as_bytes(), options, Some(0o700))?;
    files::set_mode(path, mode)?;
    Ok(())
}

/// What `use` reads from a certificate that does not expire soon.
fn read_current<T>(
    pem: &str,
    use_: impl FnOnce(&x509_parser::certificate::X509Certificate<'_>) -> Option<T>,
) -> Option<T> {
    let (_, block) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).ok()?;
    let certificate = block.parse_x509().ok()?;
    let renew = OffsetDateTime::now_utc() + Duration::days(RENEW_WITHIN_DAYS);
    if certificate.validity().not_after.timestamp() < renew.unix_timestamp() {
        return None;
    }
    use_(&certificate)
}

fn load_ca(directory: &Path) -> Option<(Issuer<'static, KeyPair>, String)> {
    let key = std::fs::read_to_string(directory.join(CA_KEY)).ok()?;
    let cert = std::fs::read_to_string(directory.join(CA_CERT)).ok()?;
    read_current(&cert, |_| Some(()))?;
    let issuer = Issuer::from_ca_cert_pem(&cert, KeyPair::from_pem(&key).ok()?).ok()?;
    Some((issuer, cert))
}

fn load_server(directory: &Path, hosts: &[String]) -> Option<(String, String)> {
    let key = std::fs::read_to_string(directory.join(SERVER_KEY)).ok()?;
    let cert = std::fs::read_to_string(directory.join(SERVER_CERT)).ok()?;
    let names = read_current(&cert, |certificate| {
        let names = certificate.subject_alternative_name().ok()??;
        let mut present: Vec<String> = names
            .value
            .general_names
            .iter()
            .filter_map(|name| match name {
                GeneralName::DNSName(name) => Some((*name).to_owned()),
                GeneralName::IPAddress(bytes) => {
                    Some(Ipv4Addr::from(<[u8; 4]>::try_from(*bytes).ok()?).to_string())
                }
                _ => None,
            })
            .collect();
        present.sort();
        present.dedup();
        Some(present)
    })?;
    let mut wanted = hosts.to_vec();
    wanted.sort();
    (names == wanted).then_some((key, cert))
}

fn params(name: &str, days: i64) -> Result<CertificateParams, TlsError> {
    let mut params = CertificateParams::default();
    let name = PrintableString::try_from(name)?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, DnValue::PrintableString(name));
    let now = OffsetDateTime::now_utc();
    // A day back, for clocks that disagree.
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(days);
    let mut serial = random::bytes::<16>().map_err(|error| TlsError::Config(error.to_string()))?;
    serial[0] &= 0x7f;
    params.serial_number = Some(SerialNumber::from_slice(&serial));
    Ok(params)
}

fn new_key() -> Result<KeyPair, TlsError> {
    Ok(KeyPair::generate_rsa_for(
        &PKCS_RSA_SHA256,
        RsaKeySize::_2048,
    )?)
}

fn create_ca(directory: &Path) -> Result<(Issuer<'static, KeyPair>, String), TlsError> {
    let key = new_key()?;
    let mut params = params(CA_NAME, CA_DAYS)?;
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let cert = params.self_signed(&key)?.pem();
    write(&directory.join(CA_KEY), &key.serialize_pem(), 0o600)?;
    write(&directory.join(CA_PUBLIC_KEY), &key.public_key_pem(), 0o644)?;
    write(&directory.join(CA_CERT), &cert, 0o644)?;
    Ok((Issuer::new(params, key), cert))
}

fn create_server(
    issuer: &Issuer<'_, KeyPair>,
    hosts: &[String],
) -> Result<(String, String), TlsError> {
    let key = new_key()?;
    let mut params = params(SERVER_NAME, SERVER_DAYS)?;
    params.is_ca = IsCa::ExplicitNoCa;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    // Only IPv4 becomes an address entry, as before: an IPv6 literal is a name.
    params.subject_alt_names = hosts
        .iter()
        .map(|host| match host.parse::<Ipv4Addr>() {
            Ok(address) => Ok(SanType::IpAddress(address.into())),
            Err(_) => host.as_str().try_into().map(SanType::DnsName),
        })
        .collect::<Result<_, rcgen::Error>>()?;
    let cert = params.signed_by(&key, issuer)?.pem();
    Ok((key.serialize_pem(), cert))
}

#[cfg(test)]
#[path = "tests/lan.rs"]
mod tests;
