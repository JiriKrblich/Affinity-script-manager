use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub source: String,
    pub target: String,
    pub source_count: usize,
    pub target_count: usize,
    pub unavailable: Option<String>,
    pub conflicts: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    #[default]
    Keep,
    Rename,
    Replace,
}

#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use super::*;
    use crate::{
        library::{Library, validate},
        profile,
    };
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{
        collections::{BTreeMap, HashSet},
        fs, io,
        path::{Path, PathBuf},
    };
    use tempfile::{NamedTempFile, TempPath};

    type Fingerprint = [u8; 32];
    type Files = BTreeMap<String, Fingerprint>;
    pub(crate) fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(io::Error::other("Not a regular file"));
        }
        let mut hash = Sha256::new();
        io::copy(&mut fs::File::open(path)?, &mut hash)?;
        Ok(hash.finalize().into())
    }
    fn files(dir: &Path) -> io::Result<Files> {
        if !fs::symlink_metadata(dir)?.is_dir() {
            return Err(io::Error::other("Invalid folder"));
        }
        Library(dir.into())
            .list()?
            .into_iter()
            .map(|name| Ok((name.clone(), fingerprint(&dir.join(&name))?)))
            .collect()
    }
    pub fn primary(root: &Path, config: &Value) -> PathBuf {
        config["scriptsDirectory"]
            .as_str()
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("MyScripts"))
    }
    pub(crate) fn same(a: &Path, b: &Path) -> bool {
        a == b || matches!((a.canonicalize(),b.canonicalize()),(Ok(x),Ok(y)) if x==y)
    }
    #[derive(Debug, PartialEq, Eq)]
    pub struct Plan {
        pub summary: Summary,
        root: PathBuf,
        source: Files,
        target: Files,
    }
    fn path_text(p: &Path) -> io::Result<String> {
        p.to_str()
            .map(String::from)
            .ok_or_else(|| io::Error::other("Invalid directory name"))
    }
    impl Plan {
        pub fn prepare(root: &Path, target: &Path) -> io::Result<Self> {
            let target = target.canonicalize()?;
            let source = primary(root, &profile::configuration(root)?);
            if same(&source, &target) {
                return Err(io::Error::other("Already the main folder"));
            }
            let (src, unavailable) = match files(&source) {
                Ok(s) => (s, None),
                Err(e) => (Files::new(), Some(e.to_string())),
            };
            let dst = files(&target)?;
            let conflicts = src
                .keys()
                .filter(|n| target.join(n).symlink_metadata().is_ok())
                .cloned()
                .collect();
            Ok(Self {
                summary: Summary {
                    source: path_text(&source)?,
                    target: path_text(&target)?,
                    source_count: src.len(),
                    target_count: dst.len(),
                    unavailable,
                    conflicts,
                },
                source: src,
                target: dst,
                root: root.to_owned(),
            })
        }
        pub fn apply(
            self,
            root: &Path,
            moving: bool,
            choices: &BTreeMap<String, Choice>,
        ) -> io::Result<Vec<String>> {
            self.commit(root, moving, choices, || Ok(()))
        }
        fn commit(
            self,
            root: &Path,
            moving: bool,
            choices: &BTreeMap<String, Choice>,
            before_save: impl FnOnce() -> io::Result<()>,
        ) -> io::Result<Vec<String>> {
            let src = Path::new(&self.summary.source);
            let dst = Path::new(&self.summary.target);
            let _guard = crate::library::publication_guard()?;
            let _folders = if moving && self.summary.unavailable.is_none() {
                Some((
                    crate::library::lock_directory(src)?,
                    crate::library::lock_directory(dst)?,
                ))
            } else {
                None
            };
            if root != self.root || Self::prepare(root, dst)? != self {
                return Err(io::Error::other(
                    "Folder contents changed. Choose the folder again.",
                ));
            }
            if moving && self.summary.unavailable.is_some() {
                return Err(io::Error::other("Source unavailable"));
            }
            let mut staged = vec![];
            if moving {
                let mut reserved: HashSet<_> = self
                    .source
                    .keys()
                    .chain(self.target.keys())
                    .map(|n| n.to_lowercase())
                    .collect();
                for (name, hash) in &self.source {
                    let mut dest = name.clone();
                    let mut original = None;
                    if self.summary.conflicts.contains(name) {
                        match choices
                            .get(name)
                            .ok_or_else(|| io::Error::other("Missing conflict choice"))?
                        {
                            Choice::Keep => continue,
                            Choice::Rename => {
                                for i in 1.. {
                                    dest = format!(
                                        "{}-imported-{i}.js",
                                        name.strip_suffix(".js").unwrap_or(name)
                                    );
                                    validate(&dest)?;
                                    if reserved.insert(dest.to_lowercase())
                                        && !dst.join(&dest).try_exists()?
                                    {
                                        break;
                                    }
                                }
                            }
                            Choice::Replace => {
                                let path = dst.join(name);
                                let old = fingerprint(&path)?;
                                if !self
                                    .target
                                    .iter()
                                    .any(|(n, h)| h == &old && same(&dst.join(n), &path))
                                {
                                    return Err(io::Error::other("Destination changed"));
                                }
                                original = Some(old);
                            }
                        }
                    }
                    let mut temp = NamedTempFile::new_in(dst)?;
                    let source = src.join(name);
                    let mut input = fs::File::open(&source)?;
                    io::copy(&mut input, &mut temp)?;
                    temp.as_file()
                        .set_permissions(input.metadata()?.permissions())?;
                    temp.as_file().sync_all()?;
                    if fingerprint(temp.path())? != *hash {
                        return Err(io::Error::other("Source changed during copy"));
                    }
                    staged.push((name.clone(), dst.join(dest), *hash, original, temp));
                }
            }
            // Older versions do not participate in our directory locks. Staging
            // may take minutes, and Electron can start or add a watcher meanwhile.
            let check_watchers = || -> io::Result<()> {
                if moving {
                    crate::legacy::check(src)?;
                    crate::legacy::check(dst)?;
                }
                Ok(())
            };
            let mut applied = Vec::new();
            let result = profile::update_configuration(root, |cfg| {
                if primary(root, cfg) != src {
                    return Err(io::Error::other("Primary folder changed"));
                }
                let mut watched: Vec<PathBuf> =
                    serde_json::from_value(cfg["watchedFolders"].clone())?;
                watched.retain(|p| !same(p, dst) && !same(p, src));
                if !self.source.is_empty() || self.summary.unavailable.is_some() {
                    watched.push(src.into());
                }
                cfg["watchedFolders"] = json!(watched);
                cfg["scriptsDirectory"] = if same(dst, &root.join("MyScripts")) {
                    Value::Null
                } else {
                    json!(dst)
                };
                check_watchers()?;
                for (name, path, hash, original, temp) in staged {
                    let mut op = Applied {
                        name,
                        path,
                        hash,
                        backup: None,
                        written: false,
                    };
                    if let Some(expected) = original {
                        let backup = NamedTempFile::new_in(dst)?.into_temp_path();
                        fs::rename(&op.path, &backup)?;
                        op.backup = Some(backup);
                        applied.push(op);
                        if fingerprint(applied.last().unwrap().backup.as_ref().unwrap())?
                            != expected
                        {
                            return Err(io::Error::other("Destination changed during copy"));
                        }
                    } else {
                        applied.push(op);
                    }
                    let op = applied.last_mut().unwrap();
                    temp.persist_noclobber(&op.path)?;
                    op.written = true;
                }
                before_save()?;
                check_watchers()
            });
            if let Err(e) = result {
                let mut errors = vec![e.to_string()];
                for op in applied.into_iter().rev() {
                    if let Err(err) = op.rollback() {
                        errors.push(err.to_string());
                    }
                }
                if errors.len() == 1 {
                    return Err(e);
                }
                return Err(io::Error::other(errors.join(" / ")));
            }
            // Only remove originals after durable copies and the profile switch.
            for op in applied {
                op.finish(src);
            }
            let left = match Library(src.into()).list() {
                Ok(rows) => rows,
                Err(_) => return Ok(self.source.into_keys().collect()),
            };
            if left.is_empty() && !self.source.is_empty() {
                profile::update_configuration(root, |cfg| {
                    if primary(root, cfg) == dst {
                        let mut dirs: Vec<PathBuf> =
                            serde_json::from_value(cfg["watchedFolders"].clone())?;
                        dirs.retain(|p| !same(p, src));
                        cfg["watchedFolders"] = json!(dirs);
                    }
                    Ok(())
                })?;
            }
            Ok(left)
        }
    }
    struct Applied {
        name: String,
        path: PathBuf,
        hash: Fingerprint,
        backup: Option<TempPath>,
        written: bool,
    }
    impl Applied {
        fn rollback(self) -> io::Result<()> {
            if self.written && fingerprint(&self.path).is_ok_and(|v| v == self.hash) {
                let _ = fs::remove_file(&self.path);
            }
            if let Some(backup) = self.backup
                && let Err(e) = backup.persist_noclobber(&self.path)
            {
                let path = e.path.keep().map_err(|e| e.error)?;
                return Err(io::Error::other(format!(
                    "Recover original from {}",
                    path.display()
                )));
            }
            if self.written
                && self.path.exists()
                && fingerprint(&self.path).is_ok_and(|v| v == self.hash)
            {
                return Err(io::Error::other(format!("Check {}", self.path.display())));
            }
            Ok(())
        }
        fn finish(self, src: &Path) {
            let original = src.join(self.name);
            if [&original, &self.path]
                .iter()
                .all(|p| fingerprint(p).is_ok_and(|v| v == self.hash))
            {
                let _ = fs::remove_file(original);
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use tempfile::{TempDir, tempdir};
        fn setup() -> (TempDir, PathBuf, PathBuf) {
            let dir = tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let src = root.join("MyScripts");
            let dst = root.join("other");
            fs::create_dir(&src).unwrap();
            fs::create_dir(&dst).unwrap();
            fs::write(src.join("one.js"), "new").unwrap();
            fs::write(src.join("two.js"), "other").unwrap();
            fs::write(dst.join("one.js"), "old").unwrap();
            (dir, src, dst)
        }
        #[test]
        fn all_choices_and_partial_move() {
            let (dir, src, dst) = setup();
            let root = dir.path();
            crate::watched::native::add(root, &dst).unwrap();
            fs::write(src.join("one-imported-1.js"), "reserved").unwrap();
            fs::write(dst.join("two.js"), "keep").unwrap();
            fs::write(src.join("three.js"), "new").unwrap();
            fs::write(dst.join("three.js"), "replace").unwrap();
            let plan = Plan::prepare(root, &dst).unwrap();
            assert_eq!(plan.summary.conflicts.len(), 3);
            let choices = BTreeMap::from([
                ("one.js".into(), Choice::Rename),
                ("two.js".into(), Choice::Keep),
                ("three.js".into(), Choice::Replace),
            ]);
            assert_eq!(plan.apply(root, true, &choices).unwrap(), ["two.js"]);
            for (name, data) in [
                ("one.js", "old"),
                ("one-imported-1.js", "reserved"),
                ("one-imported-2.js", "new"),
                ("two.js", "keep"),
                ("three.js", "new"),
            ] {
                assert_eq!(fs::read_to_string(dst.join(name)).unwrap(), data);
            }
            let config = profile::configuration(root).unwrap();
            assert_eq!(config["watchedFolders"], json!([root.join("MyScripts")]));
            assert_eq!(primary(root, &config), dst);
            assert!(src.join("two.js").exists());
            Plan::prepare(root, &src)
                .unwrap()
                .apply(root, false, &BTreeMap::new())
                .unwrap();
            let config = profile::configuration(root).unwrap();
            assert!(config["scriptsDirectory"].is_null());
            assert_eq!(config["watchedFolders"], json!([dst]));
        }
        #[test]
        fn failed_commit_restores_destination() {
            let (dir, src, dst) = setup();
            let root = dir.path();
            let choices = BTreeMap::from([("one.js".into(), Choice::Replace)]);
            let result = Plan::prepare(root, &dst)
                .unwrap()
                .commit(root, true, &choices, || {
                    assert_eq!(fs::read_to_string(dst.join("one.js"))?, "new");
                    assert!(dst.join("two.js").exists());
                    Err(io::Error::other("simulated failure"))
                });
            assert!(result.is_err());
            assert_eq!(fs::read_to_string(dst.join("one.js")).unwrap(), "old");
            assert_eq!(fs::read_dir(dst).unwrap().count(), 1);
            assert_eq!(fs::read_dir(src).unwrap().count(), 2);
            assert!(!root.join("config.json").exists());
        }
        #[test]
        fn busy_source_or_target_preserves_both_directories() {
            let (dir, src, dst) = setup();
            let root = dir.path();
            let choices = BTreeMap::from([("one.js".into(), Choice::Replace)]);
            let plan = Plan::prepare(root, &dst).unwrap();
            for path in [&src, &dst] {
                let _lock = crate::library::lock_directory(path).unwrap();
                let result = Plan::prepare(root, &dst)
                    .unwrap()
                    .apply(root, true, &choices);
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
                assert_eq!(Plan::prepare(root, &dst).unwrap(), plan);
                assert!(!root.join("config.json").exists());
            }
            plan.apply(root, true, &choices).unwrap();
        }
        #[test]
        fn legacy_watcher_appears_before_profile_switch() {
            const CHILD: &str = "ASM_TEST_RELOCATION_WATCHER";
            if let Some(path) = std::env::var_os(CHILD) {
                let legacy = PathBuf::from(path);
                crate::legacy::register(vec![legacy.clone()]).unwrap();
                let (dir, src, dst) = setup();
                let root = dir.path();
                let choices = BTreeMap::from([("one.js".into(), Choice::Replace)]);
                let plan = Plan::prepare(root, &dst).unwrap();
                let result =
                    Plan::prepare(root, &dst)
                        .unwrap()
                        .commit(root, true, &choices, || {
                            assert_eq!(fs::read(dst.join("one.js"))?, b"new");
                            // Electron adds the destination to its watched folders mid-move.
                            profile::atomic_json(
                                &legacy.join("config.json"),
                                &json!({"watchedFolders":[dst]}),
                            )
                        });
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
                assert_eq!(Plan::prepare(root, &dst).unwrap(), plan);
                assert!(!root.join("config.json").exists());
                assert_eq!(fs::read_dir(src).unwrap().count(), 2);
                assert_eq!(fs::read_dir(dst).unwrap().count(), 1);
                return;
            }
            let legacy = tempdir().unwrap();
            let root = legacy.path();
            profile::atomic_json(&root.join("config.json"), &json!({})).unwrap();
            let session = root.join("Session Storage");
            fs::create_dir(&session).unwrap();
            let lock = fs::File::create(session.join("LOCK")).unwrap();
            #[cfg(unix)]
            rustix::fs::fcntl_lock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive)
                .unwrap();
            #[cfg(windows)]
            lock.try_lock().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "relocation::native::tests::legacy_watcher_appears_before_profile_switch",
                ])
                .env(CHILD, root)
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}",
                String::from_utf8_lossy(&child.stdout)
            );
            assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        }

        #[test]
        fn stale_plan_and_edit_during_copy() {
            let (dir, src, dst) = setup();
            let root = dir.path();
            let choices = BTreeMap::from([("one.js".into(), Choice::Replace)]);
            let plan = Plan::prepare(root, &dst).unwrap();
            fs::write(dst.join("one.js"), "mod").unwrap();
            assert!(plan.apply(root, true, &choices).is_err());
            let left = Plan::prepare(root, &dst)
                .unwrap()
                .commit(root, true, &choices, || {
                    fs::write(src.join("one.js"), "edited")
                })
                .unwrap();
            assert_eq!(left, ["one.js"]);
            assert_eq!(fs::read_to_string(src.join("one.js")).unwrap(), "edited");
        }
        #[test]
        fn offline_can_only_switch() {
            let (dir, src, dst) = setup();
            let root = dir.path();
            fs::rename(&src, root.join("offline")).unwrap();
            let plan = Plan::prepare(root, &dst).unwrap();
            assert!(plan.summary.unavailable.is_some());
            assert!(plan.apply(root, true, &BTreeMap::new()).is_err());
            Plan::prepare(root, &dst)
                .unwrap()
                .apply(root, false, &BTreeMap::new())
                .unwrap();
            assert!(!src.exists());
        }
        #[cfg(unix)]
        #[test]
        #[ignore = "requires ASM_SECOND_VOLUME on a different filesystem"]
        fn cross_volume() {
            use std::os::unix::fs::MetadataExt;
            let (dir, src, _) = setup();
            let dest =
                tempfile::tempdir_in(std::env::var_os("ASM_SECOND_VOLUME").unwrap()).unwrap();
            assert_ne!(
                src.metadata().unwrap().dev(),
                dest.path().metadata().unwrap().dev()
            );
            let left = Plan::prepare(dir.path(), dest.path())
                .unwrap()
                .apply(dir.path(), true, &BTreeMap::new())
                .unwrap();
            assert!(left.is_empty());
            assert_eq!(
                fs::read_to_string(dest.path().join("one.js")).unwrap(),
                "new"
            );
            assert_eq!(
                fs::read_to_string(dest.path().join("two.js")).unwrap(),
                "other"
            );
            assert_eq!(fs::read_dir(src).unwrap().count(), 0);
        }
    }
}
