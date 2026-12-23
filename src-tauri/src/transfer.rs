//! A webview can request a library name, never an arbitrary export path.
use asm_affinity::Bridge;
use asm_core::{
    ipc::CommandError,
    library::Library,
    metadata::{self, Metadata},
};
use std::{io, path::Path};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn remote_metadata(
    panels: State<'_, crate::jobs::Panels>,
    ticket: u32,
    bridge: State<'_, Bridge>,
    title: String,
) -> Result<Metadata, CommandError> {
    let source = panels
        .metadata
        .run(ticket, bridge.read(&title))
        .await
        .map_err(CommandError::Affinity)?;
    Ok(metadata::parse(&source, &title))
}

fn save_new(root: &Path, name: &str, source: &str) -> io::Result<Option<String>> {
    let stem = metadata::stem(name.trim());
    if stem.is_empty() || source.trim().is_empty() {
        return Err(io::Error::other("Empty script or filename"));
    }
    let file = format!("{stem}.js");
    match Library::existing(root)?.save(&file, source, None) {
        Ok(()) => Ok(Some(file)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn download_script(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    title: String,
    name: String,
) -> Result<Option<String>, CommandError> {
    let root = crate::profiles::library_path(&app).map_err(CommandError::Profile)?;
    let source = bridge.read(&title).await.map_err(CommandError::Affinity)?;
    if root != crate::profiles::library_path(&app).map_err(CommandError::Profile)? {
        return Err(CommandError::Profile("Script library changed".into()));
    }
    tauri::async_runtime::spawn_blocking(move || save_new(&root, &name, &source))
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))?
        .map_err(CommandError::from)
}

struct ExportTarget {
    library: Library,
    file: String,
    original: Option<String>,
}

impl ExportTarget {
    // Capture the destination before reading the source. Never hold a library
    // lock across an MCP request. Library::save compares again under its lock.
    fn prepare(path: &Path) -> io::Result<Self> {
        let append = path.extension().is_none();
        let expanded = path.with_extension("js");
        let path = if append { expanded.as_path() } else { path };
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("Missing directory"))?;
        let file = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| io::Error::other("Invalid filename"))?;
        let library = Library::existing(dir)?;
        let original = match library.read(file) {
            // The native dialog did not authorize replacing an inferred .js path.
            Ok(_) if append => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "Script already exists",
                ));
            }
            Ok(code) => Some(code),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self {
            library,
            file: file.to_owned(),
            original,
        })
    }

    fn save(self, source: &str) -> io::Result<()> {
        self.library
            .save(&self.file, source, self.original.as_deref())
    }
}

fn export_local(root: &Path, file: &str, destination: &Path) -> io::Result<()> {
    // Read after the native dialog closes. An external editor may have
    // updated or removed the script while the user was choosing a path.
    let target = ExportTarget::prepare(destination)?;
    let source = Library::existing(root)?.read(file)?;
    target.save(&source)
}

