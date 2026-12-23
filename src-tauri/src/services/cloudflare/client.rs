use std::time::Duration;

use reqwest::{Client, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::message::{Message, Result};
use crate::models::Account;
use crate::services::redact::redact;

const API: &str = "https://api.cloudflare.com/client/v4";
/// Safety stop for paged lists.
const MAX_PAGES: u32 = 50;

/// A failed API call. `denied` and `not_found` let callers give a more specific explanation.
pub struct ApiError {
    pub message: Message,
    pub denied: bool,
    pub not_found: bool,
}

impl From<ApiError> for Message {
    fn from(error: ApiError) -> Self {
        error.message
    }
}

pub type ApiResult<T> = std::result::Result<T, ApiError>;

#[derive(Deserialize)]
struct Envelope<T> {
    success: bool,
    errors: Option<Vec<ErrorItem>>,
    result: Option<T>,
    result_info: Option<ResultInfo>,
}

#[derive(Deserialize)]
struct ErrorItem {
    code: i64,
    message: String,
}

#[derive(Default, Deserialize)]
struct ResultInfo {
    #[serde(default)]
    total_pages: u32,
}

/// Read access to the Cloudflare API with one token. Errors never contain the token.
pub struct Cloudflare {
    http: Client,
    base: String,
    token: String,
}

impl Cloudflare {
    pub fn new(http: Client, token: String) -> Self {
        Self { http, base: API.into(), token }
    }

    pub fn http_client() -> reqwest::Result<Client> {
        Client::builder().timeout(Duration::from_secs(15)).build()
    }

    #[cfg(test)]
    pub fn for_test(base: String) -> Self {
        Self { http: Self::http_client().unwrap(), base, token: "TOKEN123".into() }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Every account the token can reach; at least one.
    pub async fn accounts(&self) -> Result<Vec<Account>> {
        let accounts: Vec<Account> = self.list(&["accounts"], "Account Settings: Read").await?;
        if accounts.is_empty() {
            return Err(Message::new("cloudflare.noAccount"));
        }
        Ok(accounts)
    }

    /// `need` names the token permission to mention when access is denied.
    pub(super) async fn get<T: DeserializeOwned>(&self, path: &[&str], query: &[(&str, &str)], need: &str) -> ApiResult<T> {
        Ok(self.request(path, query, need).await?.0)
    }

    /// Reads every page of a list.
    pub(super) async fn list<T: DeserializeOwned>(&self, path: &[&str], need: &str) -> ApiResult<Vec<T>> {
        let (mut items, info): (Vec<T>, _) = self.request(path, &[], need).await?;
        for page in 2..=info.total_pages.min(MAX_PAGES) {
            let page = page.to_string();
            items.append(&mut self.get(path, &[("page", &page)], need).await?);
        }
        Ok(items)
    }

    async fn request<T: DeserializeOwned>(&self, path: &[&str], query: &[(&str, &str)], need: &str) -> ApiResult<(T, ResultInfo)> {
        let mut url = Url::parse(&self.base).expect("valid API address");
        url.path_segments_mut().expect("API address has a path").pop_if_empty().extend(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let offline = |_| ApiError { message: Message::new("cloudflare.offline"), denied: false, not_found: false };
        let response = self.http.get(url).bearer_auth(&self.token).send().await.map_err(offline)?;
        let status = response.status();
        let body = response.bytes().await.map_err(offline)?;
        let envelope: Option<Envelope<T>> = serde_json::from_slice(&body).ok();

        let mut errors = vec![];
        if let Some(envelope) = envelope {
            if let (true, true, Some(result)) = (status.is_success(), envelope.success, envelope.result) {
                return Ok((result, envelope.result_info.unwrap_or_default()));
            }
            errors = envelope.errors.unwrap_or_default();
        }
        Err(self.explain(status.as_u16(), errors.first(), need))
    }

    fn explain(&self, status: u16, error: Option<&ErrorItem>, need: &str) -> ApiError {
        // 6003: the token itself is malformed; 9109 and 10000: invalid or not allowed.
        let denied = matches!(status, 401 | 403) || matches!(error, Some(e) if matches!(e.code, 6003 | 9109 | 10000));
        let not_found = !denied && status == 404;
        let message = if denied {
            Message::new("cloudflare.denied").with("permission", need)
        } else if not_found {
            Message::new("cloudflare.notFound")
        } else {
            let detail = error.map(|e| format!("{} ({})", e.message, e.code)).unwrap_or_default();
            Message::new("cloudflare.failed")
                .with("status", status)
                .with("detail", redact(&detail, std::slice::from_ref(&self.token)))
        };
        ApiError { message, denied, not_found }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_server::serve;

    #[tokio::test]
    async fn never_puts_the_token_into_an_error() {
        let body = r#"{"success":false,"errors":[{"code":1,"message":"bad TOKEN123"}],"result":null}"#;
        let api = Cloudflare::for_test(serve(vec![("/accounts", 500, body.into())]).await);
        let error = api.accounts().await.unwrap_err();
        assert_eq!(error.key, "cloudflare.failed");
        assert_eq!(error.params["detail"], "bad *** (1)");
    }

    #[tokio::test]
    async fn reads_every_page() {
        let page = |id| format!(r#"{{"success":true,"result":[{{"id":"{id}","name":"n"}}],"result_info":{{"total_pages":2}}}}"#);
        let routes = vec![("/accounts?page=2", 200, page("b")), ("/accounts", 200, page("a"))];
        let accounts = Cloudflare::for_test(serve(routes).await).accounts().await.unwrap();
        assert_eq!(accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }
}
