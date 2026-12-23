use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::process::Command;

use crate::message::{Message, Result};
use crate::models::{FolderInfo, Site};
use crate::services::{folder, tools};
use crate::state::AppState;

const TOKEN_PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens";

#[derive(Serialize)]
pub struct PickedFolder {
    folder: String,
    info: FolderInfo,
}

fn existing_folder(site: &Site) -> Result<PathBuf> {
    let folder = site.folder.as_deref().ok_or_else(|| Message::new("publish.noFolder"))?;
    if !Path::new(folder).is_dir() {
        return Err(Message::new("publish.folderMissing").with("folder", folder));
    }
    Ok(folder.into())
}

/// Closes the app even while publishing; the running commands end with it.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

fn open_failed(detail: impl ToString) -> Message {
    Message::new("error.openFailed").with("detail", detail)
}

#[tauri::command]
pub fn open_site(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    let url = format!("https://{}/", state.site(&id)?.host());
    app.opener().open_url(url, None::<&str>).map_err(open_failed)
}

#[tauri::command]
pub fn open_token_page(app: AppHandle) -> Result<()> {
    app.opener().open_url(TOKEN_PAGE, None::<&str>).map_err(open_failed)
}

#[tauri::command]
pub fn open_site_folder(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    let folder = existing_folder(&state.site(&id)?)?;
    app.opener().open_path(folder.to_string_lossy(), None::<&str>).map_err(open_failed)
}

#[tauri::command]
pub async fn open_in_code(state: State<'_, AppState>, id: String) -> Result<()> {
    let folder = existing_folder(&state.site(&id)?)?;
    let code = tools::vs_code().ok_or_else(|| Message::new("error.noVsCode"))?;
    Command::new(code)
        .arg(folder)
        .creation_flags(tools::CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(open_failed)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: String, current: Option<String>) -> Option<PickedFolder> {
    let mut dialog = app.dialog().file().set_title(title);
    if let Some(current) = current.filter(|folder| Path::new(folder).is_dir()) {
        dialog = dialog.set_directory(current);
    }
    let folder = dialog.blocking_pick_folder()?.into_path().ok()?;
    let info = folder::inspect(&folder);
    Some(PickedFolder { folder: folder.to_string_lossy().into_owned(), info })
}

/// Saves the site's new folder and returns things worth checking about it.
#[tauri::command]
pub fn change_site_folder(state: State<'_, AppState>, id: String, folder: String) -> Result<Vec<Message>> {
    let info = folder::inspect(Path::new(&folder));
    state.update_site(&id, |site| {
        site.folder = Some(folder);
        site.build_command = site.build_command.take().or(info.build_command.clone());
        site.output_dir = info.output_dir.clone().or(site.output_dir.take());
    })?;
    Ok(folder::warnings(&info, &state.site(&id)?))
}
