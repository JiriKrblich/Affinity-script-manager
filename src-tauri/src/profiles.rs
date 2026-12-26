use asm_core::{
    ipc::CommandError,
    preferences::Preferences,
    profile::{self, Report},
};
use serde::Serialize;
use std::{
    io,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

pub(crate) const SOURCES: [&str; 2] = ["Script Manager for Affinity", "affinity-script-manager"];
const DEFAULT: &str = "Tauri";
const ACTIVE: &str = "active-profile.json";

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}
fn imported(base: &Path, name: &str) -> Result<PathBuf, String> {
    let index = SOURCES
        .iter()
        .position(|v| *v == name)
        .ok_or("Unknown profile")?;
    Ok(base.join(format!("import-{index}")))
}
fn current(base: &Path) -> Result<String, String> {
    match profile::read_json(&base.join(ACTIVE)) {
        Ok(value) => serde_json::from_value(value).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DEFAULT.into()),
        Err(e) => Err(e.to_string()),
    }
}
// The pointer on disk chooses the next launch. Another running instance
// must never redirect this window's editor, watcher or queued requests.
pub struct Session(std::sync::RwLock<Result<String, String>>);

impl Session {
    pub fn open(base: &Path) -> Self {
        Self(std::sync::RwLock::new(current(base)))
    }

    pub fn launch(base: &Path, legacy: &Path) -> Self {
        match auto_import(base, legacy) {
            Ok(()) => Self::open(base),
            Err(error) => Self(std::sync::RwLock::new(Err(error.to_string()))),
        }
    }

    fn name(&self) -> Result<String, String> {
        self.0
            .read()
            .map_err(|_| "Profile selection unavailable")?
            .clone()
    }

    fn directory(&self, base: &Path) -> Result<PathBuf, String> {
        resolve(base, &self.name()?).map(|(path, _)| path)
    }
}

// Prefer an actual library over an empty Electron installation. A configured
// external path still matters when its drive is disconnected at launch.
fn auto_import(base: &Path, legacy: &Path) -> io::Result<()> {
    for file in [ACTIVE, "preferences.json", "config.json"] {
        if base.join(file).try_exists()? {
            return Ok(());
        }
    }
    if profile::has_scripts(&base.join("MyScripts"))? {
        return Ok(());
    }

    let mut settings = None;
    let mut community = None;
    let mut folders = None;
    let mut selected = None;
    for name in SOURCES {
        let source = legacy.join(name);
        let config = profile::configuration(&source)?;
        let primary = asm_core::relocation::native::primary(&source, &config);
        if profile::has_scripts(&primary)? {
            selected = Some(name);
            break;
        }
        if !config["scriptsDirectory"].is_null()
            || config["watchedFolders"]
                .as_array()
                .is_some_and(|dirs| !dirs.is_empty())
        {
            folders.get_or_insert(name);
        }
        // An unused installation can already contain default editor and
        // language settings. Prefer explicit community data over those.
        if config["favoriteScripts"]
            .as_array()
            .is_some_and(|v| !v.is_empty())
            || config["repositories"]
                .as_array()
                .is_some_and(|v| v.len() > 1)
        {
            community.get_or_insert(name);
        }
        if [
            "language",
            "sidebarCollapsed",
            "editorIndentStyle",
            "editorTabSize",
        ]
        .iter()
        .any(|key| !config[*key].is_null())
            || (source.join("config.json").is_file() && source.join("workspace-v1.json").is_file())
        {
            settings.get_or_insert(name);
        }
    }
    if let Some(name) = selected.or(folders).or(community).or(settings) {
        let dest = imported(base, name).map_err(io::Error::other)?;
        profile::migrate(&legacy.join(name), &dest, &locale())?;
        describe(base, name.into()).map_err(io::Error::other)?;
        profile::initialize_json(&base.join(ACTIVE), &name)?;
    }
    Ok(())
}

