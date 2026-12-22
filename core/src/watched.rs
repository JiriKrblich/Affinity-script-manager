use crate::metadata::Script;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub path: String,
    pub error: Option<String>,
    pub scripts: Vec<Script>,
}
#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use super::*;
    use crate::{index::Index, library::Library, profile};
    use serde_json::{Value, json};
    use std::{
        io,
        path::{Path, PathBuf},
    };
    fn paths(config: &Value) -> io::Result<Vec<PathBuf>> {
        Ok(serde_json::from_value(config["watchedFolders"].clone())?)
    }
    pub fn add(root: &Path, folder: &Path) -> io::Result<()> {
        let dir = folder.canonicalize()?;
        if !dir.is_dir() || dir.to_str().is_none() {
            return Err(io::Error::other("Invalid folder"));
        }
        profile::update_configuration(root, |cfg| {
            let primary = cfg["scriptsDirectory"]
                .as_str()
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("MyScripts"));
            let same = |p: &Path| p == dir || p.canonicalize().is_ok_and(|v| v == dir);
            if same(&primary) {
                return Err(io::Error::other("This is already the main scripts folder."));
            }
            let mut list = paths(cfg)?;
            if !list.iter().any(|p| same(p)) {
                list.push(dir);
            }
            cfg["watchedFolders"] = json!(list);
            Ok(())
        })
    }
    pub fn remove(root: &Path, folder: &Path) -> io::Result<()> {
        profile::update_configuration(root, |cfg| {
            let mut list = paths(cfg)?;
            list.retain(|p| p != folder);
            cfg["watchedFolders"] = json!(list);
            Ok(())
        })
    }
    pub fn resolve_folder(root: &Path, folder: &Path) -> io::Result<PathBuf> {
        for dir in paths(&profile::configuration(root)?)? {
            // A disconnected or replaced directory must not grant access
            // to a new symlink destination, even via its canonical name.
            if !dir.is_absolute() || !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                continue;
            }
            if let Ok(actual) = dir.canonicalize()
                && (dir == folder || actual == folder)
            {
                return Ok(actual);
            }
        }
        Err(io::Error::other("Folder is not watched or is offline"))
    }

    pub fn read_script(root: &Path, folder: &Path, file: &str) -> io::Result<String> {
        Library(resolve_folder(root, folder)?).read(file)
    }

    pub fn scan(root: &Path, index: &mut Index) -> io::Result<Vec<Folder>> {
        let folders = paths(&profile::configuration(root)?)?;
        Ok(index.full_scan(|index| scan_folders(folders, index)))
    }

    fn scan_folders(folders: Vec<PathBuf>, index: &mut Index) -> Vec<Folder> {
        let mut result = Vec::new();
        for path in folders {
            let mut entry = Folder {
                path: path.to_string_lossy().into_owned(),
                ..Default::default()
            };
            let mut read = || -> io::Result<Vec<Script>> {
                if !std::fs::symlink_metadata(&path)?.is_dir() {
                    return Err(io::Error::other("Expected a directory"));
                }
                let lib = Library(path.canonicalize()?);
                index.scan(&lib, &lib.list()?, true)
            };
            match read() {
                Ok(rows) => entry.scripts = rows,
                Err(err) => entry.error = Some(err.to_string()),
            }
            result.push(entry);
        }
        result
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::fs;
        #[test]
        fn opening_requires_current_membership_and_an_existing_directory() {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let folder = root.join("watched");
            fs::create_dir(&folder).unwrap();
            let folder = folder.canonicalize().unwrap();
            assert!(resolve_folder(root, &folder).is_err());
            add(root, &folder).unwrap();
            assert_eq!(resolve_folder(root, &folder).unwrap(), folder);
            assert!(resolve_folder(root, root).is_err());
            remove(root, &folder).unwrap();
            assert!(resolve_folder(root, &folder).is_err());
            add(root, &folder).unwrap();
            fs::remove_dir(&folder).unwrap();
            assert!(resolve_folder(root, &folder).is_err());
            assert!(!folder.exists());
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(root, &folder).unwrap();
                assert!(resolve_folder(root, &folder).is_err());
                assert!(resolve_folder(root, &root.canonicalize().unwrap()).is_err());
            }
        }

        #[test]
        fn read_checks_membership_and_changes() {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let folder = root.join("watched");
            fs::create_dir(&folder).unwrap();
            let folder = folder.canonicalize().unwrap();
            let read = || read_script(root, &folder, "same.js");
            fs::write(folder.join("same.js"), "old").unwrap();
            assert!(read().is_err());
            add(root, &folder).unwrap();
            assert_eq!(read().unwrap(), "old");
            assert!(read_script(root, &folder, "../same.js").is_err());
            fs::write(folder.join("same.js"), "changed").unwrap();
            assert_eq!(read().unwrap(), "changed");
            remove(root, &folder).unwrap();
            assert!(read().is_err());
        }
        #[test]
        fn offline_duplicate_and_remove() {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let main = root.join("MyScripts");
            let a = root.join("a");
            let b = root.join("b");
            for p in [&main, &a, &b] {
                fs::create_dir(p).unwrap();
                fs::write(p.join("same.js"), "// original").unwrap();
            }
            profile::toggle(root, "Star").unwrap();
            assert!(add(root, &main).is_err());
            for p in [&a, &a, &b] {
                add(root, p).unwrap();
            }
            let mut idx = Index::default();
            let rows = scan(root, &mut idx).unwrap();
            assert_eq!(rows.len(), 2);
            assert_ne!(rows[0].scripts[0].folder, rows[1].scripts[0].folder);
            fs::rename(&a, root.join("offline")).unwrap();
            let rows = scan(root, &mut idx).unwrap();
            assert!(rows[0].error.is_some());
            assert_eq!(rows[1].scripts.len(), 1);
            assert!(!a.exists());
            for entry in rows {
                remove(root, Path::new(&entry.path)).unwrap();
            }
            assert!(scan(root, &mut idx).unwrap().is_empty());
            assert_eq!(profile::favorites(root).unwrap(), ["star"]);
            assert_eq!(
                fs::read_to_string(b.join("same.js")).unwrap(),
                "// original"
            );
        }
    }
}
