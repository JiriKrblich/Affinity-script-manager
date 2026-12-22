use asm_core::{
    import::{Item, Report, native::Batch},
    library::Library,
};
use std::{path::PathBuf, sync::Mutex};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
#[tauri::command]
pub fn open_target(app: AppHandle, target: String) -> Result<(), String> {
    match target.as_str() {
        "issues" => open::that("https://github.com/JiriKrblich/Affinity-script-manager/issues"),
        "community" => open::that("https://github.com/JiriKrblich/Affinity-Community-Scripts"),
        "official" => open::that("https://sdk.affinity.studio/"),
        "mcp" => open::that("https://github.com/Stolgeth/mcp.af"),
        "guide" => open::that("https://bolloplayer.github.io/affinity-mcp-setup/"),
        "release" => {
            open::that("https://github.com/JiriKrblich/Affinity-script-manager/releases/latest")
        }
        "manager" | "github" => {
            open::that("https://github.com/JiriKrblich/Affinity-script-manager")
        }
        "folder" => open::that(crate::profiles::library_path(&app)?),
        _ => return Err("Unknown destination".into()),
    }
    .map_err(|e| e.to_string())
}

#[derive(Default)]
pub struct Imports {
    dropped: Mutex<Vec<PathBuf>>,
    current: Mutex<(u64, Option<Batch>)>,
}

pub fn drop_event(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
        let state = window.state::<Imports>();
        if let Ok(mut dropped) = state.dropped.lock() {
            dropped.clone_from(paths);
            drop(dropped);
            let _ = window.emit("scripts-dropped", ());
        }
    }
}

#[tauri::command]
pub async fn pick_scripts(
    state: State<'_, Imports>,
    dropped: bool,
) -> Result<Option<(u64, Vec<Item>)>, String> {
    let paths = if dropped {
        std::mem::take(&mut *state.dropped.lock().map_err(|_| "Drop unavailable")?)
    } else {
        rfd::AsyncFileDialog::new()
            .add_filter("Scripts", &["js", "afscript", "afscripts"])
            .pick_files()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.path().to_owned())
            .collect()
    };
    if paths.is_empty() {
        return Ok(None);
    }
    let batch = tauri::async_runtime::spawn_blocking(move || Batch::read(paths))
        .await
        .map_err(|e| e.to_string())??;
    let items = batch.items();
    let mut slot = state.current.lock().map_err(|_| "Import unavailable")?;
    slot.0 += 1;
    slot.1 = Some(batch);
    Ok(Some((slot.0, items)))
}
fn take(state: &Imports, id: u64) -> Result<Batch, String> {
    let mut slot = state.current.lock().map_err(|_| "Import unavailable")?;
    if slot.0 != id {
        return Err("Selection changed".into());
    }
    slot.1.take().ok_or("Selection expired".into())
}
#[tauri::command]
pub fn close_import(
    state: State<'_, Imports>,
    id: u64,
    editor: Option<usize>,
) -> Result<Option<(String, String)>, String> {
    let batch = take(&state, id)?;
    Ok(editor
        .and_then(|i| batch.draft(i))
        .map(|(name, code)| (name.to_owned(), code.to_owned())))
}
#[tauri::command]
pub async fn save_import(
    app: AppHandle,
    state: State<'_, Imports>,
    id: u64,
    selection: Vec<usize>,
) -> Result<Vec<Report>, String> {
    let root = crate::profiles::library_path(&app)?;
    let batch = take(&state, id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let lib = Library::open(&root).map_err(|e| e.to_string())?;
        batch.save(&lib, &selection)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_current_selection_can_be_consumed_once() {
        let state = Imports::default();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures/collection.afscripts");
        *state.current.lock().unwrap() = (2, Some(Batch::read(vec![path]).unwrap()));
        assert!(take(&state, 1).is_err());
        let current = take(&state, 2).unwrap();
        assert_eq!(current.items()[1].name, "Hello");
        assert!(take(&state, 2).is_err());
    }
}