fn resolve(base: &Path, name: &str) -> Result<(PathBuf, Option<Report>), String> {
    if name == DEFAULT {
        return Ok((base.to_owned(), None));
    }
    let path = imported(base, name)?;
    let marker = profile::imported_profile(&path).map_err(|e| e.to_string())?;
    if marker.source.file_name() != Some(name.as_ref()) {
        return Err("Unexpected imported profile source".into());
    }
    Ok((path, Some(marker.report)))
}
// Terminal commands use the same active profile, without creating files on a dry run.
pub fn terminal(base: &Path) -> Result<(PathBuf, PathBuf), String> {
    let name = current(base)?;
    let root = resolve(base, &name)?.0;
    let library = library_location(&root, name == DEFAULT, false).map_err(|e| e.to_string())?;
    Ok((root, library))
}

pub fn active(app: &AppHandle) -> Result<PathBuf, String> {
    let base = root(app)?;
    app.state::<Session>().directory(&base)
}
pub fn library_path(app: &AppHandle) -> Result<PathBuf, String> {
    let base = root(app)?;
    let name = app.state::<Session>().name()?;
    let (dir, _) = resolve(&base, &name)?;
    resolve_library(&dir, name == DEFAULT).map_err(|e| e.to_string())
}

// Only the app-owned directory may be created. Callers must reopen with
// Library::existing because a drive may disappear during an async operation.
fn resolve_library(dir: &Path, native: bool) -> io::Result<PathBuf> {
    library_location(dir, native, true)
}

fn library_location(dir: &Path, native: bool, create: bool) -> io::Result<PathBuf> {
    let config = match profile::read_json(&dir.join("config.json")) {
        Ok(value) if value.is_object() => value,
        Ok(_) => return Err(io::Error::other("Invalid profile configuration")),
        Err(e) if native && e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let folder = asm_core::relocation::native::primary(dir, &config);
    if config["scriptsDirectory"].is_null() {
        if !create && !folder.try_exists()? {
            return Ok(folder);
        }
        std::fs::create_dir_all(&folder)?;
    } else if !config["scriptsDirectory"].is_string() || !folder.is_absolute() {
        return Err(io::Error::other("Invalid primary scripts directory"));
    }
    if !std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir()) {
        return Err(io::Error::other("Configured script directory is offline"));
    }
    Ok(folder)
}
#[derive(Serialize)]
pub struct Settings {
    preferences: Preferences,
    active: String,
    report: Option<Report>,
    load_error: Option<String>,
}
fn locale() -> String {
    sys_locale::get_locale().unwrap_or_else(|| "en".into())
}
fn describe(base: &Path, name: String) -> Result<Settings, String> {
    let (dir, report) = resolve(base, &name)?;
    profile::configuration(&dir).map_err(|e| e.to_string())?;
    let preferences = profile::preferences(&dir, &locale()).map_err(|e| e.to_string())?;
    Ok(Settings {
        preferences,
        active: name,
        load_error: None,
        report,
    })
}

// Report damaged data without silently activating another library.
impl Session {
    fn startup(&self, base: &Path) -> Settings {
        self.name()
            .and_then(|name| describe(base, name))
            .unwrap_or_else(|error| Settings {
                active: String::new(),
                preferences: Preferences::from_legacy(
                    &serde_json::Value::Null,
                    &serde_json::Value::Null,
                    &locale(),
                    cfg!(target_os = "macos"),
                ),
                report: None,
                load_error: Some(error),
            })
    }
}

#[tauri::command]
pub fn settings(app: AppHandle) -> Result<Settings, CommandError> {
    let base = root(&app).map_err(CommandError::Profile)?;
    Ok(app.state::<Session>().startup(&base))
}
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    expected: String,
    preferences: Preferences,
) -> Result<(), CommandError> {
    let base = root(&app).map_err(CommandError::Profile)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Session>().save(&base, &expected, &preferences)
    })
    .await
    .map_err(|e| CommandError::Worker(e.to_string()))?
    .map_err(CommandError::Profile)
}

