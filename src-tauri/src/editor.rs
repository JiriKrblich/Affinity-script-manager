// Only the native file chooser can set an executable. IPC accepts no command line.
use asm_core::{ipc::CommandError, library::Library, profile};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};
use tauri::AppHandle;

fn selected(root: &Path) -> io::Result<Option<PathBuf>> {
    match profile::read_json(&root.join("code-editor.json")) {
        Ok(value) => Ok(serde_json::from_value(value)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn validate(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let valid = path.is_dir()
        && path.extension().is_some_and(|ext| ext == "app")
        && path.join("Contents/Info.plist").is_file();
    #[cfg(windows)]
    let valid = path.is_file()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
    #[cfg(target_os = "linux")]
    let valid = {
        use std::os::unix::fs::PermissionsExt;
        path.is_file() && path.metadata()?.permissions().mode() & 0o111 != 0
    };
    if !path.is_absolute() || !valid {
        return Err(io::Error::other(format!(
            "Invalid editor application: {}",
            path.display()
        )));
    }
    Ok(())
}

#[tauri::command]
pub async fn code_editor(app: AppHandle, action: String) -> Result<Option<String>, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let config = root.join("code-editor.json");
    match action.as_str() {
        "choose" => {
            let dialog = rfd::AsyncFileDialog::new();
            #[cfg(target_os = "macos")]
            let dialog = dialog
                .set_directory("/Applications")
                .add_filter("Applications", &["app"]);
            #[cfg(windows)]
            let dialog = dialog.add_filter("Applications", &["exe"]);
            #[cfg(target_os = "linux")]
            let dialog = dialog.set_directory("/usr/bin");
            if let Some(file) = dialog.pick_file().await {
                validate(file.path())?;
                profile::atomic_json(&config, &file.path())?;
            }
        }
        "builtin" => profile::atomic_json(&config, &None::<PathBuf>)?,
        "get" => (),
        _ => return Err(CommandError::InvalidInput("Invalid editor action".into())),
    }
    Ok(selected(&root)?.map(|v| v.display().to_string()))
}

fn launch(editor: &Path, script: &Path) -> io::Result<()> {
    validate(editor)?;
    #[cfg(target_os = "macos")]
    {
        if !Command::new("/usr/bin/open")
            .arg("-a")
            .arg(editor)
            .arg(script)
            .status()?
            .success()
        {
            return Err(io::Error::other(editor.display().to_string()));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut child = Command::new(editor).arg(script).spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn edit_local(app: AppHandle, file: String) -> Result<(), CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let dir = crate::profiles::library_path(&app).map_err(CommandError::Profile)?;
    tauri::async_runtime::spawn_blocking(move || -> io::Result<()> {
        let editor = selected(&root)?.ok_or_else(|| io::Error::other("No editor selected"))?;
        let path = Library::existing(&dir)?.script_path(&file)?;
        launch(&editor, &path)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?
    .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_defaults_to_builtin_and_can_be_reset() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("code-editor.json");
        assert_eq!(selected(root.path()).unwrap(), None);
        let path = root.path().join("My Editor.app");
        profile::atomic_json(&file, &path).unwrap();
        assert_eq!(selected(root.path()).unwrap(), Some(path.clone()));
        profile::atomic_json(&file, &None::<PathBuf>).unwrap();
        assert_eq!(selected(root.path()).unwrap(), None);
        assert!(validate(&path).is_err());
    }

    #[test]
    fn edit_only_existing_regular_library_scripts() {
        let root = tempfile::tempdir().unwrap();
        let library = Library::existing(root.path()).unwrap();
        let name = "Příklad 1.js";
        std::fs::write(root.path().join(name), "").unwrap();
        assert_eq!(
            library.script_path(name).unwrap(),
            root.path().canonicalize().unwrap().join(name)
        );
        assert!(library.script_path("../outside.js").is_err());
        assert!(library.script_path("missing.js").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(name, root.path().join("link.js")).unwrap();
            assert!(library.script_path("link.js").is_err());
        }
    }
}
