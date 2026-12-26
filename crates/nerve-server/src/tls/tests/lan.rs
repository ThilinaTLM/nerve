use x509_parser::extensions::ParsedExtension;

use super::*;

const CA: &str = include_str!("fixtures/nerve-local-ca.pem");
const CA_PRIVATE: &str = include_str!("fixtures/nerve-local-ca-key.pem");

fn home_with_reference_ca() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let tls = home.path().join("tls");
    std::fs::create_dir(&tls).unwrap();
    std::fs::write(tls.join(CA_CERT), CA).unwrap();
    std::fs::write(tls.join(CA_KEY), CA_PRIVATE).unwrap();
    home
}

/// A TLS handshake that trusts only `ca`, as a phone with it installed does.
async fn trusted(material: &Material, ca: &str, name: &'static str) -> std::io::Result<()> {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(ca.as_bytes()).unwrap())
        .unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let client = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let (near, far) = tokio::io::duplex(16 * 1024);
    let acceptor = tokio_rustls::TlsAcceptor::from(material.server_config().unwrap());
    let server = tokio::spawn(async move { acceptor.accept(far).await.map(drop) });
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client));
    // Kept open: the server still writes after the client is done.
    let _client = connector.connect(name.try_into().unwrap(), near).await?;
    server.await.unwrap()
}

#[tokio::test]
async fn a_reference_ca_is_kept_and_signs_a_leaf_that_chains_to_it() {
    let home = home_with_reference_ca();
    let material = ensure(home.path(), &["192.168.1.20".into()]).unwrap();
    assert_eq!(material.ca_cert_pem, CA);
    let tls = home.path().join("tls");
    assert_eq!(
        std::fs::read_to_string(tls.join(CA_KEY)).unwrap(),
        CA_PRIVATE
    );
    assert_eq!(material.hosts, ["192.168.1.20", "localhost", "127.0.0.1"]);
    trusted(&material, CA, "192.168.1.20").await.unwrap();
    trusted(&material, CA, "localhost").await.unwrap();

    // Byte for byte: iOS and webpki do not normalize names or key ids.
    let (_, ca) = x509_parser::pem::parse_x509_pem(CA.as_bytes()).unwrap();
    let ca = ca.parse_x509().unwrap();
    let (_, leaf) = x509_parser::pem::parse_x509_pem(material.cert_pem.as_bytes()).unwrap();
    let leaf = leaf.parse_x509().unwrap();
    assert_eq!(leaf.issuer().as_raw(), ca.subject().as_raw());
    let key_id = |cert: &x509_parser::certificate::X509Certificate<'_>| {
        cert.iter_extensions()
            .find_map(|extension| match extension.parsed_extension() {
                ParsedExtension::SubjectKeyIdentifier(id) => Some(id.0.to_vec()),
                ParsedExtension::AuthorityKeyIdentifier(id) => {
                    id.key_identifier.as_ref().map(|id| id.0.to_vec())
                }
                _ => None,
            })
    };
    assert_eq!(key_id(&leaf), key_id(&ca));

    // Kept while it covers the same hosts, reissued when they change.
    let again = ensure(home.path(), &["192.168.1.20".into()]).unwrap();
    assert_eq!(again.cert_pem, material.cert_pem);
    let moved = ensure(home.path(), &["10.0.0.5".into()]).unwrap();
    assert_ne!(moved.cert_pem, material.cert_pem);
}

#[tokio::test]
async fn a_fresh_home_gets_a_ca_it_can_load_again() {
    let home = tempfile::tempdir().unwrap();
    let first = ensure(home.path(), &[]).unwrap();
    trusted(&first, &first.ca_cert_pem, "localhost")
        .await
        .unwrap();
    let second = ensure(home.path(), &["nerve.local".into()]).unwrap();
    assert_eq!(second.ca_cert_pem, first.ca_cert_pem);
    trusted(&second, &first.ca_cert_pem, "nerve.local")
        .await
        .unwrap();
}
