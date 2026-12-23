use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::message::{Message, Result};
use crate::models::{Access, HttpResult, PublishEvent, Site};
use crate::services::cloudflare::Cloudflare;
use crate::services::publish::{Environment, Publisher};
use crate::services::runner::{self, RunOptions, RunResult};
use crate::services::tools;
use crate::state::AppState;

const EVENT: &str = "publish-event";
const RETRY_DELAY: Duration = Duration::from_secs(3);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SiteEvent<'a> {
    site_id: &'a str,
    event: PublishEvent,
}

struct Desktop<'a> {
    state: &'a AppState,
    cloudflare: Option<Cloudflare>,
}

impl Environment for Desktop<'_> {
    fn has_npx(&self) -> bool {
        tools::has_npx()
    }

    async fn run(&self, command: &str, options: RunOptions, on_line: &(dyn Fn(&str) + Send + Sync)) -> RunResult {
        runner::run(command, options, on_line).await
    }

    async fn check(&self, url: &str) -> HttpResult {
        self.state.checker.check(url).await
    }

    async fn check_access(&self, account: &str, site: &Site) -> Result<Access> {
        match &self.cloudflare {
            Some(cloudflare) => cloudflare.check_publish_access(account, site).await,
            None => Ok(Access::default()),
        }
    }
}

/// Publishes a site and resolves when it ended. Progress and the result arrive as events.
#[tauri::command]
pub async fn publish_site(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    let site = state.site(&id)?;
    let guard = state.start_publish(&id).ok_or_else(|| Message::new("error.sitePublishing"))?;
    let cloudflare = state.cloudflare().ok();
    let account = match &cloudflare {
        // Without an answer wrangler can still find the account itself.
        Some(cloudflare) => state.account_id(cloudflare).await.ok(),
        None => None,
    };
    let report = Publisher {
        token: cloudflare.as_ref().map(|c| c.token().to_owned()),
        environment: Desktop { state: &state, cloudflare },
        site: &site,
        account,
        cancel: guard.cancel.clone(),
        retry_delay: RETRY_DELAY,
        emit: &|event| {
            let _ = app.emit(EVENT, SiteEvent { site_id: &id, event });
        },
    }
    .publish()
    .await;
    if report.deployed {
        state.update_site(&id, |site| site.last_publish_at = Some(Utc::now()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_publish(state: State<'_, AppState>, id: String) {
    state.cancel_publish(&id);
}
