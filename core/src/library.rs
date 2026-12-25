//! An editor library is rooted at a directory chosen by the native application.
use crate::lock::ExclusiveLock;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub struct Library(pub(crate) PathBuf);

pub fn revision(source: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(source.as_bytes()))
}

// Atomic replacement alone does not serialize the preceding read. Keep other
// in-process edits, renames and trash operations out of the check/publish gap.
pub(crate) fn publication_guard() -> io::Result<std::sync::MutexGuard<'static, ()>> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .map_err(|_| io::Error::other("Library write lock unavailable"))
}

// Keep the handle alive until the last mutation, including backup and rollback.
// Never wait for another process while holding a second directory lock.
pub(crate) fn lock_directory(dir: &Path) -> io::Result<ExclusiveLock> {
    crate::legacy::check(dir)?;
    #[cfg(unix)]
    let file = fs::File::open(dir)?;
    #[cfg(windows)]
    let file = {
        // Windows cannot LockFileEx a directory. Keep a stable per-user lock
        // outside the script library, including across replacement of scripts.
        let key = revision(&dir.canonicalize()?.to_string_lossy().to_lowercase());
        fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(std::env::temp_dir().join(format!("asm-library-{key}.lock")))?
    };
    ExclusiveLock::acquire(
        file,
        "Another Script Manager is changing this folder. Retry when it finishes.",
    )
}

pub(crate) fn validate(file: &str) -> io::Result<()> {
    let stem = file.strip_suffix(".js").unwrap_or("");
    let device = stem
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if stem.trim().is_empty()
        || file.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || file.chars().any(char::is_control)
        || file.len() > 255
        || matches!(device.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        || (device.len() == 4
            && (device.starts_with("LPT") || device.starts_with("COM"))
            && device.as_bytes()[3].is_ascii_digit())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid JavaScript filename",
        ));
    }
    Ok(())
}

