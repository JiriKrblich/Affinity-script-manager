use crate::profiles::active;
use asm_core::{
    ipc::CommandError,
    profile,
    relocation::{
        Choice, Summary,
        native::{Plan, primary},
    },
};
use std::{collections::BTreeMap, sync::Mutex};
use tauri::{AppHandle, State};

#[derive(Default)]
pub struct Pending(Mutex<(u64, Option<Plan>)>);

#[tauri::command]
pub async fn main_folder(app: AppHandle) -> Result<(String, bool), CommandError> {
    let root = active(&app).map_err(CommandError::Profile)?;
    let config = profile::configuration(&root)?;
    Ok((
        primary(&root, &config).to_string_lossy().into_owned(),
        config["scriptsDirectory"].is_null(),
    ))
}

#[tauri::command]
pub async fn plan_folder(
    app: AppHandle,
    state: State<'_, Pending>,
    use_default: bool,
) -> Result<Option<(u64, Summary)>, CommandError> {
    let root = active(&app).map_err(CommandError::Profile)?;
    let target = if use_default {
        let dir = root.join("MyScripts");
        std::fs::create_dir_all(&dir)?;
        dir
    } else {
        let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await else {
            return Ok(None);
        };
        dir.path().to_owned()
    };
    let plan = tauri::async_runtime::spawn_blocking(move || Plan::prepare(&root, &target))
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))??;
    let mut slot = state
        .0
        .lock()
        .map_err(|_| CommandError::Worker("Folder lock failed".into()))?;
    slot.0 += 1;
    let summary = plan.summary.clone();
    slot.1 = Some(plan);
    Ok(Some((slot.0, summary)))
}

#[tauri::command]
pub async fn apply_folder(
    app: AppHandle,
    state: State<'_, Pending>,
    id: u64,
    moving: bool,
    choices: BTreeMap<String, Choice>,
) -> Result<Vec<String>, CommandError> {
    let root = active(&app).map_err(CommandError::Profile)?;
    let plan = {
        let mut slot = state
            .0
            .lock()
            .map_err(|_| CommandError::Worker("Folder lock failed".into()))?;
        if slot.0 != id {
            return Err(CommandError::InvalidInput("Folder plan expired".into()));
        }
        slot.1
            .take()
            .ok_or_else(|| CommandError::InvalidInput("Choose a folder first".into()))?
    };
    tauri::async_runtime::spawn_blocking(move || plan.apply(&root, moving, &choices))
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))?
        .map_err(CommandError::from)
}
