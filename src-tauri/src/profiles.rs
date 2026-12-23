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
pub fn active(app: &AppHandle) -> Result<PathBuf, String> {
    let base = root(app)?;
    resolve(&base, &current(&base)?).map(|(path, _)| path)
}
pub fn library_path(app: &AppHandle) -> Result<PathBuf, String> {
    let base = root(app)?;
    let name = current(&base)?;
    let (dir, _) = resolve(&base, &name)?;
    resolve_library(&dir, name == DEFAULT).map_err(|e| e.to_string())
}

// Only the app-owned directory may be created. Callers must reopen with
// Library::existing because a drive may disappear during an async operation.
fn resolve_library(dir: &Path, native: bool) -> io::Result<PathBuf> {
    let config = match profile::read_json(&dir.join("config.json")) {
        Ok(value) if value.is_object() => value,
        Ok(_) => return Err(io::Error::other("Invalid profile configuration")),
        Err(e) if native && e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let folder = asm_core::relocation::native::primary(dir, &config);
    if config["scriptsDirectory"].is_null() {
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
    profiles: Vec<String>,
    report: Option<Report>,
    load_error: Option<String>,
}
fn locale() -> String {
    sys_locale::get_locale().unwrap_or_else(|| "en".into())
}
fn choices(base: &Path, legacy: &Path) -> Vec<String> {
    let mut profiles = vec![DEFAULT.to_owned()];
    for source in SOURCES {
        if imported(base, source).is_ok_and(|dir| dir.join("migration-v1.json").is_file())
            || legacy.join(source).join("config.json").is_file()
        {
            profiles.push(source.into());
        }
    }
    profiles
}

fn describe(base: &Path, legacy: &Path, name: String) -> Result<Settings, String> {
    let (dir, report) = resolve(base, &name)?;
    profile::configuration(&dir).map_err(|e| e.to_string())?;
    let preferences = profile::preferences(&dir, &locale()).map_err(|e| e.to_string())?;
    Ok(Settings {
        preferences,
        active: name,
        profiles: choices(base, legacy),
        load_error: None,
        report,
    })
}

// Keep profile selection available even if the pointer, import marker or
// preferences cannot be decoded. Never silently activate another library.
fn startup(base: &Path, legacy: &Path) -> Settings {
    current(base)
        .and_then(|name| describe(base, legacy, name))
        .unwrap_or_else(|error| Settings {
            active: String::new(),
            preferences: Preferences::from_legacy(
                &serde_json::Value::Null,
                &serde_json::Value::Null,
                &locale(),
                cfg!(target_os = "macos"),
            ),
            report: None,
            profiles: choices(base, legacy),
            load_error: Some(error),
        })
}

#[tauri::command]
pub fn settings(app: AppHandle) -> Result<Settings, CommandError> {
    let base = root(&app).map_err(CommandError::Profile)?;
    let legacy = app
        .path()
        .config_dir()
        .map_err(|e| CommandError::Profile(e.to_string()))?;
    Ok(startup(&base, &legacy))
}
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    expected: String,
    preferences: Preferences,
) -> Result<(), CommandError> {
    let base = root(&app).map_err(CommandError::Profile)?;
    tauri::async_runtime::spawn_blocking(move || save(&base, &expected, &preferences))
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))?
        .map_err(CommandError::Profile)
}

