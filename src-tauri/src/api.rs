use crate::jobs::Jobs;
use asm_affinity::Bridge;
use asm_core::api::{
    Scan, Status,
    parser::{MODULES, Modules},
    store,
};
use asm_core::ipc::CommandError;
use std::path::Path;
use tauri::{AppHandle, State};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct Monitor {
    publish: Mutex<()>,
    jobs: Jobs,
}

#[tauri::command]
pub fn api_begin(monitor: State<'_, Monitor>) -> u32 {
    monitor.jobs.begin()
}

#[tauri::command]
pub fn api_cancel(monitor: State<'_, Monitor>, ticket: u32) {
    monitor.jobs.cancel(ticket);
}

async fn fetch(bridge: &Bridge, version: &str) -> Result<Modules, String> {
    let titles = bridge.sdk_titles().await?;
    if !MODULES
        .iter()
        .all(|name| titles.iter().any(|title| title == name))
    {
        return Err("Missing required Affinity modules".into());
    }
    let mut modules = Modules::new();
    for name in MODULES {
        modules.insert(name.to_owned(), bridge.sdk_topic(name).await?);
    }
    if bridge.sdk_version().await? != version {
        return Err("Affinity version changed during capture".into());
    }
    Ok(modules)
}

async fn sync(
    root: &Path,
    bridge: &Bridge,
    monitor: &Monitor,
    ticket: u32,
) -> Result<Status, String> {
    let _guard = monitor
        .jobs
        .run(ticket, async { Ok(monitor.publish.lock().await) })
        .await?;
    let version = monitor.jobs.run(ticket, bridge.sdk_version()).await?;
    let previous = store::load(root)?;
    if previous.iter().any(|row| row.version == version) {
        return store::status(&previous, Some(&version));
    }
    let modules = monitor.jobs.run(ticket, fetch(bridge, &version)).await?;
    // Once a complete snapshot has been captured, finish publishing under
    // the lock even if the user leaves the page during the filesystem write.
    let now = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|e| e.to_string())?;
    let root = root.to_owned();
    tauri::async_runtime::spawn_blocking(move || store::publish(&root, version, now, modules))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn api_status(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    monitor: State<'_, Monitor>,
    ticket: u32,
) -> Result<(Status, Option<String>), CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    match sync(&root, &bridge, &monitor, ticket).await {
        Ok(status) => Ok((status, None)),
        Err(error) => Ok((
            store::status(&store::load(&root).map_err(CommandError::Storage)?, None)
                .map_err(CommandError::Storage)?,
            Some(error),
        )),
    }
}
#[tauri::command]
pub async fn scan_compatibility(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    monitor: State<'_, Monitor>,
    ticket: u32,
    version: String,
) -> Result<Scan, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let status = store::status(
        &store::load(&root).map_err(CommandError::Storage)?,
        Some(&version),
    )
    .map_err(CommandError::Storage)?;
    if status.current_version.as_deref() != Some(&version) {
        return Err(CommandError::InvalidInput(
            "Refresh API changes before scanning".into(),
        ));
    }
    monitor
        .jobs
        .run(ticket, bridge.scan_compatibility(&status))
        .await
        .map_err(CommandError::Affinity)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn leaving_docs_drops_queued_capture_without_starting_affinity() {
        let root = tempfile::tempdir().unwrap();
        let monitor = Monitor::default();
        let bridge = Bridge::default();
        let guard = monitor.publish.lock().await;
        let ticket = monitor.jobs.begin();
        let mut queued = Box::pin(sync(root.path(), &bridge, &monitor, ticket));
        assert!(futures_util::poll!(&mut queued).is_pending());
        monitor.jobs.cancel(ticket);
        assert!(matches!(
            futures_util::poll!(&mut queued),
            std::task::Poll::Ready(Err(_))
        ));
        drop(guard);
        assert!(monitor.publish.try_lock().is_ok());
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    #[ignore = "reads running Affinity SDK and legacy snapshots, writes only a temporary profile"]
    async fn live_version_comparison() {
        let root = tempfile::tempdir().unwrap();
        let legacy = std::path::PathBuf::from(std::env::var_os("ASM_API_ROOT").unwrap());
        let bridge = Bridge::default();
        let version = bridge.sdk_version().await.unwrap();
        let rows = store::load(legacy.parent().unwrap()).unwrap();
        let expected = store::status(&rows, Some(&version)).unwrap();
        let prior = expected.previous_version.as_ref().unwrap();
        let dir = root.path().join("docs_versions");
        std::fs::create_dir(&dir).unwrap();
        let file = format!("{prior}.json");
        std::fs::copy(legacy.join(&file), dir.join(&file)).unwrap();
        let monitor = Monitor::default();
        let actual = sync(root.path(), &bridge, &monitor, monitor.jobs.begin())
            .await
            .unwrap();
        assert_eq!(actual.current_version, Some(version));
        let mut wanted = expected.changes;
        wanted.sort_by_cached_key(|c| (c.module.clone(), c.name.to_lowercase()));
        assert_eq!(actual.changes.len(), wanted.len());
        for (a, e) in actual.changes.iter().zip(wanted) {
            assert_eq!(a, &e)
        }
        let again = sync(root.path(), &bridge, &monitor, monitor.jobs.begin())
            .await
            .unwrap();
        assert_eq!(again.changes, actual.changes);
        println!(
            "{} matching changes after live sync and reload",
            again.changes.len()
        );
    }
}