impl Library {
    pub fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        Self::existing(root)
    }

    /// Read-only discovery must never recreate a missing external volume.
    pub fn existing(root: &Path) -> io::Result<Self> {
        if !fs::symlink_metadata(root)?.is_dir() {
            return Err(io::Error::other("Expected a script directory"));
        }
        Ok(Self(root.canonicalize()?))
    }

    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut files = vec![];
        for entry in fs::read_dir(&self.0)? {
            let item = entry?;
            if !item.file_type()?.is_file() {
                continue;
            }
            if let Ok(name) = item.file_name().into_string()
                && validate(&name).is_ok()
            {
                files.push(name);
            }
        }
        files.sort_by_cached_key(|s| s.to_lowercase());
        Ok(files)
    }
    // Metadata collected while listing can already be stale. Apply the link
    // policy when opening the file, then check the handle used for the read.
    pub(crate) fn open_script(&self, file: &str) -> io::Result<fs::File> {
        validate(file)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let input = {
            use rustix::fs::{Mode, OFlags, open, openat};
            let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
            let root = open(&self.0, flags | OFlags::DIRECTORY, Mode::empty())?;
            fs::File::from(openat(root, file, flags | OFlags::NONBLOCK, Mode::empty())?)
        };
        #[cfg(windows)]
        let input = {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            let path = self.0.join(file);
            let root = fs::symlink_metadata(&self.0)?;
            if root.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::other("Expected a script directory"));
            }
            let input = fs::File::options()
                .read(true)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)?;
            if input.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::other("Expected a regular script file"));
            }
            input
        };
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        let input = {
            let path = self.0.join(file);
            if !fs::symlink_metadata(&path)?.is_file() {
                return Err(io::Error::other("Expected a regular script file"));
            }
            fs::File::open(path)?
        };
        if !input.metadata()?.is_file() {
            return Err(io::Error::other("Expected a regular script file"));
        }
        Ok(input)
    }

    pub fn script_path(&self, file: &str) -> io::Result<PathBuf> {
        self.open_script(file)?;
        Ok(self.0.join(file))
    }

    pub fn read(&self, file: &str) -> io::Result<String> {
        io::read_to_string(self.open_script(file)?)
    }

    /// Recheck after the remote lookup. Electron may have opened this folder
    /// or the file may have changed since the user confirmed the installation.
    pub fn verify_install(&self, file: &str, expected: &str) -> io::Result<()> {
        crate::legacy::check(&self.0)?;
        if self.read(file)? != expected {
            return Err(io::Error::other("Script changed. Refresh the library."));
        }
        Ok(())
    }

    /// Bind the confirmation prompt to the selected library row. Scan through
    /// a fresh index so that an old cached title cannot authorize a replacement.
    pub fn install_revision(&self, item: &crate::metadata::Script) -> io::Result<String> {
        let source = self.read(&item.file)?;
        let current = crate::index::Index::default().scan(
            self,
            std::slice::from_ref(&item.file),
            item.folder.is_some(),
        )?;
        if current.first() != Some(item)
            || revision(&source) != item.revision
            || crate::metadata::parse(&source, &item.file).name != item.info.name
        {
            return Err(io::Error::other("Script changed. Refresh the library."));
        }
        Ok(item.revision.clone())
    }

    /// The original source is required for replacements. Never recreate a removed script.
    pub fn save(&self, file: &str, code: &str, original: Option<&str>) -> io::Result<()> {
        let _guard = publication_guard()?;
        let _folder = lock_directory(&self.0)?;
        self.save_locked(file, code, original)
    }

    fn save_locked(&self, file: &str, code: &str, original: Option<&str>) -> io::Result<()> {
        validate(file)?;
        let path = self.0.join(file);
        let mut temp = NamedTempFile::new_in(&self.0)?;
        temp.write_all(code.as_bytes())?;
        temp.as_file().sync_all()?;
        // Electron may have started during staging. Check before the final
        // comparison so a slow process scan cannot invalidate that comparison.
        crate::legacy::check(&self.0)?;
        if let Some(expected) = original {
            if self.read(file)? != expected {
                return Err(io::Error::other(
                    "File changed on disk. Reload or save a copy.",
                ));
            }
            temp.as_file()
                .set_permissions(fs::metadata(&path)?.permissions())?;
            temp.persist(path)?;
        } else {
            temp.persist_noclobber(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_files_and_stale_edits_do_not_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save("Grid.js", "one", None).unwrap();
        assert_eq!(
            lib.save("Grid.js", "new", None).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        lib.save("Grid.js", "two", Some("one")).unwrap();
        assert!(lib.save("Grid.js", "three", Some("one")).is_err());
        assert_eq!(lib.read("Grid.js").unwrap(), "two");
        assert_eq!(lib.list().unwrap(), ["Grid.js"]);
        fs::remove_file(d.path().join("Grid.js")).unwrap();
        assert!(lib.save("Grid.js", "four", Some("two")).is_err());
        assert!(lib.list().unwrap().is_empty());
    }
    #[test]
    fn competing_editor_saves_cannot_both_replace_the_same_revision() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        lib.save("Grid.js", "base", None).unwrap();
        let ready = std::sync::Barrier::new(8);
        let winners = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..8)
                .map(|id| {
                    let ready = &ready;
                    let other = Library::existing(dir.path()).unwrap();
                    scope.spawn(move || {
                        ready.wait();
                        let code = format!("edit {id}");
                        other
                            .save("Grid.js", &code, Some("base"))
                            .ok()
                            .map(|_| code)
                    })
                })
                .collect();
            jobs.into_iter()
                .filter_map(|job| job.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(winners, [lib.read("Grid.js").unwrap()]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    #[test]
    fn paths_are_single_script_names() {
        for name in [
            ".js", "../x.js", "a/b.js", "a\\b.js", "C:x.js", "file.txt", "NUL.js", "com1.js",
            "foo\0.js",
        ] {
            assert!(validate(name).is_err(), "{name}");
        }
        assert!(validate("Příklad 東京.js").is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn duplicate_descriptor_cannot_keep_finished_mutation_locked() {
        let dir = tempfile::tempdir().unwrap();
        let guard = lock_directory(dir.path()).unwrap();
        let duplicate = guard.duplicate().unwrap();
        assert!(lock_directory(dir.path()).is_err());
        drop(guard);
        let _next = lock_directory(dir.path()).unwrap();
        drop(duplicate);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn replaced_root_cannot_redirect_reads_or_index_headers() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("library");
        let lib = Library::open(&root).unwrap();
        let other = temp.path().join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("sample.js"), "/**name: Private*/").unwrap();
        fs::remove_dir(&root).unwrap();
        std::os::unix::fs::symlink(&other, &root).unwrap();
        assert!(lib.read("sample.js").is_err());
        assert!(
            crate::index::Index::default()
                .scan(&lib, &["sample.js".into()], false)
                .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn ignore_symbolic_links() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        fs::write(d.path().join("data"), "private").unwrap();
        std::os::unix::fs::symlink("data", d.path().join("alias.js")).unwrap();
        assert!(lib.list().unwrap().is_empty());
        assert!(lib.read("alias.js").is_err());
        assert!(lib.save("alias.js", "x", None).is_err());
        assert!(lib.save("alias.js", "x", Some("private")).is_err());
        assert_eq!(
            fs::read_to_string(d.path().join("data")).unwrap(),
            "private"
        );
    }
}

fn move_exclusive(old: &Path, new: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, old, CWD, new, RenameFlags::NOREPLACE)?;
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        fs::hard_link(old, new)?;
        if let Err(e) = fs::remove_file(old) {
            fs::remove_file(new)?;
            return Err(e);
        }
    }
    Ok(())
}
impl Library {
    fn checked_file(&self, item: &crate::metadata::Script) -> io::Result<PathBuf> {
        let mut index = crate::index::Index::default();
        let current = index.scan(self, std::slice::from_ref(&item.file), false)?;
        if current.first() != Some(item) {
            return Err(io::Error::other(
                "File changed on disk. Reload the library.",
            ));
        }
        Ok(self.0.join(&item.file))
    }

    /// Publish the previous bytes before replacing a reviewed community script.
    /// Both temporary files are created on the library volume.
    pub fn update_with_backup(
        &self,
        item: &crate::metadata::Script,
        original: &str,
        code: &str,
    ) -> io::Result<()> {
        let _guard = publication_guard()?;
        let _folder = lock_directory(&self.0)?;
        self.checked_file(item)?;
        if self.read(&item.file)? != original {
            return Err(io::Error::other("Script changed before update"));
        }
        let mut backup = NamedTempFile::new_in(&self.0)?;
        backup.write_all(original.as_bytes())?;
        backup.as_file().sync_all()?;
        backup.persist(self.0.join(format!("{}.bak", item.file)))?;
        self.save_locked(&item.file, code, Some(original))
    }

    pub fn rename(
        &self,
        profile: &Path,
        item: &crate::metadata::Script,
        input: &str,
    ) -> io::Result<String> {
        use crate::metadata::{renamed_file, stem};
        let next = renamed_file(input).ok_or_else(|| io::Error::other("Invalid filename"))?;
        validate(&next)?;
        let _guard = publication_guard()?;
        let _folder = lock_directory(&self.0)?;
        if item.file == next {
            self.checked_file(item)?;
            return Ok(next);
        }
        let new = self.0.join(&next);
        let old_key = stem(&item.file);
        let new_key = stem(&next);
        let shared = self
            .list()?
            .iter()
            .any(|name| name != &item.file && stem(name) == old_key);
        crate::legacy::check(&self.0)?;
        let old = self.checked_file(item)?;
        move_exclusive(&old, &new)?;
        let update = || -> io::Result<()> {
            if old_key == new_key || !crate::profile::favorites(profile)?.contains(&old_key) {
                return Ok(());
            }
            crate::profile::update_configuration(profile, |config| {
                let mut keys: Vec<String> =
                    serde_json::from_value(config["favoriteScripts"].clone())?;
                if keys.contains(&old_key) {
                    if !shared {
                        keys.retain(|key| key != &old_key);
                    }
                    if !keys.contains(&new_key) {
                        keys.push(new_key);
                    }
                    config["favoriteScripts"] = serde_json::json!(keys);
                }
                Ok(())
            })
        };
        if let Err(error) = update() {
            move_exclusive(&new, &old).map_err(|e| {
                io::Error::other(format!("{error}. Cannot restore original filename: {e}"))
            })?;
            return Err(error);
        }
        Ok(next)
    }

    pub fn remove(
        &self,
        item: &crate::metadata::Script,
        trash: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let _guard = publication_guard()?;
        let _folder = lock_directory(&self.0)?;
        trash(&self.checked_file(item)?)
    }
}

#[cfg(test)]
mod mutation_tests {
    use super::*;
    use crate::{index::Index, metadata::Script, profile};
    fn script(lib: &Library, name: &str) -> Script {
        Index::default()
            .scan(lib, &[name.into()], false)
            .unwrap()
            .remove(0)
    }
    #[test]
    fn other_process_cannot_change_script_or_backup() {
        const CHILD: &str = "ASM_TEST_LOCKED_DIRECTORY";
        if let Some(path) = std::env::var_os(CHILD) {
            let lib = Library::existing(Path::new(&path)).unwrap();
            let item = script(&lib, "Grid.js");
            for result in [
                lib.save("Grid.js", "changed", Some("base")),
                lib.update_with_backup(&item, "base", "updated"),
                lib.rename(&lib.0, &item, "Moved").map(drop),
                lib.remove(&item, |_| panic!("unexpected trash")),
            ] {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
            }
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save("Grid.js", "base", None).unwrap();
        let handle = lock_directory(d.path()).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "library::mutation_tests::other_process_cannot_change_script_or_backup",
            ])
            .env(CHILD, d.path())
            .output()
            .unwrap();
        assert!(child.status.success(), "{:?}", child);
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        assert!(!d.path().join("Grid.js.bak").exists());
        drop(handle);
        lib.save("Grid.js", "changed", Some("base")).unwrap();
    }
    #[test]
    fn backup_failure_and_stale_selection_preserve_original() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let backup = dir.path().join("Grid.js.bak");
        lib.save("Grid.js", "one", None).unwrap();
        let item = script(&lib, "Grid.js");
        fs::create_dir(&backup).unwrap();
        assert!(lib.update_with_backup(&item, "one", "two").is_err());
        assert_eq!(lib.read("Grid.js").unwrap(), "one");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
        fs::remove_dir(&backup).unwrap();
        assert!(lib.update_with_backup(&item, "stale", "two").is_err());
        assert!(!backup.exists());
        lib.update_with_backup(&item, "one", "two").unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "one");
        assert_eq!(lib.read("Grid.js").unwrap(), "two");
        assert!(lib.update_with_backup(&item, "one", "three").is_err());
        assert_eq!(lib.list().unwrap(), ["Grid.js"]);
    }
    #[cfg(unix)]
    #[test]
    fn backup_does_not_follow_links() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        lib.save("Grid.js", "one", None).unwrap();
        let other = dir.path().join("other");
        fs::write(&other, "private").unwrap();
        let backup = dir.path().join("Grid.js.bak");
        std::os::unix::fs::symlink(&other, &backup).unwrap();
        lib.update_with_backup(&script(&lib, "Grid.js"), "one", "two")
            .unwrap();
        assert_eq!(fs::read_to_string(other).unwrap(), "private");
        assert_eq!(fs::read_to_string(backup).unwrap(), "one");
    }
    #[test]
    fn rename_preserves_content_and_favorite() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        lib.save("one.js", "// source", None).unwrap();
        profile::toggle(dir.path(), "one.js").unwrap();
        let item = script(&lib, "one.js");
        let file = lib.rename(dir.path(), &item, "  Grid Tool.JS ").unwrap();
        assert_eq!(file, "grid-tool.js");
        assert_eq!(lib.read(&file).unwrap(), "// source");
        assert_eq!(lib.list().unwrap(), [file]);
        assert_eq!(profile::favorites(dir.path()).unwrap(), ["grid-tool"]);
    }
    #[test]
    fn collision_and_configuration_failure_do_not_lose_files() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        lib.save("one.js", "first", None).unwrap();
        lib.save("two.js", "second", None).unwrap();
        let item = script(&lib, "one.js");
        for bad in ["two", "---", "CON", "../two.js"] {
            assert!(lib.rename(dir.path(), &item, bad).is_err());
        }
        fs::write(dir.path().join("config.json"), "{").unwrap();
        assert!(lib.rename(dir.path(), &item, "renamed").is_err());
        assert_eq!(lib.list().unwrap(), ["one.js", "two.js"]);
        assert_eq!(lib.read("one.js").unwrap(), "first");
        assert_eq!(lib.read("two.js").unwrap(), "second");
    }
    #[test]
    fn stale_file_and_failed_trash_are_preserved() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save("one.js", "old", None).unwrap();
        let old = script(&lib, "one.js");
        lib.save("one.js", "edited", Some("old")).unwrap();
        assert!(lib.remove(&old, |_| panic!("stale file")).is_err());
        assert!(lib.rename(d.path(), &old, "next").is_err());
        let item = script(&lib, "one.js");
        assert!(
            lib.remove(&item, |_| Err(io::Error::other("no trash")))
                .is_err()
        );
        assert_eq!(lib.read("one.js").unwrap(), "edited");
        let backup = d.path().join("recycle");
        lib.remove(&item, |p| fs::rename(p, &backup)).unwrap();
        assert!(lib.list().unwrap().is_empty());
        assert_eq!(fs::read_to_string(backup).unwrap(), "edited");
    }
}
