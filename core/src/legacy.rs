//! Older Electron releases automatically publish watched file changes to Affinity.
//! Check their existing Chromium locks without starting or modifying the database.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

static PROFILES: OnceLock<Vec<PathBuf>> = OnceLock::new();

pub fn register(profiles: Vec<PathBuf>) -> io::Result<()> {
    PROFILES
        .set(profiles)
        .map_err(|_| io::Error::other("Legacy profiles already registered"))
}

#[cfg(unix)]
fn in_use(file: &fs::File) -> io::Result<bool> {
    use rustix::process::{Flock, FlockOffsetType, FlockType, fcntl_getlk};
    let probe = Flock {
        start: 0,
        length: 0,
        pid: None,
        typ: FlockType::ReadLock,
        offset_type: FlockOffsetType::Set,
    };
    Ok(fcntl_getlk(file, &probe)?.is_some())
}

#[cfg(windows)]
fn in_use(file: &fs::File) -> io::Result<bool> {
    match file.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(fs::TryLockError::WouldBlock) => Ok(true),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}

fn running(root: &Path) -> io::Result<bool> {
    for name in ["Local Storage/leveldb/LOCK", "Session Storage/LOCK"] {
        let path = root.join(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Ok(meta) if meta.is_file() => (),
            Ok(_) => return Err(io::Error::other("Invalid legacy lock file")),
            Err(e) => return Err(e),
        }
        let file = match fs::File::open(path) {
            Ok(f) => f,
            #[cfg(windows)]
            Err(e) if e.raw_os_error() == Some(32) => return Ok(true),
            Err(e) => return Err(e),
        };
        if in_use(&file)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn shared(root: &Path, dir: &Path) -> io::Result<bool> {
    let config = crate::profile::read_json(&root.join("config.json"))?;
    let primary = crate::relocation::native::primary(root, &config);
    let watched = config["watchedFolders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .map(PathBuf::from);
    let target = dir.canonicalize()?;
    Ok(std::iter::once(primary)
        .chain(watched)
        .any(|p| p == dir || p.canonicalize().is_ok_and(|v| v == target)))
}

pub(crate) fn check(dir: &Path) -> io::Result<()> {
    for root in PROFILES.get().into_iter().flatten() {
        if running(root)? && shared(root, dir)? {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Close the older Script Manager before changing this shared folder. It can automatically install edits in Affinity.",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_lock_files_and_shared_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let lock = root.join("Local Storage/leveldb/LOCK");
        fs::create_dir_all(lock.parent().unwrap()).unwrap();
        fs::write(&lock, "").unwrap();
        assert!(!running(root).unwrap());
        for sub in ["MyScripts", "external", "watched", "other"] {
            fs::create_dir(root.join(sub)).unwrap();
        }
        let config = root.join("config.json");
        fs::write(&config, "{}").unwrap();
        assert!(shared(root, &root.join("MyScripts")).unwrap());
        crate::profile::atomic_json(
            &config,
            &serde_json::json!({
                "scriptsDirectory":root.join("external"), "watchedFolders":[root.join("watched")]
            }),
        )
        .unwrap();
        for sub in ["external", "watched"] {
            assert!(shared(root, &root.join(sub)).unwrap());
        }
        for sub in ["MyScripts", "other"] {
            assert!(!shared(root, &root.join(sub)).unwrap());
        }
    }

    #[test]
    fn concurrent_legacy_writer() {
        const CHILD: &str = "ASM_TEST_LEGACY_LOCK";
        if let Some(path) = std::env::var_os(CHILD) {
            let root = PathBuf::from(path);
            register(vec![root.clone()]).unwrap();
            let lib = crate::library::Library::existing(&root.join("MyScripts")).unwrap();
            assert_eq!(lib.read("sample.js").unwrap(), "before");
            assert_eq!(
                lib.save("sample.js", "after", Some("before"))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::WouldBlock
            );
            check(&root.join("watched")).unwrap_err();
            check(&root).unwrap();
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let path = root.join("Local Storage/leveldb/LOCK");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::create_dir(root.join("MyScripts")).unwrap();
        fs::create_dir(root.join("watched")).unwrap();
        fs::write(root.join("MyScripts/sample.js"), "before").unwrap();
        crate::profile::atomic_json(
            &root.join("config.json"),
            &serde_json::json!({
                "watchedFolders":[root.join("watched")]
            }),
        )
        .unwrap();
        let lock = fs::File::create(&path).unwrap();
        #[cfg(unix)]
        rustix::fs::fcntl_lock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive)
            .unwrap();
        #[cfg(windows)]
        lock.try_lock().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "legacy::tests::concurrent_legacy_writer"])
            .env(CHILD, root)
            .output()
            .unwrap();
        assert!(child.status.success(), "{:?}", child);
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        drop(lock);
        assert!(!running(root).unwrap());
        assert_eq!(
            fs::read_to_string(root.join("MyScripts/sample.js")).unwrap(),
            "before"
        );
    }
}
