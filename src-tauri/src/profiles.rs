use asm_core::{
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
    let dir = active(app)?;
    if dir
        .join("config.json")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        let config = profile::read_json(&dir.join("config.json")).map_err(|e| e.to_string())?;
        if let Some(path) = config["scriptsDirectory"].as_str() {
            let folder = PathBuf::from(path);
            if !folder.is_absolute() || !folder.is_dir() {
                return Err("Configured script directory is offline".into());
            }
            return Ok(folder);
        }
    }
    Ok(dir.join("MyScripts"))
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
pub fn settings(app: AppHandle) -> Result<Settings, String> {
    let base = root(&app)?;
    describe(
        &base,
        &app.path().config_dir().map_err(|e| e.to_string())?,
        current(&base)?,
    )
}
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    expected: String,
    preferences: Preferences,
) -> Result<(), String> {
    let base = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || save(&base, &expected, &preferences))
        .await
        .map_err(|e| e.to_string())?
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
pub async fn switch_profile(app: AppHandle, name: String) -> Result<Settings, String> {
    let base = root(&app)?;
    let legacy = app.path().config_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || switch(&base, &legacy, name))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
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