#[tauri::command]
pub async fn export_script(
    app: AppHandle,
    bridge: State<'_, Bridge>,
    file: String,
    remote: bool,
) -> Result<bool, CommandError> {
    let name = if remote {
        format!("{}.js", metadata::stem(&file))
    } else {
        file.clone()
    };
    let local_root = (!remote)
        .then(|| crate::profiles::library_path(&app))
        .transpose()
        .map_err(CommandError::Profile)?;
    let Some(destination) = rfd::AsyncFileDialog::new()
        .add_filter("JavaScript", &["js"])
        .set_file_name(name)
        .save_file()
        .await
    else {
        return Ok(false);
    };
    let path = destination.path().to_owned();
    let job = if let Some(root) = local_root {
        tauri::async_runtime::spawn_blocking(move || export_local(&root, &file, &path))
    } else {
        let target = tauri::async_runtime::spawn_blocking(move || ExportTarget::prepare(&path))
            .await
            .map_err(|e| CommandError::Worker(e.to_string()))??;
        let source = bridge.read(&file).await.map_err(CommandError::Affinity)?;
        tauri::async_runtime::spawn_blocking(move || target.save(&source))
    };
    job.await
        .map_err(|e| CommandError::Worker(e.to_string()))??;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn export(path: &Path, source: &str) -> io::Result<()> {
        ExportTarget::prepare(path)?.save(source)
    }

    #[test]
    fn pending_export_respects_edits_creations_and_deletions() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Copy.js");
        let pending = ExportTarget::prepare(&path).unwrap();
        fs::write(&path, "first").unwrap();
        assert_eq!(
            pending.save("remote").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), b"first");

        let pending = ExportTarget::prepare(&path).unwrap();
        fs::write(&path, "later").unwrap();
        assert!(pending.save("remote").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"later");

        let pending = ExportTarget::prepare(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(
            pending.save("remote").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!path.exists());
    }

    #[test]
    fn download_cannot_recreate_a_disconnected_library() {
        let volume = tempfile::tempdir().unwrap();
        let root = volume.path().join("External");
        fs::create_dir(&root).unwrap();
        let detached = volume.path().join("Detached");
        fs::rename(&root, &detached).unwrap();
        assert!(save_new(&root, "Grid", "old()").is_err());
        assert!(!root.exists());
        fs::rename(&detached, &root).unwrap();
        assert!(save_new(&root, "Grid", "new()").unwrap().is_some());
        assert_eq!(fs::read(root.join("grid.js")).unwrap(), b"new()");
    }

    #[test]
    fn local_export_uses_current_bytes_and_leaves_destination_on_read_failure() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let source = root.join("Source.js");
        let target = root.join("Copy.js");
        fs::write(&source, "old").unwrap();
        export_local(root, "Source.js", &target).unwrap();
        let current = "// Příliš\r\n".as_bytes();
        fs::write(&source, current).unwrap();
        export_local(root, "Source.js", &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), current);
        fs::remove_file(source).unwrap();
        assert!(export_local(root, "Source.js", &target).is_err());
        let missing = root.join("offline");
        assert!(export_local(&missing, "Source.js", &target).is_err());
        assert!(!missing.exists());
        assert_eq!(fs::read(target).unwrap(), current);
    }

    #[test]
    fn download_preserves_existing_and_export_preserves_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        let source = "\u{feff}// Příliš\r\nconsole.log(42);\r\n";
        let file = save_new(dir, "Grid Tool.js", source).unwrap().unwrap();
        assert_eq!(file, "grid-tool.js");
        assert!(save_new(dir, "GRID TOOL", "other").unwrap().is_none());
        assert_eq!(fs::read(dir.join(file)).unwrap(), source.as_bytes());
        assert!(save_new(dir, ".js", source).is_err());
        assert!(save_new(dir, "blank", " ").is_err());
        let target = dir.join("Copy.js");
        export(&target, "old").unwrap();
        assert!(export(&dir.join("Copy"), "other").is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "old");
        export(&target, source).unwrap();
        assert_eq!(fs::read(target).unwrap(), source.as_bytes());
        assert!(export(&dir.join("config.json"), source).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn no_symlink_overwrite() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("real.js");
        let link = folder.path().join("link.js");
        fs::write(&target, "original").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(export(&link, "changed").is_err());
        assert!(
            save_new(folder.path(), "link", "changed")
                .unwrap()
                .is_none()
        );
        assert_eq!(fs::read_to_string(target).unwrap(), "original");
    }
    #[tokio::test]
    #[ignore = "requires Affinity with a nonempty library"]
    async fn live_download_and_export() {
        let bridge = Bridge::default();
        let title = bridge.titles().await.unwrap().into_iter().next().unwrap();
        let code = bridge.read(&title).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let file = save_new(root.path(), &title, &code).unwrap().unwrap();
        let saved = Library::open(root.path()).unwrap().read(&file).unwrap();
        assert_eq!(saved, code);
        let dest = tempfile::tempdir().unwrap();
        export(&dest.path().join(&file), &saved).unwrap();
        assert_eq!(fs::read(dest.path().join(file)).unwrap(), code.as_bytes());
    }
}
