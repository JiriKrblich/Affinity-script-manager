use asm_core::ipc::CommandError;
use asm_core::{
    import::{Fields, Item, Outcome, Report, native::Batch},
    library::Library,
};
use std::{path::PathBuf, sync::Mutex};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Issues,
    Community,
    Official,
    Mcp,
    Guide,
    Release,
    #[serde(alias = "github")]
    Manager,
    Folder,
}

impl Target {
    fn url(&self) -> Option<&'static str> {
        Some(match self {
            Self::Issues => "https://github.com/JiriKrblich/Affinity-script-manager/issues",
            Self::Community => "https://github.com/JiriKrblich/Affinity-Community-Scripts",
            Self::Official => "https://sdk.affinity.studio/",
            Self::Mcp => "https://github.com/Stolgeth/mcp.af",
            Self::Guide => "https://bolloplayer.github.io/affinity-mcp-setup/",
            Self::Release => {
                "https://github.com/JiriKrblich/Affinity-script-manager/releases/latest"
            }
            Self::Manager => "https://github.com/JiriKrblich/Affinity-script-manager",
            Self::Folder => return None,
        })
    }
}

#[tauri::command]
pub fn open_target(
    app: AppHandle,
    target: Target,
    folder: Option<PathBuf>,
) -> Result<(), CommandError> {
    match target.url() {
        Some(url) => open::that(url),
        None => {
            let directory = match folder {
                Some(folder) => asm_core::watched::native::resolve_folder(
                    &crate::profiles::active(&app).map_err(CommandError::Profile)?,
                    &folder,
                )?,
                None => crate::profiles::library_path(&app).map_err(CommandError::Profile)?,
            };
            open::that(directory)
        }
    }
    .map_err(CommandError::from)
}

#[derive(Default)]
pub struct Imports {
    dropped: Mutex<(u32, Vec<PathBuf>)>,
    current: Mutex<(u64, Option<Batch>)>,
}

impl Imports {
    // Match the asynchronous WebView callback to its own native event.
    // An older notification must never pick up a newer set of paths.
    fn stage_drop(&self, event: &WindowEvent) -> Option<u32> {
        let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event else {
            return None;
        };
        let mut slot = self.dropped.lock().ok()?;
        slot.0 = slot.0.wrapping_add(1);
        slot.1.clone_from(paths);
        Some(slot.0)
    }

    fn take_drop(&self, ticket: u32) -> Result<Vec<PathBuf>, String> {
        let mut slot = self.dropped.lock().map_err(|_| "Drop unavailable")?;
        if ticket != slot.0 {
            return Ok(Vec::new());
        }
        Ok(std::mem::take(&mut slot.1))
    }
}

pub fn drop_event(window: &tauri::Window, event: &WindowEvent) {
    if let Some(ticket) = window.state::<Imports>().stage_drop(event) {
        let _ = window.emit("scripts-dropped", ticket);
    }
}

#[tauri::command]
pub async fn pick_scripts(
    state: State<'_, Imports>,
    dropped: Option<u32>,
) -> Result<Option<(u64, Vec<Item>)>, CommandError> {
    let paths = if let Some(ticket) = dropped {
        state.take_drop(ticket).map_err(CommandError::Import)?
    } else {
        rfd::AsyncFileDialog::new()
            .add_filter("Scripts", &["js", "afscript", "afscripts"])
            .pick_files()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.path().to_owned())
            .collect()
    };
    if paths.is_empty() {
        return Ok(None);
    }
    let batch = tauri::async_runtime::spawn_blocking(move || Batch::read(paths))
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))?
        .map_err(CommandError::Import)?;
    let items = batch.items();
    let mut slot = state
        .current
        .lock()
        .map_err(|_| CommandError::Worker("Import unavailable".into()))?;
    slot.0 += 1;
    slot.1 = Some(batch);
    Ok(Some((slot.0, items)))
}
fn take(state: &Imports, id: u64) -> Result<Batch, String> {
    let mut slot = state.current.lock().map_err(|_| "Import unavailable")?;
    if slot.0 != id {
        return Err("Selection changed".into());
    }
    slot.1.take().ok_or("Selection expired".into())
}
fn restore(state: &Imports, id: u64, batch: Batch) {
    if let Ok(mut slot) = state.current.lock()
        && slot.0 == id
        && slot.1.is_none()
    {
        slot.1 = Some(batch);
    }
}