impl Session {
    fn save(&self, base: &Path, expected: &str, preferences: &Preferences) -> Result<(), String> {
        let selected = self.0.read().map_err(|_| "Profile selection unavailable")?;
        if selected.as_deref() != Ok(expected) {
            return Err("Active profile changed. Reopen settings.".into());
        }
        profile::save_preferences(&resolve(base, expected)?.0, preferences)
            .map_err(|e| e.to_string())
    }
    // Reproduce profile selections written by earlier previews in isolated tests.
    #[cfg(test)]
    fn switch(&self, base: &Path, legacy: &Path, name: String) -> Result<Settings, String> {
        if name != DEFAULT {
            let dest = imported(base, &name)?;
            let source = legacy.join(&name);
            profile::migrate(&source, &dest, &locale()).map_err(|e| e.to_string())?;
        }
        let settings = describe(base, name)?;
        let mut selected = self
            .0
            .write()
            .map_err(|_| "Profile selection unavailable")?;
        profile::atomic_json(&base.join(ACTIVE), &settings.active).map_err(|e| e.to_string())?;
        *selected = Ok(settings.active.clone());
        Ok(settings)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn first_launch_keeps_community_only_preferences_after_checking_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("legacy");
        let source = legacy.join(SOURCES[1]);
        let packaged = legacy.join(SOURCES[0]);
        fs::create_dir_all(&packaged).unwrap();
        fs::create_dir_all(&source).unwrap();
        fs::write(packaged.join("config.json"), "{}").unwrap();
        let base = tmp.path().join("native");
        assert_eq!(Session::launch(&base, &legacy).name().unwrap(), DEFAULT);
        fs::write(packaged.join("config.json"), r#"{"language":"de"}"#).unwrap();
        let other = tmp.path().join("settings");
        assert_eq!(Session::launch(&other, &legacy).name().unwrap(), SOURCES[0]);
        let original = include_str!("../../core/tests/fixtures/profile.json");
        fs::write(source.join("config.json"), original).unwrap();
        let session = Session::launch(&base, &legacy);
        assert_eq!(session.name().unwrap(), SOURCES[1]);
        let dir = session.directory(&base).unwrap();
        let pref = profile::preferences(&dir, "en").unwrap();
        assert!(pref.collapsed && pref.tabs);
        assert_eq!(pref.language, "cs");
        assert_eq!(pref.tab_size, 4);
        let config = profile::configuration(&dir).unwrap();
        assert_eq!(config["favoriteScripts"], serde_json::json!(["grid"]));
        assert_eq!(
            config["repositories"][1],
            "https://example.invalid/registry.json"
        );
        assert_eq!(
            fs::read_to_string(source.join("config.json")).unwrap(),
            original
        );
        let offline = tmp.path().join("offline");
        profile::atomic_json(
            &packaged.join("config.json"),
            &serde_json::json!({"watchedFolders":[offline]}),
        )
        .unwrap();
        assert_eq!(
            Session::launch(&tmp.path().join("fresh"), &legacy)
                .name()
                .unwrap(),
            SOURCES[0]
        );
        assert_eq!(Session::launch(&base, &legacy).name().unwrap(), SOURCES[1]);
    }

    #[test]
    fn first_launch_prefers_scripts_and_preserves_later_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("native");
        let legacy = tmp.path().join("legacy");
        for name in SOURCES {
            let path = legacy.join(name);
            fs::create_dir_all(path.join("MyScripts")).unwrap();
            fs::write(path.join("config.json"), "{}").unwrap();
        }
        let source = legacy.join(SOURCES[1]).join("MyScripts/test.js");
        fs::write(&source, "old").unwrap();
        let session = Session::launch(&base, &legacy);
        assert_eq!(session.name().unwrap(), SOURCES[1]);
        let file = session.directory(&base).unwrap().join("MyScripts/test.js");
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
        fs::write(&file, "new").unwrap();
        let restarted = Session::launch(&base, &legacy);
        assert_eq!(restarted.name().unwrap(), SOURCES[1]);
        assert_eq!(fs::read_to_string(file).unwrap(), "new");
        assert_eq!(fs::read_to_string(source).unwrap(), "old");
        restarted.switch(&base, &legacy, DEFAULT.into()).unwrap();
        assert_eq!(Session::launch(&base, &legacy).name().unwrap(), DEFAULT);
    }