fn save(base: &Path, expected: &str, preferences: &Preferences) -> Result<(), String> {
    if current(base)? != expected {
        return Err("Active profile changed. Reopen settings.".into());
    }
    profile::save_preferences(&resolve(base, expected)?.0, preferences).map_err(|e| e.to_string())
}
fn switch(base: &Path, legacy: &Path, name: String) -> Result<Settings, String> {
    if name != DEFAULT {
        let dest = imported(base, &name)?;
        let source = legacy.join(&name);
        profile::migrate(&source, &dest, &locale()).map_err(|e| e.to_string())?;
    }
    let settings = describe(base, legacy, name)?;
    profile::atomic_json(&base.join(ACTIVE), &settings.active).map_err(|e| e.to_string())?;
    Ok(settings)
}
#[tauri::command]
pub async fn switch_profile(app: AppHandle, name: String) -> Result<Settings, CommandError> {
    let base = root(&app).map_err(CommandError::Profile)?;
    let legacy = app
        .path()
        .config_dir()
        .map_err(|e| CommandError::Profile(e.to_string()))?;
    tauri::async_runtime::spawn_blocking(move || switch(&base, &legacy, name))
        .await
        .map_err(|e| CommandError::Worker(e.to_string()))?
        .map_err(CommandError::Profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    #[ignore = "reads Electron profiles beside ASM_LEGACY_SDK_ROOT into a temporary directory"]
    fn installed_profiles_round_trip_without_starting_electron() {
        let root = PathBuf::from(std::env::var_os("ASM_LEGACY_SDK_ROOT").unwrap());
        let legacy = root.parent().unwrap();
        let sandbox = tempfile::tempdir().unwrap();
        let base = sandbox.path();
        let initial = startup(base, legacy);
        assert_eq!(initial.active, DEFAULT);
        assert!(initial.profiles.len() > 1);

        for name in initial.profiles.iter().filter(|name| *name != DEFAULT) {
            let source = legacy.join(name);
            let original = fs::read(source.join("config.json")).unwrap();
            let config = profile::read_json(&source.join("config.json")).unwrap();
            let settings = switch(base, legacy, name.clone()).unwrap();
            let copy = imported(base, name).unwrap();
            assert!(settings.preferences.valid());
            assert_eq!(startup(base, legacy).active, *name);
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
                switch(base, legacy, DEFAULT.into()).unwrap().preferences,
                initial.preferences
            );
            assert_eq!(
                switch(base, legacy, name.clone()).unwrap().preferences,
                changed
            );
            assert!(fs::read(source.join("config.json")).unwrap() == original);
            assert_eq!(
                switch(base, legacy, DEFAULT.into()).unwrap().active,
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
        let settings = switch(&base, &legacy, SOURCES[0].into()).unwrap();
        let dir = imported(&base, SOURCES[0]).unwrap();
        let marker = dir.join("migration-v1.json");
        let mut data = profile::read_json(&marker).unwrap();
        data["source"] = serde_json::json!(legacy.join(SOURCES[1]));
        profile::atomic_json(&marker, &data).unwrap();
        assert!(save(&base, SOURCES[0], &settings.preferences).is_err());
        assert!(describe(&base, &legacy, SOURCES[0].into()).is_err());
        assert!(switch(&base, &legacy, DEFAULT.into()).is_ok());
    }
    #[test]
    fn damaged_profile_keeps_switcher_available_without_implicit_writes() {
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
            let original = switch(&base, &legacy, DEFAULT.into()).unwrap();
            switch(&base, &legacy, SOURCES[1].into()).unwrap();
            let imported = imported(&base, SOURCES[1]).unwrap();
            let path = if damaged == ACTIVE {
                base.join(ACTIVE)
            } else {
                imported.join(damaged)
            };
            fs::write(&path, "{").unwrap();
            let recovery = startup(&base, &legacy);
            assert!(recovery.load_error.is_some());
            assert!(recovery.active.is_empty());
            assert_eq!(recovery.profiles, [DEFAULT, SOURCES[1]]);
            assert!(save(&base, &recovery.active, &recovery.preferences).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "{");
            assert!(switch(&base, &legacy, "unknown".into()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "{");
            switch(&base, &legacy, DEFAULT.into()).unwrap();
            let recovered = startup(&base, &legacy);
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
        let initial = switch(&base, &legacy, SOURCES[1].into()).unwrap();
        let path = imported(&base, SOURCES[1])
            .unwrap()
            .join("preferences.json");
        let mut edited = initial.preferences;
        edited.language = "ja".into();
        save(&base, SOURCES[1], &edited).unwrap();
        let backup = fs::read(&path).unwrap();

        // A pending save from an existing window must not hide the loss.
        fs::write(&path, "{").unwrap();
        assert!(save(&base, SOURCES[1], &edited).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
        fs::remove_file(&path).unwrap();
        assert!(save(&base, SOURCES[1], &edited).is_err());
        let recovery = startup(&base, &legacy);
        assert!(recovery.load_error.is_some());
        assert!(recovery.active.is_empty());
        switch(&base, &legacy, DEFAULT.into()).unwrap();
        assert!(switch(&base, &legacy, SOURCES[1].into()).is_err());
        assert_eq!(current(&base).unwrap(), DEFAULT);
        assert!(!path.exists());

        fs::write(&path, "{").unwrap();
        assert!(switch(&base, &legacy, SOURCES[1].into()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
        fs::write(&path, backup).unwrap();
        let restored = switch(&base, &legacy, SOURCES[1].into()).unwrap();
        assert_eq!(restored.preferences, edited);
        assert_eq!(
            fs::read_to_string(source.join("config.json")).unwrap(),
            "{}"
        );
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
        assert_eq!(
            describe(&base, &legacy, DEFAULT.into()).unwrap().profiles,
            [DEFAULT, SOURCES[1]]
        );
        let imported = switch(&base, &legacy, SOURCES[1].into()).unwrap();
        assert_eq!(imported.preferences.language, "cs");
        let mut edited = imported.preferences.clone();
        edited.language = "de".into();
        save(&base, SOURCES[1], &edited).unwrap();
        assert_eq!(
            describe(&base, &legacy, current(&base).unwrap())
                .unwrap()
                .preferences,
            edited
        );
        assert!(save(&base, DEFAULT, &edited).is_err());
        assert!(switch(&base, &legacy, "../".into()).is_err());
        assert_eq!(current(&base).unwrap(), SOURCES[1]);
        let original = switch(&base, &legacy, DEFAULT.into()).unwrap();
        assert!(original.report.is_none());
        assert!(save(&base, SOURCES[1], &imported.preferences).is_err());
        assert_eq!(
            describe(&base, &legacy, DEFAULT.into())
                .unwrap()
                .preferences,
            original.preferences
        );
        assert_eq!(
            describe(&base, &legacy, SOURCES[1].into())
                .unwrap()
                .preferences,
            edited
        );
        assert_eq!(current(&base).unwrap(), DEFAULT);
        assert!(switch(&base, &legacy, SOURCES[1].into()).is_ok());
    }
}
