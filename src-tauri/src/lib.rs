mod commands;
mod message;
mod models;
mod services;
mod state;

use tauri::{Emitter, Manager, WindowEvent};

use services::{store, update};
use state::AppState;

/// Overrides the data folder; used for isolated test runs.
const DATA_DIR_VAR: &str = "WEB_UPLOADER_DATA_DIR";

pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin: a second launch only focuses the open window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = match std::env::var_os(DATA_DIR_VAR) {
                Some(dir) => dir.into(),
                None => app.path().app_config_dir()?,
            };
            let legacy_dir = app.path().config_dir()?.join("SiteDeck");
            store::import_legacy(&legacy_dir, &data_dir);
            let state = AppState::new(data_dir)?;
            let theme = state.settings().unwrap_or_default().theme;
            commands::settings::apply_window_theme(app.handle(), theme);
            app.manage(state);
            update::clean_up();
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<AppState>().is_any_publishing() {
                    // The interface asks first and then calls `quit`.
                    api.prevent_close();
                    let _ = window.emit("close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::sites::get_state,
            commands::sites::save_site,
            commands::sites::remove_site,
            commands::sites::site_status,
            commands::sites::detect_hosting,
            commands::publish::publish_site,
            commands::publish::cancel_publish,
            commands::settings::save_settings,
            commands::settings::set_token,
            commands::settings::clear_token,
            commands::settings::list_accounts,
            commands::system::quit,
            commands::system::open_site,
            commands::system::open_site_folder,
            commands::system::open_in_code,
            commands::system::open_token_page,
            commands::system::pick_folder,
            commands::system::change_site_folder,
            commands::update::update_info,
            commands::update::check_update,
            commands::update::install_update,
            commands::update::open_update_page,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the application");
}
