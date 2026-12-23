use tauri::{AppHandle, Manager, State};

use crate::message::{Message, Result};
use crate::models::{Account, Settings, Theme};
use crate::state::AppState;

#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<()> {
    apply_window_theme(&app, settings.theme);
    state.update(|data| {
        data.settings = settings;
        Ok(())
    })
}

/// Colors the title bar to match the interface.
pub fn apply_window_theme(app: &AppHandle, theme: Theme) {
    let theme = match theme {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_theme(theme);
    }
}

#[tauri::command]
pub fn set_token(state: State<'_, AppState>, token: String) -> Result<()> {
    let token = token.trim();
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Message::new("error.invalidToken"));
    }
    state.set_token(Some(token.to_owned()))
}

#[tauri::command]
pub fn clear_token(state: State<'_, AppState>) -> Result<()> {
    state.set_token(None)
}

/// The accounts the saved token can reach. Also serves as the connection test.
#[tauri::command]
pub async fn list_accounts(state: State<'_, AppState>) -> Result<Vec<Account>> {
    state.cloudflare()?.accounts().await
}
