use asm_core::ipc::CommandError;
use asm_core::library::Library;
use asm_core::{index::Index, metadata::Script, profile};
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
};
use tauri::AppHandle;

static LOCAL_INDEX: LazyLock<Mutex<Index>> = LazyLock::new(Mutex::default);
static WATCHED_INDEX: LazyLock<Mutex<Index>> = LazyLock::new(Mutex::default);

pub fn invalidate(names: Option<&HashSet<String>>) -> Result<(), String> {
    for index in [&LOCAL_INDEX, &WATCHED_INDEX] {
        index.lock().map_err(|e| e.to_string())?.invalidate(names);
    }
    Ok(())
}

async fn with_library<T: Send + 'static>(
    app: AppHandle,
    task: impl FnOnce(&Library) -> std::io::Result<T> + Send + 'static,
) -> Result<T, CommandError> {
    let path = crate::profiles::library_path(&app).map_err(CommandError::Profile)?;
    tauri::async_runtime::spawn_blocking(move || {
        Library::existing(&path)
            .and_then(|lib| task(&lib))
            .map_err(CommandError::from)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?
}

#[tauri::command]
pub async fn local_files(app: AppHandle) -> Result<Vec<Script>, CommandError> {
    with_library(app, |lib| {
        LOCAL_INDEX
            .lock()
            .map_err(|_| std::io::Error::other("Index lock failed"))?
            .local_listing(lib)
    })
    .await
}

#[tauri::command]
pub async fn favorites(app: AppHandle) -> Result<Vec<String>, CommandError> {
    profile::favorites(&crate::profiles::active(&app).map_err(CommandError::Profile)?)
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn toggle_favorite(app: AppHandle, name: String) -> Result<Vec<String>, CommandError> {
    profile::toggle(
        &crate::profiles::active(&app).map_err(CommandError::Profile)?,
        &name,
    )
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn local_read(app: AppHandle, file: String) -> Result<String, CommandError> {
    with_library(app, move |library| library.read(&file)).await
}

#[tauri::command]
pub async fn local_save(
    app: AppHandle,
    file: String,
    code: String,
    original: Option<String>,
) -> Result<(), CommandError> {
    with_library(app, move |library| {
        library.save(&file, &code, original.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn watched_folders(
    app: AppHandle,
) -> Result<Vec<asm_core::watched::Folder>, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut index = WATCHED_INDEX
            .lock()
            .map_err(|_| CommandError::Worker("Index lock failed".to_string()))?;
        asm_core::watched::native::scan(&root, &mut index).map_err(CommandError::from)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?
}
#[tauri::command]
pub async fn add_watched_folder(app: AppHandle) -> Result<(), CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    if let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await {
        asm_core::watched::native::add(&root, dir.path()).map_err(CommandError::from)?;
    }
    Ok(())
}
#[tauri::command]
pub async fn remove_watched_folder(app: AppHandle, folder: String) -> Result<(), CommandError> {
    asm_core::watched::native::remove(
        &crate::profiles::active(&app).map_err(CommandError::Profile)?,
        std::path::Path::new(&folder),
    )
    .map_err(CommandError::from)
}

#[tauri::command]
pub async fn library_source(
    app: AppHandle,
    file: String,
    folder: Option<String>,
) -> Result<String, CommandError> {
    if let Some(folder) = folder {
        let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
        let name = file;
        tauri::async_runtime::spawn_blocking(move || {
            asm_core::watched::native::read_script(&root, std::path::Path::new(&folder), &name)
        })
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))?
        .map_err(CommandError::from)
    } else {
        local_read(app, file).await
    }
}

fn install_dir(app: &AppHandle, folder: Option<&str>) -> Result<std::path::PathBuf, CommandError> {
    match folder {
        Some(folder) => asm_core::watched::native::resolve_folder(
            &crate::profiles::active(app).map_err(CommandError::Profile)?,
            std::path::Path::new(folder),
        )
        .map_err(CommandError::from),
        None => crate::profiles::library_path(app).map_err(CommandError::Profile),
    }
}

pub fn verify_install(
    app: &AppHandle,
    folder: Option<&str>,
    expected: &std::path::Path,
    file: &str,
    code: &str,
) -> Result<(), String> {
    let dir = install_dir(app, folder).map_err(CommandError::message)?;
    if dir != expected {
        return Err("Script library changed".into());
    }
    Library::existing(&dir)
        .and_then(|lib| lib.verify_install(file, code))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_revision(app: AppHandle, item: Script) -> Result<String, CommandError> {
    let dir = install_dir(&app, item.folder.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        Library::existing(&dir)
            .and_then(|lib| lib.install_revision(&item))
            .map_err(CommandError::from)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?
}

#[tauri::command]
pub async fn install_script(
    app: AppHandle,
    bridge: tauri::State<'_, asm_affinity::Bridge>,
    file: String,
    folder: Option<String>,
    title: String,
    revision: String,
) -> Result<bool, CommandError> {
    let dir = install_dir(&app, folder.as_deref())?;
    let source = library_source(app.clone(), file.clone(), folder.clone()).await?;
    bridge
        .install_revision(&file, &source, &title, &revision, || {
            verify_install(&app, folder.as_deref(), &dir, &file, &source)
        })
        .await
        .map_err(CommandError::Affinity)
}

#[tauri::command]
pub async fn rename_local(
    app: AppHandle,
    item: Script,
    name: String,
) -> Result<String, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    with_library(app, move |library| library.rename(&root, &item, &name)).await
}
#[tauri::command]
pub async fn trash_local(app: AppHandle, item: Script) -> Result<(), CommandError> {
    with_library(app, move |library| trash_script(library, &item)).await
}

pub fn trash_script(library: &Library, item: &Script) -> std::io::Result<()> {
    library.remove(item, |path| {
        #[cfg(target_os = "macos")]
        let context = {
            use trash::macos::{DeleteMethod, TrashContextExtMacos};
            let mut ctx = trash::TrashContext::new();
            ctx.set_delete_method(DeleteMethod::NsFileManager);
            ctx
        };
        #[cfg(not(target_os = "macos"))]
        let context = trash::TrashContext::new();
        context.delete(path).map_err(std::io::Error::other)
    })
}

#[tauri::command]
pub async fn installed_differs(
    app: AppHandle,
    bridge: tauri::State<'_, asm_affinity::Bridge>,
    file: String,
    folder: Option<String>,
    title: String,
    revision: String,
) -> Result<bool, CommandError> {
    let source = library_source(app, file.clone(), folder).await?;
    if asm_core::library::revision(&source) != revision {
        return Err(CommandError::Storage(
            "Script changed. Refresh the library.".into(),
        ));
    }
    bridge
        .differs(&file, &title, &source)
        .await
        .map_err(CommandError::Affinity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use asm_affinity::Bridge;

    #[tokio::test]
    #[ignore = "requires Affinity MCP and uses a temporary library"]
    async fn edit_save_run_preview_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let file = "test.js";
        use asm_core::review::{Review, check};
        let initial = "console.log('asm-local-stale');";
        let edited = "console.log('asm-local-smoke');";
        let library = Library::open(temp.path()).unwrap();
        library.save(file, initial, None).unwrap();
        let mut index = Index::default();
        let row = index.local_listing(&library).unwrap().remove(0);
        let read = || library.read(&row.file).map_err(|e| e.to_string());
        let source = read().unwrap();
        assert_eq!(source.len(), edited.len());
        library.save(file, edited, Some(&source)).unwrap();
        let Review::Changed(displayed) = check(&source, read()) else {
            panic!("a same-length edit must invalidate the review");
        };
        let Review::Ready(confirmed) = check(&displayed, read()) else {
            panic!("the newly reviewed revision should be ready");
        };
        assert_eq!(confirmed, edited);
        let bridge = Bridge::default();
        let result = bridge.execute(&confirmed).await.unwrap();
        assert_eq!(result.trim(), "asm-local-smoke");
        let preview = bridge.preview().await.unwrap();
        if let Some(image) = preview {
            assert!(image.starts_with("data:image/"));
        }
        drop(library);
        let reopened = Library::open(temp.path()).unwrap();
        assert_eq!(reopened.read(file).unwrap(), edited);
    }
}