#[tauri::command]
pub fn close_import(
    state: State<'_, Imports>,
    id: u64,
    editor: Option<usize>,
    fields: Option<Fields>,
) -> Result<Option<(String, String)>, CommandError> {
    let batch = take(&state, id).map_err(CommandError::Import)?;
    let batch = match fields.filter(|_| editor.is_some()) {
        Some(values) => match batch.edited(values) {
            Ok(edited) => edited,
            Err(e) => {
                restore(&state, id, batch);
                return Err(CommandError::Import(e));
            }
        },
        None => batch,
    };
    Ok(editor
        .and_then(|i| batch.draft(i))
        .map(|(name, code)| (name.to_owned(), code.to_owned())))
}
#[tauri::command]
pub async fn save_import(
    app: AppHandle,
    state: State<'_, Imports>,
    id: u64,
    selection: Vec<usize>,
    fields: Option<Fields>,
) -> Result<Vec<Report>, CommandError> {
    let root = crate::profiles::library_path(&app).map_err(CommandError::Profile)?;
    let batch = take(&state, id).map_err(CommandError::Import)?;
    let single = fields.is_some();
    let (original, result) = tauri::async_runtime::spawn_blocking(move || {
        let save = || {
            let lib = Library::existing(&root).map_err(|e| e.to_string())?;
            match fields {
                Some(values) => batch.edited(values)?.save(&lib, &selection),
                None => batch.save(&lib, &selection),
            }
        };
        let result = save();
        (batch, result)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?;
    if single
        && !result
            .as_ref()
            .is_ok_and(|rows| rows.iter().any(|r| matches!(r.outcome, Outcome::Saved)))
    {
        restore(&state, id, original);
    }
    result.map_err(CommandError::Import)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_destinations_can_be_requested() {
        let parse = |name: &str| serde_json::from_value::<Target>(serde_json::json!(name));
        for (name, expected) in [
            ("official", "https://sdk.affinity.studio/"),
            ("mcp", "https://github.com/Stolgeth/mcp.af"),
            ("guide", "https://bolloplayer.github.io/affinity-mcp-setup/"),
            (
                "manager",
                "https://github.com/JiriKrblich/Affinity-script-manager",
            ),
            (
                "github",
                "https://github.com/JiriKrblich/Affinity-script-manager",
            ),
            (
                "issues",
                "https://github.com/JiriKrblich/Affinity-script-manager/issues",
            ),
            (
                "release",
                "https://github.com/JiriKrblich/Affinity-script-manager/releases/latest",
            ),
            (
                "community",
                "https://github.com/JiriKrblich/Affinity-Community-Scripts",
            ),
        ] {
            assert_eq!(parse(name).unwrap().url(), Some(expected));
        }
        assert_eq!(parse("folder").unwrap().url(), None);
        for unknown in [
            "file:///tmp",
            "https://example.com",
            "../folder",
            "github?url=other",
            "",
        ] {
            assert!(parse(unknown).is_err());
        }
    }

    #[test]
    fn native_drop_is_bound_to_its_notification_and_keeps_the_open_batch() {
        let state = Imports::default();
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("Local.js");
        std::fs::write(&raw, "// local").unwrap();
        let collection = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures/collection.afscripts");
        let drop_files = |paths| {
            state
                .stage_drop(&WindowEvent::DragDrop(DragDropEvent::Drop {
                    paths,
                    position: tauri::PhysicalPosition::new(1.0, 2.0),
                }))
                .unwrap()
        };
        assert_eq!(
            state.stage_drop(&WindowEvent::DragDrop(DragDropEvent::Leave)),
            None
        );
        let old = drop_files(vec![raw.clone()]);
        let latest = drop_files(vec![collection, raw.clone()]);
        assert!(state.take_drop(old).unwrap().is_empty());
        let batch = Batch::read(state.take_drop(latest).unwrap()).unwrap();
        assert!(state.take_drop(latest).unwrap().is_empty());
        assert_eq!(batch.items().len(), 3);
        assert_eq!(batch.draft(2).unwrap(), ("Local.js", "// local"));
        *state.current.lock().unwrap() = (1, Some(batch));
        drop_files(vec![raw]);
        assert_eq!(take(&state, 1).unwrap().items()[1].name, "Hello");
    }

    #[test]
    fn mixed_drop_saves_only_the_selection_and_preserves_existing_files_offline() {
        let state = Imports::default();
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(&dir.path().join("library")).unwrap();
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
        let raw = dir.path().join("Local.js");
        std::fs::write(&raw, "// license\r\n// č\r\n").unwrap();
        let paths = [
            raw,
            fixtures.join("single.afscript"),
            fixtures.join("collection.afscripts"),
        ];
        let originals = paths.each_ref().map(|p| std::fs::read(p).unwrap());
        let ticket = state
            .stage_drop(&WindowEvent::DragDrop(DragDropEvent::Drop {
                paths: paths.to_vec(),
                position: tauri::PhysicalPosition::new(1.0, 2.0),
            }))
            .unwrap();
        let batch = Batch::read(state.take_drop(ticket).unwrap()).unwrap();
        let items = batch.items();
        assert_eq!(items.len(), 4);
        assert_eq!(items[1].name, "Příliš žlutý");
        assert_eq!(items[3].name, "Hello");
        assert_eq!(items[1].file, items[2].file);
        let report = batch.save(&lib, &[0, 1, 2]).unwrap();
        assert_eq!(report.len(), 3);
        assert!(matches!(report[0].outcome, Outcome::Saved));
        assert!(matches!(report[1].outcome, Outcome::Saved));
        assert!(matches!(report[2].outcome, Outcome::Exists));
        assert_eq!(lib.read(&items[0].file).unwrap().as_bytes(), originals[0]);
        assert_eq!(lib.read(&items[1].file).unwrap(), batch.draft(1).unwrap().1);
        assert!(!lib.list().unwrap().contains(&items[3].file));
        lib.save(&items[3].file, "// existing", None).unwrap();
        let retry = batch.save(&lib, &[0, 1, 2, 3]).unwrap();
        assert!(
            retry
                .iter()
                .all(|row| matches!(row.outcome, Outcome::Exists))
        );
        assert_eq!(lib.read(&items[3].file).unwrap(), "// existing");
        assert_eq!(
            originals,
            paths.each_ref().map(|p| std::fs::read(p).unwrap())
        );
    }

    #[test]
    fn only_current_selection_can_be_consumed_once() {
        let state = Imports::default();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures/collection.afscripts");
        *state.current.lock().unwrap() = (2, Some(Batch::read(vec![path]).unwrap()));
        assert!(take(&state, 1).is_err());
        let current = take(&state, 2).unwrap();
        assert_eq!(current.items()[1].name, "Hello");
        assert!(take(&state, 2).is_err());
        restore(&state, 2, current);
        let retry = take(&state, 2).unwrap();
        state.current.lock().unwrap().0 = 3;
        restore(&state, 2, retry);
        assert!(take(&state, 3).is_err());
    }
}
