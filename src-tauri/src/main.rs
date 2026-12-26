#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod cli;
mod close;
mod community;
mod docs;
mod editor;
mod files;
mod folders;
mod jobs;
mod local;
mod profiles;
mod release;
mod share;
mod transfer;
mod watch;
mod window;
use asm_affinity::Bridge;
use asm_core::ipc::CommandError;

use tauri::State;

#[tauri::command]
async fn affinity_health(
    panels: State<'_, jobs::Panels>,
    ticket: u32,
    bridge: State<'_, Bridge>,
) -> Result<asm_core::health::Health, CommandError> {
    panels
        .health
        .run(ticket, bridge.health())
        .await
        .map_err(CommandError::Affinity)
}

#[tauri::command]
async fn library(bridge: State<'_, Bridge>) -> Result<Vec<String>, CommandError> {
    bridge.titles().await.map_err(CommandError::Affinity)
}

#[tauri::command]
async fn verify_installation(
    bridge: State<'_, Bridge>,
    title: String,
    file: String,
) -> Result<Option<String>, CommandError> {
    bridge
        .lookup_script(&title, &file)
        .await
        .map_err(CommandError::Affinity)
}

#[tauri::command]
async fn read_script(
    jobs: State<'_, jobs::Jobs>,
    ticket: Option<u32>,
    bridge: State<'_, Bridge>,
    title: String,
) -> Result<String, CommandError> {
    jobs.editor(ticket, bridge.read(&title))
        .await
        .map_err(CommandError::Affinity)
}

#[tauri::command]
async fn run(bridge: State<'_, Bridge>, code: String) -> Result<String, CommandError> {
    bridge.execute(&code).await.map_err(CommandError::Affinity)
}

#[tauri::command]
async fn preview(
    jobs: State<'_, jobs::Jobs>,
    ticket: Option<u32>,
    bridge: State<'_, Bridge>,
) -> Result<Option<String>, CommandError> {
    jobs.editor(ticket, bridge.preview())
        .await
        .map_err(CommandError::Affinity)
}

#[tauri::command]
async fn message(window: tauri::WebviewWindow, text: String, confirm: bool) -> bool {
    show_message(window, text, confirm).await
}

// The portal backend of rfd delegates message dialogs to an optional Zenity
// executable. Use the existing GTK main loop so confirmation works offline
// even on a minimal desktop without Zenity.
#[cfg(target_os = "linux")]
async fn show_message(window: tauri::WebviewWindow, text: String, confirm: bool) -> bool {
    use gtk::{ButtonsType, DialogFlags, MessageDialog, MessageType, ResponseType, prelude::*};
    let (send, receive) = tokio::sync::oneshot::channel();
    let owner = window.clone();
    if window
        .run_on_main_thread(move || {
            let Ok(parent) = owner.gtk_window() else {
                return;
            };
            let (kind, buttons) = if confirm {
                (MessageType::Question, ButtonsType::OkCancel)
            } else {
                (MessageType::Info, ButtonsType::Ok)
            };
            let dialog = MessageDialog::new(
                Some(&parent),
                DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT,
                kind,
                buttons,
                &text.replace('\0', "�"),
            );
            dialog.set_title("Script Manager for Affinity");
            if confirm {
                dialog.set_default_response(ResponseType::Cancel);
            }
            gtk::glib::MainContext::default().spawn_local(async move {
                let accepted = dialog.run_future().await == ResponseType::Ok;
                dialog.close();
                let _ = send.send(accepted);
            });
        })
        .is_err()
    {
        return false;
    }
    receive.await.unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
async fn show_message(window: tauri::WebviewWindow, text: String, confirm: bool) -> bool {
    use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult};
    let buttons = if confirm {
        MessageButtons::OkCancel
    } else {
        MessageButtons::Ok
    };
    matches!(
        AsyncMessageDialog::new()
            .set_parent(&window)
            .set_title("Script Manager for Affinity")
            .set_description(text)
            .set_buttons(buttons)
            .show()
            .await,
        MessageDialogResult::Ok
    )
}

fn main() {
    // Build the configured window ourselves so policy callbacks run before
    // the first navigation, including with a platform-specific window config.
    let mut context = tauri::generate_context!();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--cli")) {
        std::process::exit(cli::main(&context.config().identifier));
    }
    let [main] = context.config_mut().app.windows.as_mut_slice() else {
        panic!("Expected exactly one Script Manager window");
    };
    main.create = false;
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(close::menu).on_menu_event(|app, event| {
        if event.id().as_ref() == close::QUIT {
            app.exit(0);
        }
    });
    builder
        .setup(|app| {
            use tauri::Manager;
            let root = app.path().config_dir()?;
            app.manage(profiles::Session::launch(
                &app.path().app_data_dir()?,
                &root,
            ));
            asm_core::legacy::register(
                profiles::SOURCES
                    .iter()
                    .map(|name| root.join(name))
                    .collect(),
            )?;
            window::create(app)?;
            Ok(())
        })
        .manage(close::Guard::default())
        .manage(watch::Monitor::default())
        .manage(community::Service::default())
        .manage(jobs::Panels::default())
        .manage(jobs::Jobs::default())
        .manage(docs::Service::default())
        .manage(files::Imports::default())
        .on_window_event(files::drop_event)
        .manage(folders::Pending::default())
        .manage(Bridge::default())
        .manage(share::SystemClipboard::default())
        .invoke_handler(tauri::generate_handler![
            message,
            close::protect_editor,
            watch::scripts_changed,
            release::check_updates,
            folders::main_folder,
            folders::plan_folder,
            folders::apply_folder,
            community::repositories,
            community::change_repository,
            community::community_catalog,
            community::community_statistics,
            community::download::community_script,
            community::history::script_history,
            community::history::save_revision,
            community::history::author_link,
            profiles::settings,
            profiles::save_settings,
            files::open_target,
            files::pick_scripts,
            files::close_import,
            files::save_import,
            transfer::remote_metadata,
            transfer::download_script,
            transfer::export_script,
            affinity_health,
            jobs::panel_begin,
            jobs::panel_cancel,
            api::api_status,
            api::scan_compatibility,
            docs::docs_list,
            docs::docs_read,
            docs::docs_search,
            docs::docs_export,
            docs::docs_progress,
            jobs::editor_begin,
            jobs::editor_cancel,
            docs::docs_begin,
            docs::docs_cancel,
            share::prepare_issue,
            library,
            verify_installation,
            read_script,
            run,
            preview,
            local::watched_folders,
            local::add_watched_folder,
            local::remove_watched_folder,
            local::favorites,
            local::toggle_favorite,
            local::local_files,
            local::library_source,
            local::install_revision,
            local::install_script,
            local::installed_differs,
            cli::install_cli,
            editor::code_editor,
            editor::edit_local,
            local::local_read,
            local::rename_local,
            local::trash_local,
            local::local_save
        ])
        .build(context)
        .expect("failed to start Script Manager")
        .run(close::handle);
}
