use crate::jobs::Jobs;
use asm_affinity::Bridge;
use asm_core::docs::{self, Hit, Snapshot, cache};
use asm_core::ipc::CommandError;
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
    jobs: Jobs,
    index: Jobs,
    progress: Mutex<(usize, usize)>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Index,
    Content,
}

impl Service {
    fn requests(&self, scope: Scope) -> &Jobs {
        match scope {
            Scope::Index => &self.index,
            Scope::Content => &self.jobs,
        }
    }
}

#[tauri::command]
pub fn docs_begin(state: State<'_, Service>, scope: Scope) -> u32 {
    state.requests(scope).begin()
}

#[tauri::command]
pub fn docs_cancel(state: State<'_, Service>, scope: Scope, ticket: u32) {
    state.requests(scope).cancel(ticket);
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
            Err(e) => {
                #[cfg(test)]
                eprintln!("Live SDK unavailable: {e}");
                cached.map(|s| (s, true)).ok_or(e)
            }
        }
    }
}
#[tauri::command]
pub fn docs_progress(state: State<'_, Service>) -> (usize, usize) {
    state.progress()
}
// Keep transport errors inside the job so cancellation never reads the cache.
async fn read_or_cached<T>(
    jobs: &Jobs,
    ticket: u32,
    remote: impl Future<Output = Result<T, String>>,
    profile: impl FnOnce() -> Result<PathBuf, String>,
    select: impl FnOnce(Vec<docs::Topic>) -> Option<T>,
) -> Result<(T, Option<String>), CommandError> {
    match jobs
        .run(ticket, async { Ok(remote.await) })
        .await
        .map_err(CommandError::Documentation)?
    {
        Ok(value) => Ok((value, None)),
        Err(error) => {
            let root = profile().map_err(CommandError::Profile)?;
            cache::load(&root)
                .and_then(|s| select(s.topics).map(|value| (value, Some(s.version))))
                .ok_or(CommandError::Affinity(error))
        }
    }
}

