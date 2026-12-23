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
}
fn locale() -> String {
    sys_locale::get_locale().unwrap_or_else(|| "en".into())
}
fn describe(base: &Path, legacy: &Path, name: String) -> Result<Settings, String> {
    let (dir, report) = resolve(base, &name)?;
    let preferences = profile::preferences(&dir, &locale()).map_err(|e| e.to_string())?;
    let mut profiles = vec![DEFAULT.to_owned()];
    for source in SOURCES {
        if imported(base, source)?.join("migration-v1.json").is_file()
            || legacy.join(source).join("config.json").is_file()
        {
            profiles.push(source.into());
        }
    }
    Ok(Settings {
        preferences,
        active: name,
        profiles,
        report,
    })
}

#[tauri::command]
pub fn settings(app: AppHandle) -> Result<Settings, CommandError> {
    let base = root(&app).map_err(CommandError::Profile)?;
    describe(
        &base,
        &app.path()
            .config_dir()
            .map_err(|e| CommandError::Profile(e.to_string()))?,
        current(&base).map_err(CommandError::Profile)?,
    )
    .map_err(CommandError::Profile)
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
