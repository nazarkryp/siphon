mod app_update;
mod clipboard;
mod commands;
mod core;
mod engine;
mod job;
mod model;
mod net;
mod resolve;
mod store;
#[cfg(test)]
mod test_server;
mod tools;
mod tools_install;
mod util;

use std::sync::Arc;

use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let default_folder = app
                .path()
                .download_dir()
                .or_else(|_| app.path().home_dir())
                .unwrap_or_else(|_| data_dir.clone());
            let settings = store::load_settings(&data_dir, default_folder);
            let downloads = store::load_downloads(&data_dir);
            let core = core::Core::new(app.handle().clone(), data_dir, settings, downloads);
            app.manage(core.clone());
            core.apply_theme();

            let detect = core.clone();
            tauri::async_runtime::spawn(async move {
                detect.detect_tools().await;
            });
            let files = core.clone();
            tauri::async_runtime::spawn_blocking(move || files.check_files());
            core.start_ticker();
            clipboard::start_watcher(core);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                // A finished file can be moved or deleted while Siphon is in the background.
                WindowEvent::Focused(true) => {
                    if let Some(core) = window.try_state::<Arc<core::Core>>() {
                        let core = core.inner().clone();
                        tauri::async_runtime::spawn_blocking(move || core.check_files());
                    }
                }
                // Siphon ends with its main window. An open corner window would keep it running.
                WindowEvent::Destroyed => {
                    let _ = clipboard::close_prompt(window.app_handle());
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::resolve_link,
            commands::cancel_prefetch,
            commands::get_clipboard_prompt,
            commands::close_clipboard_prompt,
            commands::add_clipboard_link,
            commands::add_download,
            commands::add_links,
            commands::pause_download,
            commands::resume_download,
            commands::start_now,
            commands::retry_download,
            commands::cancel_download,
            commands::skip_compatible_copy,
            commands::make_compatible_copy,
            commands::remove_download,
            commands::update_options,
            commands::save_settings,
            commands::detect_tools,
            commands::check_tool_updates,
            commands::install_tool,
            commands::check_app_update,
            commands::install_app_update,
            commands::pick_folder,
            commands::free_space,
            commands::open_file,
            commands::show_in_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
