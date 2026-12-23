//! Copy Electron data into a separate profile. Publish only a fully staged directory.
use crate::preferences::Preferences;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, tempdir_in};

use crate::community::DEFAULT_REPO;
const SETTINGS: &str = "preferences.json";
const MARKER: &str = "migration-v1.json";
const EXPORT: &str = "workspace-v1.json";

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}
fn regular(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(invalid("Expected a regular file"));
    }
    Ok(())
}
pub fn read_json(path: &Path) -> io::Result<Value> {
    regular(path)?;
    serde_json::from_slice(&fs::read(path)?).map_err(io::Error::other)
}
fn staged_json(path: &Path, value: &impl Serialize) -> io::Result<NamedTempFile> {
    let mut tmp = NamedTempFile::new_in(path.parent().ok_or_else(|| invalid("Invalid target"))?)?;
    serde_json::to_writer_pretty(&mut tmp, value)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    Ok(tmp)
}
pub fn atomic_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    staged_json(path, value)?.persist(path)?;
    Ok(())
}

/// A concurrent first launch or explicit profile switch takes precedence.
pub fn initialize_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    match staged_json(path, value)?.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.error),
    }
}

pub fn has_scripts(dir: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
        Ok(meta) if !meta.is_dir() => return Err(invalid("Expected a script directory")),
        Ok(_) => {}
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
            && entry.file_type()?.is_file()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn preferences(root: &Path, locale: &str) -> io::Result<Preferences> {
    let path = root.join(SETTINGS);
    // A published import always has preferences. Only a fresh native
    // profile may initialize them from the current system locale.
    if !path.try_exists()? && !root.join(MARKER).try_exists()? {
        let initial = Preferences::from_legacy(
            &Value::Null,
            &Value::Null,
            locale,
            cfg!(target_os = "macos"),
        );
        // Electron chooses the system language once. Never replace settings
        // saved concurrently by another launch.
        fs::create_dir_all(root)?;
        initialize_json(&path, &initial)?;
    }
    existing_preferences(root)
}

fn existing_preferences(root: &Path) -> io::Result<Preferences> {
    let value = read_json(&root.join(SETTINGS))
        .map_err(|error| io::Error::new(error.kind(), format!("{SETTINGS}: {error}")))?;
    let pref: Preferences = serde_json::from_value(value)?;
    if !pref.valid() {
        return Err(invalid("Invalid saved preferences"));
    }
    Ok(pref)
}
pub fn save_preferences(root: &Path, pref: &Preferences) -> io::Result<()> {
    if !pref.valid() {
        return Err(invalid("Invalid preferences"));
    }
    if root.join(MARKER).try_exists()? {
        existing_preferences(root)?;
    }
    fs::create_dir_all(root)?;
    atomic_json(&root.join(SETTINGS), pref)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub scripts: usize,
    pub snapshots: usize,
    pub has_workspace: bool,
    pub custom_folder: bool,
    pub missing_folders: usize,
}

// Compare staged bytes with the current source, not just timestamps. The
// original Electron process may still be saving scripts or SDK snapshots.
fn directory_snapshot(
    dir: &Path,
) -> io::Result<std::collections::BTreeMap<std::ffi::OsString, [u8; 32]>> {
    let mut files = std::collections::BTreeMap::new();
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => (),
        Ok(_) => return Err(invalid("Expected a profile directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(files),
        Err(e) => return Err(e),
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        files.insert(
            entry.file_name(),
            crate::relocation::native::fingerprint(&entry.path())?,
        );
    }
    Ok(files)
}

fn optional_file<T>(
    path: &Path,
    read: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<Option<T>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => read(path).map(Some),
        Ok(_) => Err(invalid("Expected a regular file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn copy_directory(src: &Path, dest: &Path, ext: &str) -> io::Result<usize> {
    fs::create_dir(dest)?;
    if !src.try_exists()? {
        return Ok(0);
    }
    if !fs::symlink_metadata(src)?.is_dir() {
        return Err(invalid("Expected a profile directory"));
    }
    let mut count = 0;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() {
            return Err(invalid("Unexpected link or directory in profile"));
        }
        let target = dest.join(entry.file_name());
        if target.try_exists()? {
            return Err(invalid("Filename collision during migration"));
        }
        fs::copy(&path, &target)?;
        if path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case(ext))
        {
            count += 1;
        }
    }
    Ok(count)
}

fn normalize_config(conf: &mut Value) -> io::Result<()> {
    if !conf.is_object() {
        return Err(invalid("Invalid Electron configuration"));
    }
    let mut repos = vec![DEFAULT_REPO.to_owned()];
    for url in conf["repositories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !repos.iter().any(|r| r == url) {
            repos.push(url.to_owned());
        }
    }
    let mut favorites = Vec::new();
    for key in [
        "favoriteScripts",
        "favoriteLocalScripts",
        "favoriteCommunityScripts",
    ] {
        for entry in conf[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let stem = crate::metadata::stem(entry);
            if !stem.is_empty() && !favorites.contains(&stem) {
                favorites.push(stem);
            }
        }
    }
    let mut dirs = Vec::<PathBuf>::new();
    for folder in conf["watchedFolders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let dir = PathBuf::from(folder);
        if dir.is_absolute() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    let primary = conf["scriptsDirectory"].as_str().map(PathBuf::from);
    if !conf["scriptsDirectory"].is_null() && primary.as_ref().is_none_or(|p| !p.is_absolute()) {
        return Err(invalid("Invalid primary scripts directory"));
    }
    conf["repositories"] = json!(repos);
    conf["favoriteScripts"] = json!(favorites);
    if let Some(fields) = conf.as_object_mut() {
        fields.remove("favoriteLocalScripts");
        fields.remove("favoriteCommunityScripts");
    }
    conf["watchedFolders"] = json!(dirs);
    Ok(())
}

// Electron can also leave its default library in watchedFolders after a
// switch without moving files. Both references belong to the imported copy.
fn import_folders(conf: &mut Value, source: &Path, dest: &Path) -> io::Result<(bool, usize)> {
    use crate::relocation::native::same;
    let old = source.join("MyScripts");
    let new = dest.join("MyScripts");
    let primary = conf["scriptsDirectory"]
        .as_str()
        .map(Path::new)
        .filter(|path| !same(path, &old));
    let custom = primary.is_some();
    let mut missing = usize::from(primary.is_some_and(|path| !path.is_dir()));
    let mut watched = Vec::new();
    for path in serde_json::from_value::<Vec<PathBuf>>(conf["watchedFolders"].clone())? {
        if same(&path, &old) {
            if custom && !watched.contains(&new) {
                watched.push(new.clone());
            }
        } else {
            missing += usize::from(!path.is_dir());
            watched.push(path);
        }
    }
    if !custom {
        conf["scriptsDirectory"] = Value::Null;
    }
    conf["watchedFolders"] = json!(watched);
    Ok((custom, missing))
}

#[derive(Deserialize)]
pub struct ImportedProfile {
    pub source: PathBuf,
    pub report: Report,
}

pub fn imported_profile(dest: &Path) -> io::Result<ImportedProfile> {
    if !fs::symlink_metadata(dest)?.is_dir() {
        return Err(invalid("Expected an imported profile directory"));
    }
    let marker = read_json(&dest.join(MARKER))?;
    serde_json::from_value(marker).map_err(io::Error::other)
}

fn existing_import(source: &Path, dest: &Path) -> io::Result<Report> {
    let marker = imported_profile(dest)?;
    if marker.source != source {
        return Err(invalid("Different profile already imported"));
    }
    Ok(marker.report)
}

// Publish only into a vacant name. A normal Unix rename can silently replace
// an empty directory created by another process during a long import.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn publish(stage: &Path, dest: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, stage, CWD, dest, RenameFlags::NOREPLACE)?;
    Ok(())
}

#[cfg(windows)]
fn publish(stage: &Path, dest: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let mut units: Vec<_> = path.as_os_str().encode_wide().collect();
        if units.contains(&0) {
            return Err(invalid("Invalid profile path"));
        }
        units.push(0);
        Ok(units)
    }
    let from = wide(stage)?;
    let to = wide(dest)?;
    // SAFETY: Both NUL-terminated buffers outlive this synchronous call.
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn publish(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn migrate(source: &Path, dest: &Path, locale: &str) -> io::Result<Report> {
    migrate_with(source, dest, locale, || Ok(()))
}

fn migrate_with(
    source: &Path,
    dest: &Path,
    locale: &str,
    before_publish: impl FnOnce() -> io::Result<()>,
) -> io::Result<Report> {
    if dest.try_exists()? {
        return existing_import(source, dest);
    }
    if !fs::symlink_metadata(source)?.is_dir() {
        return Err(invalid("Invalid Electron profile"));
    }
    let config = source.join("config.json");
    let original = optional_file(&config, |path| fs::read(path))?;
    let mut conf = match &original {
        Some(bytes) => serde_json::from_slice(bytes)?,
        None if has_scripts(&source.join("MyScripts"))? => json!({}),
        None => return Err(invalid("Missing Electron configuration")),
    };
    normalize_config(&mut conf)?;
    let (custom_folder, missing_folders) = import_folders(&mut conf, source, dest)?;
    let export_path = source.join(EXPORT);
    let workspace = optional_file(&export_path, read_json)?;
    let storage = if let Some(export) = &workspace {
        if export["version"] != 1 || !export["storage"].is_object() {
            return Err(invalid("Invalid workspace export"));
        }
        export["storage"].clone()
    } else {
        Value::Null
    };
    let (pref, has_workspace) =
        Preferences::import_legacy(&conf, &storage, locale, cfg!(target_os = "macos"));
    let parent = dest
        .parent()
        .ok_or_else(|| invalid("Missing profile path"))?;
    fs::create_dir_all(parent)?;
    let stage = tempdir_in(parent)?;
    let root = stage.path();
    let scripts = copy_directory(&source.join("MyScripts"), &root.join("MyScripts"), "js")?;
    let snapshots = copy_directory(
        &source.join("docs_versions"),
        &root.join("docs_versions"),
        "json",
    )?;
    let sdk = source.join("sdk_docs_snapshot.json");
    if sdk.try_exists()? {
        regular(&sdk)?;
        fs::copy(&sdk, root.join("sdk_docs_snapshot.json"))?;
    }
    if let Some(bytes) = &original {
        fs::write(root.join("config.electron.json"), bytes)?;
    }
    atomic_json(&root.join("config.json"), &conf)?;
    save_preferences(root, &pref)?;
    let report = Report {
        scripts,
        snapshots,
        has_workspace,
        custom_folder,
        missing_folders,
    };
    atomic_json(
        &root.join(MARKER),
        &json!({"source":source,"report":report}),
    )?;
    before_publish()?;
    for folder in ["MyScripts", "docs_versions"] {
        if directory_snapshot(&source.join(folder))? != directory_snapshot(&root.join(folder))? {
            return Err(invalid(
                "Electron files changed during import. Retry after closing Electron.",
            ));
        }
    }
    use crate::relocation::native::fingerprint;
    if optional_file(&config, |path| fs::read(path))? != original
        || optional_file(&export_path, read_json)? != workspace
        || optional_file(&sdk, fingerprint)?
            != optional_file(&root.join("sdk_docs_snapshot.json"), fingerprint)?
    {
        return Err(invalid(
            "Electron settings or SDK changed during import. Retry after closing Electron.",
        ));
    }
    match publish(root, dest) {
        Ok(()) => Ok(report),
        // A second instance can complete the same import while we stage.
        Err(_) if dest.try_exists()? => existing_import(source, dest),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    #[test]
    fn first_launch_language_survives_system_changes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("fresh");
        let initial = preferences(&root, "zh_CN.UTF-8").unwrap();
        assert_eq!(initial.language, "zh-CN");
        assert_eq!(preferences(&root, "de-DE").unwrap(), initial);
        let mut edited = initial;
        edited.language = "ja".into();
        save_preferences(&root, &edited).unwrap();
        assert_eq!(preferences(&root, "cs-CZ").unwrap(), edited);
    }
    #[test]
    fn failed_preference_writes_preserve_existing_data_and_clean_up() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let path = root.join(SETTINGS);
        let saved = Preferences::default();
        save_preferences(root, &saved).unwrap();
        let mut invalid = saved.clone();
        invalid.tab_size = 0;
        assert!(save_preferences(root, &invalid).is_err());
        assert_eq!(preferences(root, "cs").unwrap(), saved);

        // A directory occupying the destination forces the final rename to fail
        // even on CI running with elevated filesystem permissions.
        fs::rename(&path, root.join("original")).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("marker"), "untouched").unwrap();
        assert!(save_preferences(root, &saved).is_err());
        assert_eq!(
            fs::read_to_string(path.join("marker")).unwrap(),
            "untouched"
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    fn setup(root: &Path) -> (PathBuf, PathBuf) {
        let src = root.join("old");
        fs::create_dir_all(src.join("MyScripts")).unwrap();
        fs::write(
            src.join("config.json"),
            include_str!("../tests/fixtures/profile.json"),
        )
        .unwrap();
        fs::write(src.join("MyScripts/Example.js"), "one").unwrap();
        (src, root.join("new"))
    }
    #[test]
    fn explicit_default_uses_imported_copy_and_keeps_external_paths() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        let old = src.join("MyScripts");
        let external = d.path().join("external").join("MyScripts");
        let original = json!({"scriptsDirectory": old, "watchedFolders": [old, external]});
        atomic_json(&src.join("config.json"), &original).unwrap();
        let report = migrate(&src, &dest, "en").unwrap();
        assert!(!report.custom_folder);
        assert_eq!(report.missing_folders, 1);
        let config = configuration(&dest).unwrap();
        let primary = crate::relocation::native::primary(&dest, &config);
        assert_eq!(primary, dest.join("MyScripts"));
        assert_eq!(config["watchedFolders"], json!([external]));
        fs::write(primary.join("Example.js"), "edited").unwrap();
        assert_eq!(fs::read_to_string(old.join("Example.js")).unwrap(), "one");
        assert_eq!(
            read_json(&dest.join("config.electron.json")).unwrap(),
            original
        );
        assert!(!external.exists());
    }

    #[test]
    fn watched_default_follows_copy_when_primary_is_external() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        let external = d.path().join("external");
        let other = d.path().join("other");
        fs::create_dir(&external).unwrap();
        fs::write(external.join("Outside.js"), "external").unwrap();
        atomic_json(
            &src.join("config.json"),
            &json!({
                "scriptsDirectory": external,
                "watchedFolders": [other, src.join("MyScripts")]
            }),
        )
        .unwrap();
        let report = migrate(&src, &dest, "en").unwrap();
        assert!(report.custom_folder);
        assert_eq!(report.missing_folders, 1);
        let config = configuration(&dest).unwrap();
        assert_eq!(config["scriptsDirectory"], json!(external));
        assert_eq!(
            config["watchedFolders"],
            json!([other, dest.join("MyScripts")])
        );
        assert!(!dest.join("MyScripts/Outside.js").exists());
        assert_eq!(migrate(&src, &dest, "en").unwrap(), report);
        assert_eq!(configuration(&dest).unwrap(), config);
    }

    #[test]
    fn migrate_once_without_touching_original() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        fs::create_dir(src.join("docs_versions")).unwrap();
        fs::write(src.join("docs_versions/3.0.json"), "{}").unwrap();
        fs::write(src.join("sdk_docs_snapshot.json"), "{}").unwrap();
        fs::write(src.join("MyScripts/Upper.JS"), "upper").unwrap();
        fs::write(src.join("MyScripts/Example.js.bak"), "backup").unwrap();
        atomic_json(
            &src.join(EXPORT),
            &json!({"version":1,"storage":{"workspace.appearance":"light"}}),
        )
        .unwrap();
        let report = migrate(&src, &dest, "en").unwrap();
        assert_eq!((report.scripts, report.snapshots), (2, 1));
        assert_eq!(
            fs::read_to_string(dest.join("MyScripts/Upper.JS")).unwrap(),
            "upper"
        );
        assert_eq!(preferences(&dest, "en").unwrap().appearance, "light");
        let conf = read_json(&dest.join("config.json")).unwrap();
        assert_eq!(conf["favoriteScripts"], json!(["grid"]));
        assert_eq!(conf["repositories"][0], DEFAULT_REPO);
        assert!(dest.join("sdk_docs_snapshot.json").exists());
        assert!(dest.join("MyScripts/Example.js.bak").exists());
        fs::write(dest.join("MyScripts/Example.js"), "two").unwrap();
        assert_eq!(migrate(&src, &dest, "en").unwrap(), report);
        assert_eq!(
            fs::read_to_string(dest.join("MyScripts/Example.js")).unwrap(),
            "two"
        );
        assert_eq!(
            fs::read_to_string(src.join("MyScripts/Example.js")).unwrap(),
            "one"
        );
    }
    #[test]
    fn report_tracks_usable_workspace_values_even_when_they_match_defaults() {
        for (storage, expected) in [
            (json!({}), false),
            (json!({"sidebar-collapsed":"0"}), false),
            (
                json!({"workspace.old":"yes","workspace.size":"900","workspace.wrap":true}),
                false,
            ),
            (json!({"workspace.size":"13"}), true),
            (json!({"workspace.appearance":"dark"}), true),
            (json!({"workspace.wrap":"yes"}), true),
        ] {
            let d = tempdir().unwrap();
            let (src, dest) = setup(d.path());
            atomic_json(&src.join(EXPORT), &json!({"version":1,"storage":storage})).unwrap();
            let report = migrate(&src, &dest, "en").unwrap();
            assert_eq!(report.has_workspace, expected, "{storage}");
            assert_eq!(imported_profile(&dest).unwrap().report, report);
            let pref = preferences(&dest, "en").unwrap();
            assert_eq!(pref.collapsed, storage["sidebar-collapsed"] != "0");
            assert_eq!(pref.language, "cs");
            assert!(pref.tabs);
            assert_eq!(pref.tab_size, 4);
        }
    }

    #[test]
    fn direct_import_preserves_native_settings_then_round_trips_all_views() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        let report = migrate(&src, &dest, "en").unwrap();
        assert!(!report.has_workspace);
        let mut p = preferences(&dest, "en").unwrap();
        assert_eq!(p.language, "cs");
        assert!(p.collapsed && p.tabs);
        assert_eq!(p.tab_size, 4);
        assert_eq!(p.appearance, "dark");
        assert_eq!(p.glass, cfg!(target_os = "macos"));
        assert_eq!(p.view("community"), "grid");
        for (page, mode) in [
            ("local", "grid"),
            ("favorites", "compact"),
            ("updates", "list"),
            ("community", "compact"),
        ] {
            p.set_view(page, mode);
        }
        p.set_view("local", "invalid");
        p.set_view("unknown", "list");
        p.language = "de".into();
        p.collapsed = false;
        p.tab_size = 8;
        p.tabs = false;
        p.size = 18;
        p.wrap = false;
        p.editor_sort = "modified".into();
        p.details = false;
        p.featured = false;
        p.appearance = "light".into();
        p.tone = "Ink".into();
        p.glass = !p.glass;
        p.start = "develop".into();
        save_preferences(&dest, &p).unwrap();
        let loaded = preferences(&dest, "ja").unwrap();
        assert_eq!(loaded, p);
        assert_eq!(
            [
                loaded.view("local"),
                loaded.view("favorites"),
                loaded.view("updates"),
                loaded.view("community")
            ],
            ["grid", "compact", "list", "compact"]
        );
        assert_eq!(loaded.editor_order(), crate::listing::Order::Modified);
        assert_eq!(loaded.start_page(), "develop");
        assert!(!src.join(SETTINGS).exists());
        p.tab_size = 0;
        assert!(save_preferences(&dest, &p).is_err());
        assert_eq!(preferences(&dest, "en").unwrap(), loaded);
    }
    #[test]
    fn fail_closed_then_resume_with_offline_folder() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        fs::write(src.join("config.json"), "{").unwrap();
        assert!(migrate(&src, &dest, "en").is_err());
        assert!(!dest.exists());
        let offline = d.path().join("unmounted");
        atomic_json(
            &src.join("config.json"),
            &json!({"scriptsDirectory":offline}),
        )
        .unwrap();
        fs::write(src.join("docs_versions"), "invalid").unwrap();
        assert!(migrate(&src, &dest, "en").is_err());
        assert!(!dest.exists());
        fs::remove_file(src.join("docs_versions")).unwrap();
        let report = migrate(&src, &dest, "en").unwrap();
        assert_eq!(report.missing_folders, 1);
        assert!(!report.has_workspace);
        assert!(!offline.exists());
        assert_eq!(
            read_json(&dest.join("config.json")).unwrap()["scriptsDirectory"],
            json!(offline)
        );
    }
    #[test]
    fn migration_backup_matches_original_bytes() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        let original = b"{  \"language\": \"cs\" }\r\n";
        fs::write(src.join("config.json"), original).unwrap();
        migrate(&src, &dest, "en").unwrap();
        assert_eq!(
            fs::read(dest.join("config.electron.json")).unwrap(),
            original
        );
        assert_eq!(imported_profile(&dest).unwrap().report.scripts, 1);
        fs::write(dest.join(MARKER), "{}").unwrap();
        assert!(imported_profile(&dest).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn reject_redirected_import_and_marker() {
        use std::os::unix::fs::symlink;
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        migrate(&src, &dest, "en").unwrap();
        let link = d.path().join("link");
        symlink(&dest, &link).unwrap();
        assert!(migrate(&src, &link, "en").is_err());
        let saved = dest.join("saved");
        fs::rename(dest.join(MARKER), &saved).unwrap();
        symlink(saved, dest.join(MARKER)).unwrap();
        assert!(imported_profile(&dest).is_err());
    }
    #[test]
    fn changing_source_never_publishes_stale_data() {
        for file in [
            "MyScripts/Example.js",
            "MyScripts/added.js",
            "docs_versions/3.0.json",
            "sdk_docs_snapshot.json",
            EXPORT,
            "config.json",
        ] {
            let d = tempdir().unwrap();
            let (src, dest) = setup(d.path());
            fs::create_dir(src.join("docs_versions")).unwrap();
            fs::write(src.join("docs_versions/3.0.json"), "{}").unwrap();
            fs::write(src.join("sdk_docs_snapshot.json"), "{}").unwrap();
            let changed = match file {
                EXPORT => r#"{"version":1,"storage":{"workspace.appearance":"light"}}"#,
                "config.json" => "{}",
                name if name.ends_with(".js") => "two",
                _ => "[]",
            };
            let result = migrate_with(&src, &dest, "en", || fs::write(src.join(file), changed));
            assert!(result.is_err(), "{file}");
            assert!(!dest.exists(), "{file}");
            assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
            migrate(&src, &dest, "en").unwrap();
            if file == EXPORT {
                assert_eq!(preferences(&dest, "en").unwrap().appearance, "light");
            } else {
                let copied = if file == "config.json" {
                    "config.electron.json"
                } else {
                    file
                };
                assert_eq!(fs::read_to_string(dest.join(copied)).unwrap(), changed);
            }
        }
    }

    #[test]
    fn concurrent_import_keeps_the_first_published_profile() {
        let d = tempdir().unwrap();
        let (source, dest) = setup(d.path());
        let report = migrate_with(&source, &dest, "en", || {
            migrate(&source, &dest, "cs")?;
            fs::write(dest.join("MyScripts/Example.js"), "edited after import")
        })
        .unwrap();
        assert_eq!(report, imported_profile(&dest).unwrap().report);
        assert_eq!(
            fs::read_to_string(dest.join("MyScripts/Example.js")).unwrap(),
            "edited after import"
        );
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn publication_cannot_replace_a_directory_created_during_staging() {
        let d = tempdir().unwrap();
        let (source, dest) = setup(d.path());
        assert!(migrate_with(&source, &dest, "en", || fs::create_dir(&dest)).is_err());
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn restart_after_process_exit_ignores_unpublished_marker() {
        const CHILD: &str = "ASM_TEST_EXIT_BEFORE_PROFILE_PUBLISH";
        if let Some(root) = std::env::var_os(CHILD) {
            let root = PathBuf::from(root);
            // Exit without unwinding. Unlike returning an I/O error, this
            // leaves the staging directory and its complete marker on disk.
            let result = migrate_with(&root.join("old"), &root.join("new"), "en", || {
                std::process::exit(73)
            });
            panic!("Child did not reach publication: {result:?}");
        }
        let d = tempdir().unwrap();
        let (source, dest) = setup(d.path());
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "profile::tests::restart_after_process_exit_ignores_unpublished_marker",
            ])
            .env(CHILD, d.path())
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(73), "{child:?}");
        assert!(!dest.exists());
        let abandoned = fs::read_dir(d.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.join(MARKER).is_file())
            .unwrap();
        assert_eq!(imported_profile(&abandoned).unwrap().source, source);
        fs::write(source.join("MyScripts/Example.js"), "new after crash").unwrap();
        migrate(&source, &dest, "en").unwrap();
        assert_eq!(
            fs::read_to_string(dest.join("MyScripts/Example.js")).unwrap(),
            "new after crash"
        );
        assert_eq!(
            fs::read_to_string(abandoned.join("MyScripts/Example.js")).unwrap(),
            "one"
        );
    }

    #[test]
    fn interrupted_publication_is_invisible_and_retryable() {
        let d = tempdir().unwrap();
        let (source, dest) = setup(d.path());
        let error = migrate_with(&source, &dest, "en", || {
            assert!(!dest.exists());
            Err(io::ErrorKind::Interrupted.into())
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(!dest.exists());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
        assert_eq!(migrate(&source, &dest, "en").unwrap().scripts, 1);
    }

    #[test]
    fn do_not_replace_an_existing_unmarked_profile() {
        let d = tempdir().unwrap();
        let (src, dest) = setup(d.path());
        fs::create_dir(&dest).unwrap();
        assert!(migrate(&src, &dest, "en").is_err());
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }
}

/// Serialize read-modify-write operations within one app process.
static CONFIG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn configuration(root: &Path) -> io::Result<Value> {
    let file = root.join("config.json");
    let mut value = match read_json(&file) {
        Ok(value) => value,
        // A migrated profile always starts with a configuration. Recreating
        // a missing one would silently forget custom folders and favorites.
        Err(e) if e.kind() == io::ErrorKind::NotFound && !root.join(MARKER).try_exists()? => {
            json!({})
        }
        Err(e) => return Err(e),
    };
    normalize_config(&mut value)?;
    Ok(value)
}
pub fn update_configuration<T>(
    root: &Path,
    change: impl FnOnce(&mut Value) -> io::Result<T>,
) -> io::Result<T> {
    let _guard = CONFIG_LOCK
        .lock()
        .map_err(|_| io::Error::other("Configuration lock failed"))?;
    fs::create_dir_all(root)?;
    // config.json itself is replaced atomically. Use a stable sibling so
    // concurrent instances lock the same file across replacements.
    let path = root.join(".config.lock");
    let file = match fs::File::create_new(&path) {
        Ok(new) => new,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            regular(&path)?;
            fs::File::options().read(true).write(true).open(path)?
        }
        Err(e) => return Err(e),
    };
    let _lock = crate::lock::ExclusiveLock::acquire(
        file,
        "Another Script Manager is changing this profile. Retry when it finishes.",
    )?;
    let mut config = configuration(root)?;
    let result = change(&mut config)?;
    atomic_json(&root.join("config.json"), &config)?;
    Ok(result)
}
pub fn favorites(root: &Path) -> io::Result<Vec<String>> {
    Ok(serde_json::from_value(
        configuration(root)?["favoriteScripts"].clone(),
    )?)
}
pub fn toggle(root: &Path, name: &str) -> io::Result<Vec<String>> {
    let key = crate::metadata::stem(name);
    if key.is_empty() {
        return Err(invalid("Missing favorite name"));
    }
    update_configuration(root, |config| {
        let mut keys: Vec<String> = serde_json::from_value(config["favoriteScripts"].clone())?;
        if keys.contains(&key) {
            keys.retain(|v| v != &key);
        } else {
            keys.push(key);
        }
        config["favoriteScripts"] = json!(keys);
        Ok(keys)
    })
}
#[cfg(test)]
mod favorite_tests {
    use super::*;
    #[test]
    fn concurrent_profile_edits_do_not_lose_watched_folders_or_favorites() {
        const CHILD: &str = "ASM_TEST_PROFILE_WRITER";
        if let Some(root) = std::env::var_os(CHILD) {
            let root = PathBuf::from(root);
            let error = crate::watched::native::add(&root, &root.join("watched")).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let watched = root.join("watched");
        fs::create_dir(&watched).unwrap();
        update_configuration(root, |cfg| {
            cfg["favoriteScripts"] = json!(["grid"]);
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact","profile::favorite_tests::concurrent_profile_edits_do_not_lose_watched_folders_or_favorites"])
                .env(CHILD,root).output()?;
            assert!(child.status.success(),"{child:?}");
            assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
            Ok(())
        }).unwrap();
        crate::watched::native::add(root, &watched).unwrap();
        assert_eq!(favorites(root).unwrap(), ["grid"]);
        assert_eq!(
            configuration(root).unwrap()["watchedFolders"],
            json!([watched.canonicalize().unwrap()])
        );
    }

    #[test]
    fn remove_legacy_favorite_permanently() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::write(
            root.join("config.json"),
            include_str!("../tests/fixtures/profile.json"),
        )
        .unwrap();
        assert_eq!(favorites(root).unwrap(), ["grid"]);
        assert!(toggle(root, "Grid.js").unwrap().is_empty());
        assert!(favorites(root).unwrap().is_empty());
        assert_eq!(toggle(root, "Grid 2").unwrap(), ["grid-2"]);
        assert!(toggle(root, "grid-2.js").unwrap().is_empty());
        assert_eq!(configuration(root).unwrap()["language"], "cs");
    }
}
