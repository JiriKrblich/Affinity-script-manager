use asm_affinity::Bridge;
use asm_core::docs::{self, Hit, Snapshot, cache};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, State};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

struct Stored {
    root: PathBuf,
    checked: Instant,
    snapshot: Arc<Snapshot>,
}
#[derive(Default)]
pub struct Service {
    current: tokio::sync::Mutex<Option<Stored>>,
    progress: Mutex<(usize, usize)>,
}

struct Progress<'a>(&'a Mutex<(usize, usize)>);
impl Progress<'_> {
    fn set(&self, done: usize, total: usize) {
        if let Ok(mut progress) = self.0.lock() {
            *progress = (done, total);
        }
    }
}
impl Drop for Progress<'_> {
    fn drop(&mut self) {
        self.set(0, 0);
    }
}

impl Service {
    fn progress(&self) -> (usize, usize) {
        self.progress.lock().map(|p| *p).unwrap_or_default()
    }

    async fn complete(
        &self,
        bridge: &Bridge,
        root: &Path,
    ) -> Result<(Arc<Snapshot>, bool), String> {
        let mut guard = self.current.lock().await;
        let same = guard.as_ref().filter(|s| s.root == root);
        if let Some(saved) = same.filter(|s| s.checked.elapsed() < Duration::from_secs(30)) {
            return Ok((saved.snapshot.clone(), false));
        }
        let cached = same
            .map(|s| s.snapshot.clone())
            .or_else(|| cache::load(root).map(Arc::new));
        let result = async {
            let version = bridge.sdk_version().await?;
            if let Some(saved) = cached.as_ref().filter(|s| s.version == version) {
                return Ok(saved.clone());
            }
            let titles = bridge.sdk_titles().await?;
            // The cache lock outlives this guard, including on cancellation.
            let progress = Progress(&self.progress);
            progress.set(0, titles.len());
            let mut snapshot = bridge
                .sdk_snapshot(&version, &titles, |done, total| progress.set(done, total))
                .await?;
            snapshot.captured_at = OffsetDateTime::now_utc()
                .format(&Rfc3339)
                .map_err(|e| e.to_string())?;
            cache::publish(root, &titles, &snapshot)?;
            Ok::<_, String>(Arc::new(snapshot))
        }
        .await;
        match result {
            Ok(snapshot) => {
                *guard = Some(Stored {
                    root: root.to_owned(),
                    checked: Instant::now(),
                    snapshot: snapshot.clone(),
                });
                Ok((snapshot, false))
            }
            Err(e) => cached.map(|s| (s, true)).ok_or(e),
        }
    }
}
#[tauri::command]
pub fn docs_progress(state: State<'_, Service>) -> (usize, usize) {
    state.progress()
}
#[tauri::command]
pub async fn docs_list(
    app: AppHandle,
    bridge: State<'_, Bridge>,
) -> Result<(Vec<String>, Option<String>), String> {
    match bridge.sdk_titles().await {
        Ok(list) => Ok((list, None)),
        Err(e) => {
            let s = cache::load(&crate::profiles::active(&app)?).ok_or(e)?;
            Ok((
                s.topics.into_iter().map(|t| t.title).collect(),
                Some(s.version),
            ))
        }
    }
}
#[tauri::command]
pub async fn docs_read(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    title: String,
) -> Result<(String, Option<String>), String> {
    let (content, cached) = match bridge.sdk_topic(&title).await {
        Ok(text) => (text, None),
        Err(e) => {
            let s = cache::load(&crate::profiles::active(&app)?).ok_or_else(|| e.clone())?;
            let topic = s.topics.into_iter().find(|t| t.title == title).ok_or(e)?;
            (topic.content, Some(s.version))
        }
    };
    Ok((docs::render(&content), cached))
}
#[tauri::command]
pub async fn docs_search(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    state: State<'_, Service>,
    query: String,
) -> Result<(Vec<Hit>, Option<String>), String> {
    let (snapshot, offline) = state
        .complete(&bridge, &crate::profiles::active(&app)?)
        .await?;
    Ok((
        snapshot.search(&query),
        offline.then(|| snapshot.version.clone()),
    ))
}
#[tauri::command]
pub async fn docs_export(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    state: State<'_, Service>,
) -> Result<Option<(String, bool)>, String> {
    let (snapshot, offline) = state
        .complete(&bridge, &crate::profiles::active(&app)?)
        .await?;
    let Some(path) = rfd::AsyncFileDialog::new()
        .add_filter("Markdown", &["md"])
        .set_file_name(format!("Affinity-SDK-{}.md", snapshot.version))
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let mut path = path.path().to_owned();
    if path.extension().is_none() {
        path.set_extension("md");
    }
    export(&path, &snapshot)?;
    Ok(Some((snapshot.version.clone(), offline)))
}
fn export(path: &Path, snapshot: &Snapshot) -> Result<(), String> {
    use std::io::Write;
    if path
        .extension()
        .and_then(|v| v.to_str())
        .is_none_or(|s| !s.eq_ignore_ascii_case("md"))
    {
        return Err("Expected Markdown file".into());
    }
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err("Expected regular file".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing directory")?)
        .map_err(|e| e.to_string())?;
    tmp.write_all(snapshot.markdown().as_bytes())
        .map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn cancellation_releases_progress_before_next_snapshot() {
        let service = Service::default();
        let pending = async {
            let _guard = service.current.lock().await;
            let progress = Progress(&service.progress);
            progress.set(3, 10);
            std::future::pending::<()>().await;
        };
        let mut pending = Box::pin(pending);
        tokio::select! {
            biased;
            _ = &mut pending => unreachable!(),
            _ = std::future::ready(()) => (),
        }
        assert_eq!(service.progress(), (3, 10));
        drop(pending);
        assert!(service.current.try_lock().is_ok());
        assert_eq!(service.progress(), (0, 0));
    }

    #[tokio::test]
    #[ignore = "reads the entire SDK from running Affinity into a temporary directory"]
    async fn live_complete_sdk() {
        let root = tempfile::tempdir().unwrap();
        let service = Service::default();
        let bridge = Bridge::default();
        let mut refresh = Box::pin(service.complete(&bridge, root.path()));
        let mut last = (0, 0);
        let mut timer = tokio::time::interval(Duration::from_millis(10));
        let (s, cached) = loop {
            tokio::select! {
                result = &mut refresh => break result.unwrap(),
                _ = timer.tick() => {
                    let (done,total) = service.progress();
                    assert!(done <= total && done >= last.0);
                    if last.1 > 0 { assert_eq!(total, last.1); }
                    last = (done,total);
                }
            }
        };
        assert_eq!(last.1, s.topics.len());
        assert!(last.0 > 0);
        assert_eq!(service.progress(), (0, 0));
        assert!(!cached);
        assert!(s.valid());
        let restored = cache::load(root.path()).unwrap();
        assert_eq!(s.as_ref(), &restored);
        assert!(!restored.search("nodes.js").is_empty());
        let path = root.path().join("sdk.md");
        export(&path, &s).unwrap();
        let md = std::fs::read_to_string(path).unwrap();
        assert!(md.contains("## nodes.js"));
        assert_eq!(md, s.markdown());
        println!("{} topics, {} Markdown bytes", s.topics.len(), md.len());
    }
}
