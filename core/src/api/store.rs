use super::{
    Change, Status,
    parser::{self, MODULES, Modules},
};
use crate::{docs, profile};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: String,
    captured_at: String,
    pub modules: Modules,
    previous_version: Option<String>,
    changes: Option<Vec<Change>>,
}
fn directory(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("docs_versions");
    match fs::symlink_metadata(&dir) {
        Ok(meta) if !meta.is_dir() => return Err("Expected API snapshot directory".into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
        _ => (),
    }
    Ok(dir)
}
fn complete(modules: &Modules) -> bool {
    MODULES
        .iter()
        .all(|name| modules.get(*name).is_some_and(|s| docs::usable(s)))
}
pub fn load(root: &Path) -> Result<Vec<Snapshot>, String> {
    let dir = directory(root)?;
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(vec![]);
    }
    let mut rows: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|row| {
            let entry = row.ok()?;
            let file = entry.file_name().into_string().ok()?;
            let version = file.strip_suffix(".json")?;
            if !docs::valid_version(version) || !entry.file_type().ok()?.is_file() {
                return None;
            }
            let snapshot: Snapshot = serde_json::from_slice(&fs::read(entry.path()).ok()?).ok()?;
            (snapshot.version == version
                && !snapshot.captured_at.is_empty()
                && complete(&snapshot.modules))
            .then_some(snapshot)
        })
        .collect();
    rows.sort_by(|a, b| b.captured_at.cmp(&a.captured_at));
    Ok(rows)
}

pub fn status(rows: &[Snapshot], active: Option<&str>) -> Result<Status, String> {
    let Some(current) = rows
        .iter()
        .find(|row| Some(row.version.as_str()) == active)
        .or_else(|| rows.first())
    else {
        return Ok(Status::default());
    };
    let previous = rows
        .iter()
        .find(|row| row.version != current.version && row.captured_at < current.captured_at);
    let changes = match (&current.changes, previous) {
        (Some(list), _) => list.clone(),
        (None, Some(old)) => parser::compare(&old.modules, &current.modules)?,
        _ => vec![],
    };
    Ok(Status {
        current_version: Some(current.version.clone()),
        previous_version: current
            .previous_version
            .clone()
            .or_else(|| previous.map(|s| s.version.clone())),
        changes,
    })
}

pub fn publish(
    root: &Path,
    version: String,
    captured_at: String,
    modules: Modules,
) -> Result<Status, String> {
    if !docs::valid_version(&version) || !complete(&modules) || captured_at.is_empty() {
        return Err("Invalid API snapshot".into());
    }
    let old = load(root)?;
    if old.iter().any(|s| s.version == version) {
        return status(&old, Some(&version));
    }
    let changes = if let Some(latest) = old.first() {
        parser::compare(&latest.modules, &modules)?
    } else {
        for name in MODULES {
            parser::signatures(&modules[name])?;
        }
        vec![]
    };
    let snapshot = Snapshot {
        version,
        captured_at,
        modules,
        previous_version: old.first().map(|s| s.version.clone()),
        changes: Some(changes),
    };
    let dir = directory(root)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("{}.json", snapshot.version));
    profile::atomic_json(&target, &snapshot).map_err(|e| e.to_string())?;
    for row in old.iter().skip(2) {
        fs::remove_file(dir.join(format!("{}.json", row.version))).map_err(|e| e.to_string())?
    }
    status(&[snapshot], None)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn modules() -> Modules {
        MODULES
            .iter()
            .map(|k| (k.to_string(), "class A { run(){} }".into()))
            .collect()
    }
    #[test]
    fn keep_three_and_reject_partial_or_invalid_replacements() {
        let root = tempfile::tempdir().unwrap();
        for n in 1..=4 {
            publish(
                root.path(),
                format!("3.{n}"),
                format!("2026-01-0{n}"),
                modules(),
            )
            .unwrap();
        }
        let rows = load(root.path()).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            status(&rows, Some("3.3"))
                .unwrap()
                .previous_version
                .as_deref(),
            Some("3.2")
        );
        assert!(!root.path().join("docs_versions/3.1.json").exists());
        for data in [Modules::new(), {
            let mut m = modules();
            m.insert("nodes.js".into(), "class Broken {".into());
            m
        }] {
            assert!(publish(root.path(), "3.5".into(), "2026-01-05".into(), data).is_err());
        }
        assert_eq!(load(root.path()).unwrap()[0].version, "3.4");
    }
    #[cfg(unix)]
    #[test]
    fn directory_cannot_redirect() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("docs_versions")).unwrap();
        assert!(publish(root.path(), "3.1".into(), "now".into(), modules()).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
    #[test]
    #[ignore = "reads legacy API snapshots"]
    fn legacy_diffs() {
        let dir = PathBuf::from(std::env::var_os("ASM_API_ROOT").unwrap());
        let rows = load(dir.parent().unwrap()).unwrap();
        assert!(rows.len() >= 2);
        for pair in rows.windows(2) {
            let mut actual = parser::compare(&pair[1].modules, &pair[0].modules).unwrap();
            let mut expected = pair[0].changes.clone().unwrap();
            for items in [&mut actual, &mut expected] {
                items.sort_by_cached_key(|c| (c.module.clone(), c.name.clone()));
            }
            assert_eq!(actual.len(), expected.len());
            for (a, e) in actual.iter().zip(&expected) {
                assert_eq!(a, e)
            }
            println!(
                "{} to {}: {} matches",
                pair[1].version,
                pair[0].version,
                actual.len()
            );
        }
    }
}
