use asm_core::{ipc::CommandError, library::Library, profile};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

const QUIET: Duration = Duration::from_millis(300);
const RECHECK: Duration = Duration::from_secs(3);
const FALLBACK: Duration = Duration::from_secs(15);
const CHECK_NAMES: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Directory {
    modified: Option<SystemTime>,
    recheck_until: Option<Instant>,
    files: Option<Vec<String>>,
}
impl Directory {
    fn check(&mut self, dir: &Path) -> bool {
        let modified = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
        // Several edits may share one timestamp on ext4 and removable drives.
        // Confirm membership during the next two polls, then return to stat only.
        let now = Instant::now();
        if self.modified != modified {
            self.modified = modified;
            self.recheck_until = Some(now + CHECK_NAMES * 2);
        } else if self.recheck_until.is_none_or(|deadline| now > deadline) {
            return false;
        }
        let files = modified.and_then(|_| Library::existing(dir).and_then(|lib| lib.list()).ok());
        if files == self.files {
            return false;
        }
        self.files = files;
        self.recheck_until = Some(now + CHECK_NAMES * 2);
        true
    }
}

#[derive(Default)]
pub struct Monitor(Mutex<Session>);

#[derive(Default)]
struct Pending {
    last: Option<Instant>,
    names: HashSet<String>,
    rescan: bool,
}

impl Pending {
    fn record(&mut self, event: notify::Result<notify::Event>) {
        self.last = Some(Instant::now());
        if let Ok(event) = event
            && !event.need_rescan()
            && !event.paths.is_empty()
        {
            for path in event.paths {
                if self.rescan || self.names.len() >= 4096 {
                    self.rescan = true;
                    break;
                }
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    self.names.insert(name.to_lowercase());
                } else {
                    self.rescan = true;
                }
            }
        } else {
            self.rescan = true;
        }
    }
}

#[derive(Default)]
struct Session {
    root: PathBuf,
    directories: Vec<PathBuf>,
    watcher: Option<RecommendedWatcher>,
    pending: Arc<Mutex<Pending>>,
    checked: Option<Instant>,
    refreshed: Option<Instant>,
    retry: bool,
    settling: bool,
    names: Vec<Directory>,
    names_checked: Option<Instant>,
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
                    // Missed events during disconnect may leave the same names,
                    // sizes and modification times with different contents.
                    crate::local::invalidate(None)?;
                    // Reconcile edits made before the OS subscription is fully active.
                    self.names = self
                        .directories
                        .iter()
                        .map(|_| Directory::default())
                        .collect();
                    self.check_names();
                    self.settling = true;
                    self.refreshed = Some(Instant::now());
                    return Ok(true);
                }
            }
        }
        // Some drives coalesce create/delete into a directory notification.
        // Stat only the directories while idle and list names on timestamp change.
        let membership = self
            .names_checked
            .is_none_or(|t| t.elapsed() >= CHECK_NAMES)
            && self.check_names();
        let mut pending = self.pending.lock().map_err(|e| e.to_string())?;
        let fallback = if self.settling {
            Duration::from_secs(1)
        } else if self.retry {
            RECHECK
        } else {
            FALLBACK
        };
        if membership && pending.last.is_none() {
            pending.last = Some(Instant::now());
        }
        if pending.last.is_some_and(|t| t.elapsed() >= QUIET)
            || self.refreshed.is_none_or(|t| t.elapsed() >= fallback)
        {
            self.settling = false;
            let changes = std::mem::take(&mut *pending);
            drop(pending);
            if changes.rescan || !changes.names.is_empty() {
                crate::local::invalidate((!changes.rescan).then_some(&changes.names))?;
            }
            self.check_names();
            self.refreshed = Some(Instant::now());
            return Ok(true);
        }
        Ok(false)
    }

    fn check_names(&mut self) -> bool {
        let mut changed = false;
        for (dir, state) in self.directories.iter().zip(&mut self.names) {
            changed |= state.check(dir);
        }
        self.names_checked = Some(Instant::now());
        changed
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
                    t.record(event);
                }
            })
        else {
            self.retry = true;
            return;
        };
        self.retry = false;
        for dir in &self.directories {
            if !dir.is_absolute()
                || !dir.is_dir()
                || watcher.watch(dir, RecursiveMode::NonRecursive).is_err()
            {
                self.retry = true;
            }
        }
        self.watcher = Some(watcher);
    }
}