    #[test]
    fn mixed_electron_favorites_survive_first_launch_and_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("native");
        let legacy = tmp.path().join("legacy");
        let source = legacy.join(SOURCES[0]);
        fs::create_dir_all(&source).unwrap();
        let file = source.join("config.json");
        profile::atomic_json(
            &file,
            &serde_json::json!({
                "favoriteScripts": ["Grid"],
                "favoriteLocalScripts": ["GRID.js", "Local Tools.js"],
                "favoriteCommunityScripts": ["local-tools", "Community.js"]
            }),
        )
        .unwrap();
        let original = fs::read(&file).unwrap();
        for _ in 0..2 {
            let session = Session::launch(&base, &legacy);
            assert_eq!(session.name().unwrap(), SOURCES[0]);
            let dir = session.directory(&base).unwrap();
            let config = profile::read_json(&dir.join("config.json")).unwrap();
            assert_eq!(
                config["favoriteScripts"],
                serde_json::json!(["grid", "local-tools", "community"])
            );
            assert!(config.get("favoriteLocalScripts").is_none());
            assert!(config.get("favoriteCommunityScripts").is_none());
            assert_eq!(
                fs::read(dir.join("config.electron.json")).unwrap(),
                original
            );
            assert_eq!(fs::read(&file).unwrap(), original);
        }
    }

    #[test]
    fn first_launch_links_custom_and_offline_watched_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("native");
        let legacy = tmp.path().join("legacy");
        let source = legacy.join(SOURCES[0]);
        let custom = tmp.path().join("custom");
        let offline = tmp.path().join("offline");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir(&custom).unwrap();
        fs::write(custom.join("test.js"), "linked").unwrap();
        profile::atomic_json(
            &source.join("config.json"),
            &serde_json::json!({
                "scriptsDirectory": custom, "watchedFolders": [offline],
                "editorTabSize": 4
            }),
        )
        .unwrap();
        let session = Session::launch(&base, &legacy);
        let dir = session.directory(&base).unwrap();
        assert_eq!(resolve_library(&dir, false).unwrap(), custom);
        assert!(!dir.join("MyScripts/test.js").exists());
        assert_eq!(
            profile::configuration(&dir).unwrap()["watchedFolders"],
            serde_json::json!([offline])
        );
        assert!(!offline.exists());
        assert_eq!(session.startup(&base).preferences.tab_size, 4);
    }

    #[test]
    fn first_launch_compares_active_libraries_instead_of_unused_default_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("legacy");
        let custom = tmp.path().join("active");
        fs::create_dir(&custom).unwrap();
        for name in SOURCES {
            let dir = legacy.join(name).join("MyScripts");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.parent().unwrap().join("config.json"), "{}").unwrap();
        }
        profile::atomic_json(
            &legacy.join(SOURCES[0]).join("config.json"),
            &serde_json::json!({"scriptsDirectory": custom}),
        )
        .unwrap();
        fs::write(legacy.join(SOURCES[1]).join("MyScripts/dev.js"), "dev").unwrap();
        let active = custom.join("active.js");
        fs::write(&active, "active").unwrap();
        let first = Session::launch(&tmp.path().join("first"), &legacy);
        assert_eq!(first.name().unwrap(), SOURCES[0]);

        fs::remove_file(active).unwrap();
        fs::write(legacy.join(SOURCES[0]).join("MyScripts/stale.js"), "old").unwrap();
        let second = Session::launch(&tmp.path().join("second"), &legacy);
        assert_eq!(second.name().unwrap(), SOURCES[1]);
    }

    #[test]
    fn first_launch_accepts_orphan_scripts_but_keeps_existing_native_data() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("native");
        let legacy = tmp.path().join("legacy");
        let dir = legacy.join(SOURCES[1]).join("MyScripts");
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Session::launch(&base, &legacy).name().unwrap(), DEFAULT);
        fs::write(dir.join("test.js"), "old").unwrap();
        let used = tmp.path().join("existing");
        fs::create_dir_all(used.join("MyScripts")).unwrap();
        fs::write(used.join("MyScripts/keep.js"), "new").unwrap();
        assert_eq!(Session::launch(&used, &legacy).name().unwrap(), DEFAULT);
        assert_eq!(Session::launch(&base, &legacy).name().unwrap(), SOURCES[1]);
        assert!(!dir.parent().unwrap().join("config.json").exists());
    }

    #[test]
    #[ignore = "reads Electron profiles beside ASM_LEGACY_SDK_ROOT into a temporary directory"]
    fn installed_profiles_round_trip_without_starting_electron() {
        let root = PathBuf::from(std::env::var_os("ASM_LEGACY_SDK_ROOT").unwrap());
        let legacy = root.parent().unwrap();
        let sandbox = tempfile::tempdir().unwrap();
        let base = sandbox.path();
        let session = Session::open(base);
        let initial = session.startup(base);
        assert_eq!(initial.active, DEFAULT);
        assert!(root.join("config.json").is_file());

        for name in SOURCES
            .iter()
            .map(|name| name.to_string())
            .filter(|name| legacy.join(name).join("config.json").is_file())
        {
            let name = &name;
            let source = legacy.join(name);
            let original = fs::read(source.join("config.json")).unwrap();
            let config = profile::read_json(&source.join("config.json")).unwrap();
            let settings = session.switch(base, legacy, name.clone()).unwrap();
            let copy = imported(base, name).unwrap();
            assert!(settings.preferences.valid());
            assert_eq!(Session::open(base).startup(base).active, *name);
            assert!(fs::read(copy.join("config.electron.json")).unwrap() == original);
            for folder in ["MyScripts", "docs_versions"] {
                let from = source.join(folder);
                let to = copy.join(folder);
                let mut count = 0;
                if from.exists() {
                    for entry in fs::read_dir(from).unwrap() {
                        let entry = entry.unwrap();
                        assert!(
                            fs::read(entry.path()).unwrap()
                                == fs::read(to.join(entry.file_name())).unwrap()
                        );
                        count += 1;
                    }
                }
                assert_eq!(fs::read_dir(to).unwrap().count(), count);
                println!("{name}: {count} files in {folder}");
            }
            let sdk = "sdk_docs_snapshot.json";
            assert_eq!(source.join(sdk).exists(), copy.join(sdk).exists());
            if source.join(sdk).exists() {
                assert!(fs::read(source.join(sdk)).unwrap() == fs::read(copy.join(sdk)).unwrap());
            }
            if !source.join("workspace-v1.json").exists() {
                assert!(!settings.report.unwrap().has_workspace);
                assert_eq!(
                    settings.preferences,
                    Preferences::from_legacy(
                        &config,
                        &serde_json::Value::Null,
                        &locale(),
                        cfg!(target_os = "macos")
                    )
                );
            }
            let mut changed = settings.preferences;
            changed.glass = !changed.glass;
            profile::save_preferences(&copy, &changed).unwrap();
            assert_eq!(
                session
                    .switch(base, legacy, DEFAULT.into())
                    .unwrap()
                    .preferences,
                initial.preferences
            );
            assert_eq!(
                session
                    .switch(base, legacy, name.clone())
                    .unwrap()
                    .preferences,
                changed
            );
            assert!(fs::read(source.join("config.json")).unwrap() == original);
            assert_eq!(
                session.switch(base, legacy, DEFAULT.into()).unwrap().active,
                DEFAULT
            );
        }
    }

    #[test]
    fn only_default_library_is_created_and_external_drive_can_return() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("native");
        let default = resolve_library(&base, true).unwrap();
        assert_eq!(default, base.join("MyScripts"));
        assert!(default.is_dir());

        let source = temp.path().join(SOURCES[0]);
        let dest = temp.path().join("import-0");
        let external = temp.path().join("volume").join("scripts");
        fs::create_dir(&source).unwrap();
        let conf = serde_json::json!({"scriptsDirectory":external});
        profile::atomic_json(&source.join("config.json"), &conf).unwrap();
        let report = profile::migrate(&source, &dest, "en").unwrap();
        assert_eq!(report.missing_folders, 1);
        assert!(resolve_library(&dest, false).is_err());
        assert!(!external.parent().unwrap().exists());
        fs::create_dir_all(&external).unwrap();
        fs::write(external.join("test.js"), "test").unwrap();
        assert_eq!(resolve_library(&dest, false).unwrap(), external);
        assert_eq!(
            profile::read_json(&source.join("config.json")).unwrap(),
            conf
        );
        let config = dest.join("config.json");
        fs::remove_file(&config).unwrap();
        assert!(resolve_library(&dest, false).is_err());
        assert!(profile::toggle(&dest, "Grid.js").is_err());
        assert!(!config.exists());
    }

    #[test]
    fn invalid_config_never_redirects_writes_to_default() {
        let temp = tempfile::tempdir().unwrap();
        for value in [
            r#"{"scriptsDirectory":42}"#,
            r#"{"scriptsDirectory":"relative"}"#,
            "[]",
            "{",
        ] {
            fs::write(temp.path().join("config.json"), value).unwrap();
            assert!(resolve_library(temp.path(), true).is_err());
            assert!(!temp.path().join("MyScripts").exists());
        }
    }

    #[test]
    fn wrong_source_cannot_receive_settings() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("test-tauri");
        let legacy = d.path().join(".config");
        let source = legacy.join(SOURCES[0]);
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("config.json"), "{}").unwrap();
        let session = Session::open(&base);
        let settings = session.switch(&base, &legacy, SOURCES[0].into()).unwrap();
        let dir = imported(&base, SOURCES[0]).unwrap();
        let marker = dir.join("migration-v1.json");
        let mut data = profile::read_json(&marker).unwrap();
        data["source"] = serde_json::json!(legacy.join(SOURCES[1]));
        profile::atomic_json(&marker, &data).unwrap();
        assert!(
            session
                .save(&base, SOURCES[0], &settings.preferences)
                .is_err()
        );
        assert!(describe(&base, SOURCES[0].into()).is_err());
        assert!(session.switch(&base, &legacy, DEFAULT.into()).is_ok());
    }
    #[test]
    fn damaged_profile_reports_error_without_implicit_writes() {
        for damaged in [
            ACTIVE,
            "migration-v1.json",
            "preferences.json",
            "config.json",
        ] {
            let temp = tempfile::tempdir().unwrap();
            let base = temp.path().join("tauri");
            let legacy = temp.path().join("electron");
            let source = legacy.join(SOURCES[1]);
            fs::create_dir_all(&source).unwrap();
            fs::write(source.join("config.json"), "{}").unwrap();
            let session = Session::open(&base);
            let original = session.switch(&base, &legacy, DEFAULT.into()).unwrap();
            session.switch(&base, &legacy, SOURCES[1].into()).unwrap();
            let imported = imported(&base, SOURCES[1]).unwrap();
            let path = if damaged == ACTIVE {
                base.join(ACTIVE)
            } else {
                imported.join(damaged)
            };
            fs::write(&path, "{").unwrap();
            let session = Session::open(&base);
            let recovery = session.startup(&base);
            assert!(recovery.load_error.is_some());
            assert!(recovery.active.is_empty());
            assert!(
                session
                    .save(&base, &recovery.active, &recovery.preferences)
                    .is_err()
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), "{");
            assert!(session.switch(&base, &legacy, "unknown".into()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "{");
            session.switch(&base, &legacy, DEFAULT.into()).unwrap();
            let recovered = session.startup(&base);
            assert_eq!(recovered.active, DEFAULT);
            assert!(recovered.load_error.is_none());
            assert_eq!(recovered.preferences, original.preferences);
            assert_eq!(
                fs::read_to_string(source.join("config.json")).unwrap(),
                "{}"
            );
            if damaged != ACTIVE {
                assert_eq!(fs::read_to_string(path).unwrap(), "{");
            }
        }
    }

    #[test]
    fn lost_imported_preferences_require_explicit_recovery() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("tauri");
        let legacy = temp.path().join("electron");
        let source = legacy.join(SOURCES[1]);
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("config.json"), "{}").unwrap();
        let session = Session::open(&base);
        let initial = session.switch(&base, &legacy, SOURCES[1].into()).unwrap();
        let path = imported(&base, SOURCES[1])
            .unwrap()
            .join("preferences.json");
        let mut edited = initial.preferences;
        edited.language = "ja".into();
        session.save(&base, SOURCES[1], &edited).unwrap();
        let backup = fs::read(&path).unwrap();

        // A pending save from an existing window must not hide the loss.
        fs::write(&path, "{").unwrap();
        assert!(session.save(&base, SOURCES[1], &edited).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
        fs::remove_file(&path).unwrap();
        assert!(session.save(&base, SOURCES[1], &edited).is_err());
        let recovery = session.startup(&base);
        assert!(recovery.load_error.is_some());
        assert!(recovery.active.is_empty());
        session.switch(&base, &legacy, DEFAULT.into()).unwrap();
        assert!(session.switch(&base, &legacy, SOURCES[1].into()).is_err());
        assert_eq!(current(&base).unwrap(), DEFAULT);
        assert!(!path.exists());

        fs::write(&path, "{").unwrap();
        assert!(session.switch(&base, &legacy, SOURCES[1].into()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
        fs::write(&path, backup).unwrap();
        let restored = session.switch(&base, &legacy, SOURCES[1].into()).unwrap();
        assert_eq!(restored.preferences, edited);
        assert_eq!(
            fs::read_to_string(source.join("config.json")).unwrap(),
            "{}"
        );
    }

    #[test]
    fn published_copy_survives_failed_activation_and_restart() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("native");
        let legacy = temp.path().join("legacy");
        let source = legacy.join(SOURCES[0]);
        fs::create_dir_all(source.join("MyScripts")).unwrap();
        fs::write(source.join("config.json"), "{}").unwrap();
        let file = "MyScripts/Example.js";
        fs::write(source.join(file), "original").unwrap();
        let session = Session::open(&base);
        let original = session.startup(&base).preferences;
        // The copy can be published, but the pointer cannot be renamed.
        fs::create_dir(base.join(ACTIVE)).unwrap();
        assert!(session.switch(&base, &legacy, SOURCES[0].into()).is_err());
        assert_eq!(session.name().unwrap(), DEFAULT);
        assert_eq!(session.startup(&base).preferences, original);
        let copy = imported(&base, SOURCES[0]).unwrap();
        assert_eq!(fs::read_to_string(copy.join(file)).unwrap(), "original");
        fs::remove_dir(base.join(ACTIVE)).unwrap();
        fs::write(source.join(file), "later").unwrap();
        let restarted = Session::open(&base);
        assert_eq!(restarted.name().unwrap(), DEFAULT);
        restarted.switch(&base, &legacy, SOURCES[0].into()).unwrap();
        assert_eq!(restarted.directory(&base).unwrap(), copy);
        assert_eq!(fs::read_to_string(copy.join(file)).unwrap(), "original");
        assert_eq!(fs::read_to_string(source.join(file)).unwrap(), "later");
        assert_eq!(Session::open(&base).name().unwrap(), SOURCES[0]);
    }

    #[test]
    fn second_process_cannot_redirect_an_open_editor() {
        const CHILD: &str = "ASM_TEST_SECOND_PROFILE";
        if let Some(dir) = std::env::var_os(CHILD) {
            let root = PathBuf::from(dir);
            let base = root.join("native");
            let second = Session::open(&base);
            assert_eq!(second.name().unwrap(), DEFAULT);
            second
                .switch(&base, &root.join("legacy"), SOURCES[1].into())
                .unwrap();
            assert_eq!(second.name().unwrap(), SOURCES[1]);
            return;
        }

        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("native");
        let legacy = temp.path().join("legacy");
        let source = legacy.join(SOURCES[1]);
        fs::create_dir_all(source.join("MyScripts")).unwrap();
        fs::write(source.join("config.json"), "{}").unwrap();
        let file = "Same.js";
        fs::write(source.join("MyScripts").join(file), "// original").unwrap();
        let first = Session::open(&base);
        let mut prefs = first.startup(&base).preferences;
        let library = |session: &Session| {
            let dir = session.directory(&base).unwrap();
            asm_core::library::Library::existing(&resolve_library(&dir, dir == base).unwrap())
                .unwrap()
        };
        library(&first).save(file, "// original", None).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "profiles::tests::second_process_cannot_redirect_an_open_editor",
            ])
            .env(CHILD, temp.path())
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        let restarted = Session::open(&base);
        assert_eq!(restarted.name().unwrap(), SOURCES[1]);
        assert_eq!(first.startup(&base).active, DEFAULT);
        library(&first)
            .save(file, "// draft", Some("// original"))
            .unwrap();
        assert_eq!(library(&restarted).read(file).unwrap(), "// original");
        assert_eq!(library(&first).read(file).unwrap(), "// draft");
        prefs.language = "ja".into();
        first.save(&base, DEFAULT, &prefs).unwrap();
        assert_eq!(first.startup(&base).preferences, prefs);
        assert_eq!(current(&base).unwrap(), SOURCES[1]);
        assert!(first.switch(&base, &legacy, "unknown".into()).is_err());
        assert_eq!(first.name().unwrap(), DEFAULT);
        assert_eq!(current(&base).unwrap(), SOURCES[1]);
    }

    #[test]
    fn switch_and_return() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("test-tauri");
        let legacy = d.path().join(".config");
        let source = legacy.join(SOURCES[1]);
        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("config.json"),
            include_str!("../../core/tests/fixtures/profile.json"),
        )
        .unwrap();
        let session = Session::open(&base);
        let imported = session.switch(&base, &legacy, SOURCES[1].into()).unwrap();
        assert_eq!(imported.preferences.language, "cs");
        let mut edited = imported.preferences.clone();
        edited.language = "de".into();
        session.save(&base, SOURCES[1], &edited).unwrap();
        assert_eq!(
            describe(&base, current(&base).unwrap())
                .unwrap()
                .preferences,
            edited
        );
        assert!(session.save(&base, DEFAULT, &edited).is_err());
        assert!(session.switch(&base, &legacy, "../".into()).is_err());
        assert_eq!(current(&base).unwrap(), SOURCES[1]);
        let original = session.switch(&base, &legacy, DEFAULT.into()).unwrap();
        assert!(original.report.is_none());
        assert!(
            session
                .save(&base, SOURCES[1], &imported.preferences)
                .is_err()
        );
        assert_eq!(
            describe(&base, DEFAULT.into()).unwrap().preferences,
            original.preferences
        );
        assert_eq!(
            describe(&base, SOURCES[1].into()).unwrap().preferences,
            edited
        );
        assert_eq!(current(&base).unwrap(), DEFAULT);
        assert!(session.switch(&base, &legacy, SOURCES[1].into()).is_ok());
    }
}
