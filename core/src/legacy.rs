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
    // Electron normalizes invalid or relative script directories to its default.
    let primary = config["scriptsDirectory"]
        .as_str()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| root.join("MyScripts"));
    let watched = config["watchedFolders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let target = dir.canonicalize()?;
    Ok(std::iter::once(primary)
        .chain(watched)
        .any(|p| p == dir || p.canonicalize().is_ok_and(|v| v == target)))
}

// The Electron watcher starts before Chromium opens local storage. Identify
// the packaged binary or the project's local Electron, never all Electron apps.
fn legacy_binary(path: &Path) -> bool {
    let Some(name) = path.file_stem().and_then(|v| v.to_str()) else {
        return false;
    };
    if name.eq_ignore_ascii_case("Script Manager for Affinity")
        || name.eq_ignore_ascii_case("affinity-script-manager")
    {
        return path.parent().is_some_and(|parent| {
            parent.join("resources/app.asar").is_file()
                || (parent.ends_with("Contents/MacOS")
                    && parent.join("../Resources/app.asar").is_file())
        });
    }
    if !name.eq_ignore_ascii_case("electron") {
        return false;
    }
    let Some(dist) = path
        .ancestors()
        .take(6)
        .find(|p| p.ends_with("node_modules/electron/dist"))
    else {
        return false;
    };
    let Some(project) = dist.ancestors().nth(3) else {
        return false;
    };
    crate::profile::read_json(&project.join("package.json")).is_ok_and(|manifest| {
        manifest["name"] == "affinity-script-manager" && manifest["main"] == "main.js"
    })
}

fn starting() -> io::Result<bool> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new().map_err(io::Error::other)?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_exe(UpdateKind::Always),
    );
    Ok(system
        .processes()
        .values()
        .filter_map(|process| process.exe())
        .any(legacy_binary))
}

pub(crate) fn check(dir: &Path) -> io::Result<()> {
    for root in PROFILES.get().into_iter().flatten() {
        let active = running(root)?;
        let overlap = match shared(root, dir) {
            Ok(value) => value,
            // At first launch Electron creates MyScripts before writing config.json.
            Err(e) if !active && e.kind() == io::ErrorKind::NotFound => {
                crate::relocation::native::same(&root.join("MyScripts"), dir)
            }
            // A partial config can hide a custom watched directory. Wait for the
            // older application to finish writing it before deciding it is safe.
            Err(_) => true,
        };
        if overlap && (active || starting()?) {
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
    fn distinguish_electron_apps_and_tauri() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dev = root.join("node_modules/electron/dist/Electron.app/Contents/MacOS/Electron");
        let manifest = root.join("package.json");
        fs::write(&manifest, r#"{"name":"other","main":"main.js"}"#).unwrap();
        assert!(!legacy_binary(&dev));
        fs::write(
            &manifest,
            r#"{"name":"affinity-script-manager","main":"main.js"}"#,
        )
        .unwrap();
        assert!(legacy_binary(&dev));
        assert!(legacy_binary(
            &root.join("node_modules/electron/dist/electron.exe")
        ));
        let binary = root.join("Script Manager for Affinity.exe");
        assert!(!legacy_binary(&binary));
        fs::create_dir(root.join("resources")).unwrap();
        fs::write(root.join("resources/app.asar"), "").unwrap();
        assert!(legacy_binary(&binary));
        assert!(!legacy_binary(&root.join("Notion.exe")));
    }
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
    fn startup_before_storage_lock_protects_default_library() {
        const CHILD: &str = "ASM_TEST_LEGACY_STARTUP";
        if let Some(path) = std::env::var_os(CHILD) {
            let root = PathBuf::from(path);
            register(vec![root.clone()]).unwrap();
            let config = root.join("config.json");
            let scripts = root.join("MyScripts");
            let other = root.join("other");
            assert!(starting().unwrap());
            assert!(!running(&root).unwrap());
            for data in [None, Some(r#"{"scriptsDirectory":"relative"}"#), Some("{")] {
                if let Some(json) = data {
                    fs::write(&config, json).unwrap();
                }
                assert_eq!(
                    check(&scripts).unwrap_err().kind(),
                    io::ErrorKind::WouldBlock,
                    "configuration: {data:?}"
                );
                if data == Some("{") {
                    assert_eq!(check(&other).unwrap_err().kind(), io::ErrorKind::WouldBlock);
                } else {
                    check(&other).unwrap();
                }
            }
            crate::profile::atomic_json(&config, &serde_json::json!({"scriptsDirectory": other}))
                .unwrap();
            check(&scripts).unwrap();
            assert_eq!(check(&other).unwrap_err().kind(), io::ErrorKind::WouldBlock);
            return;
        }

        // Exercise process discovery without opening Electron or any user profile.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for dir in ["resources", "MyScripts", "other"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        fs::write(root.join("resources/app.asar"), "").unwrap();
        let binary = root.join(format!(
            "Script Manager for Affinity{}",
            std::env::consts::EXE_SUFFIX
        ));
        fs::copy(std::env::current_exe().unwrap(), &binary).unwrap();
        let child = std::process::Command::new(binary)
            .args([
                "--exact",
                "legacy::tests::startup_before_storage_lock_protects_default_library",
            ])
            .env(CHILD, root)
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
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
                lib.verify_install("sample.js", "before")
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::WouldBlock
            );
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