#[tauri::command]
pub async fn docs_list(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    state: State<'_, Service>,
    ticket: u32,
) -> Result<(Vec<String>, Option<String>), CommandError> {
    read_or_cached(
        &state.index,
        ticket,
        bridge.sdk_titles(),
        || crate::profiles::active(&app),
        |topics| Some(topics.into_iter().map(|t| t.title).collect()),
    )
    .await
}
#[tauri::command]
pub async fn docs_read(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    state: State<'_, Service>,
    ticket: u32,
    title: String,
) -> Result<(String, Option<String>), CommandError> {
    let (content, cached) = read_or_cached(
        &state.jobs,
        ticket,
        bridge.sdk_topic(&title),
        || crate::profiles::active(&app),
        |topics| {
            topics
                .into_iter()
                .find(|t| t.title == title)
                .map(|t| t.content)
        },
    )
    .await?;
    Ok((docs::render(&content), cached))
}
#[tauri::command]
pub async fn docs_search(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    state: State<'_, Service>,
    query: String,
    ticket: u32,
) -> Result<(Vec<Hit>, Option<String>), CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let (snapshot, offline) = state
        .jobs
        .run(ticket, state.complete(&bridge, &root))
        .await
        .map_err(CommandError::Documentation)?;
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
    ticket: u32,
) -> Result<Option<(String, bool)>, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let (snapshot, offline) = state
        .jobs
        .run(ticket, state.complete(&bridge, &root))
        .await
        .map_err(CommandError::Documentation)?;
    if crate::profiles::active(&app).map_err(CommandError::Profile)? != root {
        return Err(CommandError::Profile(
            "Profile changed during SDK export".into(),
        ));
    }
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
    export(&path, &snapshot).map_err(CommandError::Storage)?;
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
    async fn leaving_reader_cancels_only_content_and_offline_index_still_loads() {
        let service = Service::default();
        let root = tempfile::tempdir().unwrap();
        let snapshot = Snapshot {
            version: "3.1".into(),
            captured_at: "2026-10-30".into(),
            topics: vec![docs::Topic {
                title: "nodes.js".into(),
                content: "class Node {}".into(),
            }],
        };
        cache::publish(root.path(), &["nodes.js".into()], &snapshot).unwrap();
        let index = service.requests(Scope::Index).begin();
        let content = service.requests(Scope::Content).begin();
        let mut read = Box::pin(read_or_cached::<String>(
            &service.jobs,
            content,
            std::future::pending(),
            || panic!("cancelled read accessed profile"),
            |_| None,
        ));
        assert!(futures_util::poll!(&mut read).is_pending());
        service.requests(Scope::Content).cancel(content);
        assert!(matches!(
            futures_util::poll!(&mut read),
            std::task::Poll::Ready(Err(CommandError::Documentation(_)))
        ));
        let offline = async { Err("offline".to_owned()) };
        let profile = || Ok(root.path().to_owned());
        let list = read_or_cached(&service.index, index, offline, profile, |topics| {
            Some(topics.into_iter().map(|t| t.title).collect::<Vec<_>>())
        })
        .await
        .unwrap();
        assert_eq!(list, (vec!["nodes.js".to_owned()], Some("3.1".into())));
        let topic = read_or_cached(
            &service.jobs,
            service.jobs.begin(),
            async { Err("offline".into()) },
            profile,
            |topics| topics.into_iter().next().map(|t| t.content),
        )
        .await
        .unwrap();
        assert_eq!(topic, ("class Node {}".into(), Some("3.1".into())));
    }

    #[tokio::test]
    async fn cancelled_work_never_advances_to_export_and_late_cancel_is_ignored() {
        let service = Service::default();
        let queued = service.jobs.begin();
        service.jobs.cancel(queued);
        assert!(
            service
                .jobs
                .run::<()>(queued, async { panic!("stale job ran") })
                .await
                .is_err()
        );
        let first = service.jobs.begin();
        let mut pending = Box::pin(service.jobs.run(first, async {
            let _guard = service.current.lock().await;
            let progress = Progress(&service.progress);
            progress.set(1, 2);
            std::future::pending::<Result<(), String>>().await
        }));
        assert!(futures_util::poll!(&mut pending).is_pending());
        assert_eq!(service.progress(), (1, 2));
        let next = service.jobs.begin();
        service.jobs.cancel(first);
        assert!(pending.await.is_err());
        assert_eq!(service.progress(), (0, 0));
        assert!(service.current.try_lock().is_ok());
        assert_eq!(service.jobs.run(next, async { Ok(42) }).await, Ok(42));
    }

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
        let previous = Snapshot {
            version: "0.1".into(),
            captured_at: "2025-01-01T00:00:00Z".into(),
            topics: vec![docs::Topic {
                title: "previous.js".into(),
                content: "// offline".into(),
            }],
        };
        cache::publish(root.path(), &["previous.js".into()], &previous).unwrap();
        let initial = service.jobs.begin();
        let mut interrupted = Box::pin(
            service
                .jobs
                .run(initial, service.complete(&bridge, root.path())),
        );
        loop {
            tokio::select! {
                result = &mut interrupted => panic!("SDK refresh ended before cancellation: {:?}",result.map(|(_,offline)|offline)),
                _ = tokio::time::sleep(Duration::from_millis(5)) => {
                    let (done,total) = service.progress();
                    if done > 0 && done < total {
                        service.jobs.cancel(initial);
                        break;
                    }
                }
            }
        }
        assert!(interrupted.await.is_err());
        assert_eq!(service.progress(), (0, 0));
        assert_eq!(cache::load(root.path()), Some(previous));
        let next = service.jobs.begin();
        let mut refresh = Box::pin(
            service
                .jobs
                .run(next, service.complete(&bridge, root.path())),
        );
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
        assert!(
            !cached,
            "SDK refresh after cancellation returned the offline copy"
        );
        assert_eq!(last.1, s.topics.len());
        assert!(last.0 > 0);
        assert_eq!(service.progress(), (0, 0));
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
