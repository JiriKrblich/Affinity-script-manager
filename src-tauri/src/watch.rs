use asm_core::profile;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_millis(300);
const RECHECK: Duration = Duration::from_secs(3);
const FALLBACK: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Monitor(Mutex<Session>);

#[derive(Default)]
struct Session {
    root: PathBuf,
    directories: Vec<PathBuf>,
    watcher: Option<RecommendedWatcher>,
    pending: Arc<Mutex<Option<Instant>>>,
    checked: Option<Instant>,
    refreshed: Option<Instant>,
    retry: bool,
    settling: bool,
}

impl Session {
    fn poll(&mut self, root: &Path) -> Result<bool, String> {
        let switched = self.root != root;
        if switched {
            *self = Self {
                root: root.into(),
                ..Self::default()
            };
        }
        if self.checked.is_none_or(|t| t.elapsed() >= RECHECK) {
            let config = profile::configuration(root).map_err(|e| e.to_string())?;
            let mut paths: Vec<PathBuf> = serde_json::from_value(config["watchedFolders"].clone())
                .map_err(|e| e.to_string())?;
            paths.push(
                config["scriptsDirectory"]
                    .as_str()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| root.join("MyScripts")),
            );
            paths.sort();
            paths.dedup();
            self.checked = Some(Instant::now());
            if paths != self.directories || self.retry || paths.iter().any(|dir| !dir.is_dir()) {
                let changed = paths != self.directories;
                self.directories = paths;
                self.subscribe();
                if changed || !self.retry {
                    // Reconcile edits made before the OS subscription is fully active.
                    self.settling = true;
                    self.refreshed = Some(Instant::now());
                    return Ok(true);
                }
            }
        }
        let mut pending = self.pending.lock().map_err(|e| e.to_string())?;
        let fallback = if self.settling {
            Duration::from_secs(1)
        } else if self.retry {
            RECHECK
        } else {
            FALLBACK
        };
        if pending.is_some_and(|t| t.elapsed() >= QUIET)
            || self.refreshed.is_none_or(|t| t.elapsed() >= fallback)
        {
            self.settling = false;
            *pending = None;
            self.refreshed = Some(Instant::now());
            return Ok(true);
        }
        Ok(false)
    }

    fn subscribe(&mut self) {
        self.watcher = None;
        self.pending = Arc::default();
        let pending = self.pending.clone();
        let Ok(mut watcher) =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = &event
                    && !event.need_rescan()
                    && (event.kind.is_access()
                        || (!event.paths.is_empty()
                            && !event.paths.iter().any(|path| {
                                path.extension()
                                    .is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
                            })))
                {
                    return;
                }
                if let Ok(mut t) = pending.lock() {
                    *t = Some(Instant::now());
                }
            })
        else {
            self.retry = true;
            return;
        };
        self.retry = false;
        for dir in &self.directories {
            if !dir.is_absolute() || watcher.watch(dir, RecursiveMode::NonRecursive).is_err() {
                self.retry = true;
            }
        }
        self.watcher = Some(watcher);
    }
}

#[tauri::command]
pub async fn scripts_changed(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let root = crate::profiles::active(&app)?;
        app.state::<Monitor>()
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .poll(&root)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, thread::sleep};

    fn wait(s: &mut Session, root: &Path) {
        let start = Instant::now();
        while !s.poll(root).unwrap() {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "missing filesystem notification"
            );
            sleep(Duration::from_millis(30));
        }
    }

    #[test]
    fn changes_are_coalesced_and_scoped_to_active_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        let watched = tmp.path().join("other");
        for dir in [a.join("MyScripts"), b.join("MyScripts"), watched.clone()] {
            fs::create_dir_all(dir).unwrap();
        }
        asm_core::watched::native::add(&a, &watched).unwrap();
        let mut s = Session::default();
        assert!(s.poll(&a).unwrap());
        assert!(!s.retry);
        wait(&mut s, &a);
        let file = watched.join("demo.js");
        for code in ["a", "ab", "abc"] {
            fs::write(&file, code).unwrap();
        }
        wait(&mut s, &a);
        assert!(!s.poll(&a).unwrap());
        fs::remove_file(&file).unwrap();
        wait(&mut s, &a);
        assert!(s.poll(&b).unwrap());
        wait(&mut s, &b);
        fs::write(&file, "ignored").unwrap();
        fs::write(b.join("MyScripts/demo.txt"), "ignored").unwrap();
        sleep(Duration::from_millis(650));
        assert!(!s.poll(&b).unwrap());
        fs::write(b.join("MyScripts/new.js"), "new").unwrap();
        wait(&mut s, &b);
    }
}
