use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::message::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeployKind {
    Worker,
    Pages,
    Monitor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub id: String,
    pub name: String,
    pub domains: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    pub deploy_kind: DeployKind,
    /// Worker script name or Pages project name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cf_name: Option<String>,
    /// Paths checked after publishing, e.g. `/` and `/about`.
    #[serde(default)]
    pub check_paths: Vec<String>,
    /// Last successful publish made from this app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_publish_at: Option<DateTime<Utc>>,
}

impl Site {
    pub fn host(&self) -> &str {
        self.domains.first().map(String::as_str).unwrap_or_default()
    }

    pub fn output_dir(&self) -> &str {
        self.output_dir.as_deref().unwrap_or("dist")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// Minutes between automatic checks; 0 turns them off.
    pub check_interval_min: u32,
    pub theme: Theme,
    /// Chosen interface language; `None` follows the system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { account_id: None, check_interval_min: 30, theme: Theme::System, language: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppData {
    pub sites: Vec<Site>,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HttpResult {
    pub ok: bool,
    pub status: Option<u16>,
    pub ms: u64,
    pub error: Option<Message>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeMethod {
    Git,
    Mtime,
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Changes {
    pub method: ChangeMethod,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Deployment {
    pub id: String,
    pub at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteStatus {
    pub http: HttpResult,
    pub cert_expiry: Option<DateTime<Utc>>,
    pub last_deploy: Option<Deployment>,
    pub last_deploy_error: Option<Message>,
    pub changes: Option<Changes>,
    /// The site has a folder set, but it is no longer on this computer.
    pub folder_missing: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub kind: DeployKind,
    pub cf_name: Option<String>,
    pub note: Message,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub has_package_json: bool,
    pub build_command: Option<String>,
    pub output_dir: Option<String>,
    pub worker_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// What Cloudflare says about a site's Worker or Pages project before a publish.
#[derive(Debug, Default)]
pub struct Access {
    /// A line for the log.
    pub note: Option<Message>,
    /// The branch a Pages project serves on its live address.
    pub production_branch: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Build,
    Deploy,
    Verify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Run,
    Ok,
    Fail,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PublishEvent {
    Step { step: Step, state: StepState },
    /// Raw command output, already masked.
    Log { line: String },
    /// A translated log line written by the app itself.
    Note { message: Message },
    Done { ok: bool, message: Message },
}
