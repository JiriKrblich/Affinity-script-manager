use asm_core::{
    preferences::Preferences,
    profile::{self, Report},
};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

const SOURCES: [&str; 2] = ["Script Manager for Affinity", "affinity-script-manager"];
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
    match fs::read(base.join(ACTIVE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DEFAULT.into()),
        Err(e) => Err(e.to_string()),
    }
}
fn resolve(base: &Path, name: &str) -> Result<PathBuf, String> {
    if name == DEFAULT {
        return Ok(base.to_owned());
    }
    let path = imported(base, name)?;
    if !path.join("migration-v1.json").is_file() {
        return Err("Missing imported profile".into());
    }
    Ok(path)
}
pub fn active(app: &AppHandle) -> Result<PathBuf, String> {
    let base = root(app)?;
    resolve(&base, &current(&base)?)
}
pub fn library_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = active(app)?;
    if dir
        .join("config.json")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("config.json")).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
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
fn describe(base: &Path, name: String) -> Result<Settings, String> {
    let dir = resolve(base, &name)?;
    let preferences = profile::preferences(&dir, &locale()).map_err(|e| e.to_string())?;
    let mut profiles = vec![DEFAULT.to_owned()];
    for source in SOURCES {
        if imported(base, source)?.join("migration-v1.json").is_file()
            || base
                .parent()
                .is_some_and(|parent| parent.join(source).join("config.json").is_file())
        {
            profiles.push(source.into());
        }
    }
    let report = if name == DEFAULT {
        None
    } else {
        let marker: serde_json::Value = serde_json::from_slice(
            &fs::read(dir.join("migration-v1.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Some(serde_json::from_value(marker["report"].clone()).map_err(|e| e.to_string())?)
    };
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
    describe(&base, current(&base)?)
}
#[tauri::command]
pub fn save_settings(app: AppHandle, preferences: Preferences) -> Result<(), String> {
    profile::save_preferences(&active(&app)?, &preferences).map_err(|e| e.to_string())
}
fn switch(base: &Path, name: String) -> Result<Settings, String> {
    if name != DEFAULT {
        let dest = imported(base, &name)?;
        let source = base
            .parent()
            .ok_or("Missing application data directory")?
            .join(&name);
        profile::migrate(&source, &dest, &locale()).map_err(|e| e.to_string())?;
    }
    let settings = describe(base, name)?;
    profile::atomic_json(&base.join(ACTIVE), &settings.active).map_err(|e| e.to_string())?;
    Ok(settings)
}
#[tauri::command]
pub async fn switch_profile(app: AppHandle, name: String) -> Result<Settings, String> {
    let base = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || switch(&base, name))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switch_and_return() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("test-tauri");
        let source = d.path().join(SOURCES[1]);
        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("config.json"),
            include_str!("../../core/tests/fixtures/profile.json"),
        )
        .unwrap();
        let imported = switch(&base, SOURCES[1].into()).unwrap();
        assert_eq!(imported.preferences.language, "cs");
        assert!(switch(&base, "../".into()).is_err());
        assert_eq!(current(&base).unwrap(), SOURCES[1]);
        let original = switch(&base, DEFAULT.into()).unwrap();
        assert!(original.report.is_none());
        assert_eq!(current(&base).unwrap(), DEFAULT);
        assert!(switch(&base, SOURCES[1].into()).is_ok());
    }
}
