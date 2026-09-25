use rustls::{ClientConfig, RootCertStore};

/// Creates an HTTP client builder that uses the bundled Mozilla root set.
///
/// Reqwest's platform verifier dynamically links Android system ICU APIs that
/// are unavailable on some supported API levels. A preconfigured rustls client
/// keeps certificate and hostname verification enabled without that private
/// platform dependency.
pub fn webpki_client_builder() -> reqwest::ClientBuilder {
    let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    reqwest::Client::builder().tls_backend_preconfigured(tls)
}
