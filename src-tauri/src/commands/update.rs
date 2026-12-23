use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::message::{Message, Result};
use crate::services::update::{self, Version};
use crate::state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    current: &'static str,
    can_install: bool,
    /// Development builds only: shows the panel in this state without a real release, for screenshots.
    preview: Option<String>,
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

fn parse(version: &str) -> Result<Version> {
    Version::parse(version).ok_or_else(|| Message::new("update.failed").with("detail", version))
}

#[tauri::command]
pub fn update_info() -> UpdateInfo {
    let preview = if cfg!(debug_assertions) { std::env::var("WEB_UPLOADER_PREVIEW").ok() } else { None };
    UpdateInfo { current: update::CURRENT, can_install: update::can_install(), preview }
}

/// The newer version, if there is one. Nothing is downloaded.
#[tauri::command]
pub async fn check_update() -> Result<Option<String>> {
    Ok(update::check().await?.map(|version| version.to_string()))
}

/// Downloads and verifies the installer, starts it and closes the program.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>, version: String) -> Result<()> {
    let version = parse(&version)?;
    let setup = update::download(version, |done, total| {
        let _ = app.emit("update-progress", Progress { done, total });
    })
    .await?;
    if state.is_any_publishing() {
        return Err(Message::new("update.publishing"));
    }
    update::install(&setup)?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn open_update_page(app: AppHandle, version: String) -> Result<()> {
    let page = update::page(parse(&version)?);
    app.opener().open_url(page, None::<&str>).map_err(|e| Message::new("error.openFailed").with("detail", e))
}