#[tauri::command]
pub async fn scripts_changed(app: tauri::AppHandle) -> Result<bool, CommandError> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
        app.state::<Monitor>()
            .0
            .lock()
            .map_err(|e| CommandError::Worker(e.to_string()))?
            .poll(&root)
            .map_err(CommandError::Storage)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, thread::sleep};

    #[test]
    fn coalesce_renames_and_honor_rescan_requests() {
        let mut pending = Pending::default();
        let rename = notify::Event::new(notify::EventKind::Any)
            .add_path("scripts/Old.js".into())
            .add_path("scripts/New.js".into());
        pending.record(Ok(rename.clone()));
        pending.record(Ok(rename));
        assert_eq!(
            pending.names,
            HashSet::from(["old.js".into(), "new.js".into()])
        );
        assert!(!pending.rescan);
        pending.record(Ok(notify::Event::new(notify::EventKind::Any)
            .add_path("scripts/New.js".into())
            .set_flag(notify::event::Flag::Rescan)));
        assert!(pending.rescan);
    }

    #[track_caller]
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

    #[cfg(unix)]
    #[test]
    fn identical_directory_timestamps_do_not_hide_a_second_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let handle = fs::File::open(path).unwrap();
        let fixed = handle.metadata().unwrap().modified().unwrap();
        let mut state = Directory::default();
        assert!(state.check(path));
        let script = path.join("fast.js");
        fs::write(&script, "one").unwrap();
        handle.set_modified(fixed).unwrap();
        assert!(state.check(path));
        assert!(!state.check(path));
        fs::remove_file(script).unwrap();
        handle.set_modified(fixed).unwrap();
        assert!(state.check(path));
        assert!(!state.check(path));
    }

    #[test]
    fn lost_events_reconcile_without_reloading_for_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("MyScripts");
        fs::create_dir(&path).unwrap();
        let mut session = Session::default();
        assert!(session.poll(dir.path()).unwrap());
        session.watcher = None;
        session.pending = Arc::default();
        session.settling = false;
        fs::write(path.join("note.txt"), "unrelated").unwrap();
        session.names_checked = None;
        assert!(!session.poll(dir.path()).unwrap());
        assert!(session.pending.lock().unwrap().last.is_none());
        let file = path.join("new.js");
        fs::write(&file, "new").unwrap();
        session.names_checked = None;
        wait(&mut session, dir.path());
        assert!(!session.poll(dir.path()).unwrap());
        fs::remove_file(file).unwrap();
        session.names_checked = None;
        wait(&mut session, dir.path());
        assert!(!session.poll(dir.path()).unwrap());
    }

    #[test]
    fn primary_drive_resubscribes_after_reconnection() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let external = root.join("volume");
        profile::atomic_json(
            &root.join("config.json"),
            &serde_json::json!({"scriptsDirectory": external}),
        )
        .unwrap();
        let mut session = Session::default();
        assert!(session.poll(root).unwrap());
        assert!(session.retry);
        assert!(!external.exists());
        fs::create_dir(&external).unwrap();
        fs::write(external.join("returned.js"), "// available").unwrap();
        session.checked = None;
        assert!(session.poll(root).unwrap());
        assert!(!session.retry);
        assert_eq!(session.names[0].files.as_ref().unwrap(), &["returned.js"]);
        assert!(!root.join("MyScripts").exists());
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
