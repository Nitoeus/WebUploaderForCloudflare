use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use reqwest::header::CACHE_CONTROL;
use reqwest::redirect::Policy;
use reqwest::tls::TlsInfo;
use reqwest::Client;

use crate::message::Message;
use crate::models::HttpResult;

const TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT: &str = concat!("Web-Uploader-for-Cloudflare/", env!("CARGO_PKG_VERSION"));

/// Checks whether addresses open and how long their certificate is valid.
pub struct Checker {
    http: Client,
    /// Only reads the certificate. It accepts invalid ones, since an expired date is worth showing.
    certificate: Client,
}

impl Checker {
    pub fn new() -> reqwest::Result<Self> {
        let builder = || Client::builder().user_agent(USER_AGENT).timeout(TIMEOUT);
        Ok(Self {
            http: builder().build()?,
            certificate: builder()
                .redirect(Policy::none())
                .danger_accept_invalid_certs(true)
                .pool_max_idle_per_host(0)
                .tls_info(true)
                .build()?,
        })
    }

    /// Opens the address once. ok = status 200-399.
    pub async fn check(&self, url: &str) -> HttpResult {
        let start = Instant::now();
        let response = self.http.get(url).header(CACHE_CONTROL, "no-cache").send().await;
        let ms = start.elapsed().as_millis() as u64;
        match response {
            Ok(response) => {
                let status = response.status();
                let ok = status.is_success() || status.is_redirection();
                HttpResult { ok, status: Some(status.as_u16()), ms, error: None }
            }
            Err(e) => HttpResult { ok: false, status: None, ms, error: Some(describe(&e)) },
        }
    }

    pub async fn certificate_expiry(&self, host: &str) -> Option<DateTime<Utc>> {
        let response = self.certificate.head(format!("https://{host}/")).send().await.ok()?;
        let der = response.extensions().get::<TlsInfo>()?.peer_certificate()?;
        let (_, certificate) = x509_parser::parse_x509_certificate(der).ok()?;
        DateTime::from_timestamp(certificate.validity().not_after.timestamp(), 0)
    }
}

fn describe(error: &reqwest::Error) -> Message {
    Message::new(if error.is_timeout() {
        "http.timeout"
    } else if error.is_connect() {
        "http.noConnection"
    } else {
        "http.failed"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_server::serve;

    #[tokio::test]
    async fn reports_status_codes() {
        let base = serve(vec![("/ok", 200, "ok".into())]).await;
        let checker = Checker::new().unwrap();
        let ok = checker.check(&format!("{base}/ok")).await;
        assert!(ok.ok && ok.status == Some(200));
        let missing = checker.check(&format!("{base}/missing")).await;
        assert!(!missing.ok && missing.status == Some(404));
    }

    #[tokio::test]
    async fn reports_a_closed_port() {
        let result = Checker::new().unwrap().check("http://127.0.0.1:1/").await;
        assert!(!result.ok && result.error.is_some());
    }

    /// Needs the internet: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn reads_a_real_certificate() {
        let expiry = Checker::new().unwrap().certificate_expiry("example.com").await;
        assert!(expiry.unwrap() > Utc::now());
    }
}
