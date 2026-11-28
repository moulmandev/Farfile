//! The HTTPS client of the S3 store and of ntfy.

use std::sync::Arc;
use std::time::Duration;

/// An agent using the app's TLS provider: rustls cannot pick one itself
/// when the build holds two, and phones and the desktop use different ones.
/// HTTP errors come back as answers, for the callers to read.
pub fn agent(provider: Arc<rustls::crypto::CryptoProvider>, user_agent: &str) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(user_agent)
        .build()
        .into()
}

/// What failed, in a few words for the user.
pub fn describe(error: &ureq::Error) -> String {
    match error {
        ureq::Error::HostNotFound => "server not found".to_owned(),
        ureq::Error::ConnectionFailed => "no connection".to_owned(),
        ureq::Error::Timeout(_) => "the connection timed out".to_owned(),
        other => other.to_string(),
    }
}
