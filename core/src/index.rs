use crate::{
    library::{Library, validate},
    metadata::{Script, parse},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(PartialEq)]
struct Stamp {
    modified: SystemTime,
    size: u64,
    watched: bool,
    #[cfg(unix)]
    identity: (u64, i64, i64),
}
const CAPACITY: usize = 4096;

// Electron sliced local headers by UTF-16 code units. A split surrogate
// cannot close the comment, so truncate at the preceding scalar boundary.
fn local_header(code: &str) -> &str {
    const LIMIT: usize = 4096;
    if code.len() <= LIMIT {
        return code;
    }
    let mut units = 0;
    for (offset, ch) in code.char_indices() {
        units += ch.len_utf16();
        if units > LIMIT {
            return &code[..offset];
        }
    }
    code
}

#[derive(Clone, Copy, PartialEq)]
enum ReadMode {
    Listing,
    Verify,
    Watched,
}

struct Cached {
    stamp: Stamp,
    row: Script,
    seen: bool,
}

#[derive(Default)]
pub struct Index {
    cache: HashMap<PathBuf, Cached>,
    #[cfg(test)]
    reads: usize,
}
impl Index {
    /// Sweep only after visiting all folders sharing this index. A partial
    /// scan (for example a single install check) must not evict other rows.
    pub fn full_scan<T>(&mut self, scan: impl FnOnce(&mut Self) -> T) -> T {
        for entry in self.cache.values_mut() {
            entry.seen = false;
        }
        let result = scan(self);
        self.cache.retain(|_, entry| entry.seen);
        result
    }

    /// A reported write overrides equal size/mtime stamps on coarse filesystems.
    /// Match basenames because watcher paths may lack canonical volume prefixes.
    pub fn invalidate(&mut self, names: Option<&HashSet<String>>) {
        match names {
            None => self.cache.clear(),
            Some(names) if !names.is_empty() => self
                .cache
                .retain(|_, entry| !names.contains(&entry.row.file.to_lowercase())),
            _ => {}
        }
    }

    pub fn local_listing(&mut self, library: &Library) -> io::Result<Vec<Script>> {
        let files = library.list()?;
        self.full_scan(|index| {
            let mut rows = Vec::with_capacity(files.len());
            for file in files {
                match index.entry(library, &file, ReadMode::Listing) {
                    Ok(row) => rows.push(row),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                }
            }
            Ok(rows)
        })
    }

    pub fn scan(
        &mut self,
        library: &Library,
        files: &[String],
        watched: bool,
    ) -> io::Result<Vec<Script>> {
        let mode = if watched {
            ReadMode::Watched
        } else {
            ReadMode::Verify
        };
        files
            .iter()
            .map(|file| self.entry(library, file, mode))
            .collect()
    }
    fn entry(&mut self, library: &Library, file: &str, mode: ReadMode) -> io::Result<Script> {
        let watched = mode == ReadMode::Watched;
        validate(file)?;
        let path = library.0.join(file);
        let stat = fs::symlink_metadata(&path)?;
        if !stat.is_file() {
            return Err(io::Error::other("Expected a regular script file"));
        }
        let stamp = Stamp {
            modified: stat.modified()?,
            size: stat.len(),
            watched,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (stat.ino(), stat.ctime(), stat.ctime_nsec())
            },
        };
        if let Some(entry) = self.cache.get_mut(&path) {
            if entry.stamp == stamp {
                entry.seen = true;
                return Ok(entry.row.clone());
            }
            self.cache.remove(&path);
        }
        let row = |header: &str, revision: String| Script {
            revision,
            file: file.to_owned(),
            info: parse(header, file),
            size: stamp.size,
            modified: stamp
                .modified
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            folder: watched.then(|| library.0.to_string_lossy().into_owned()),
        };
        let mut bytes = Vec::new();
        let mut digest = Sha256::new();
        if let Err(error) = library.open_script(file).and_then(|mut input| {
            // Retain only the header for local metadata. Stream any remaining
            // bytes into the digest so edits past the header cannot go unnoticed.
            input
                .by_ref()
                .take(if watched { u64::MAX } else { 16384 })
                .read_to_end(&mut bytes)?;
            digest.update(&bytes);
            if stamp.size > bytes.len() as u64 {
                io::copy(&mut input, &mut digest)?;
            }
            Ok(())
        }) {
            // Only the local list may fall back to the filename. Never cache
            // this placeholder or use it for an operation on a selected file.
            if mode == ReadMode::Listing && error.kind() != io::ErrorKind::NotFound {
                return Ok(row("", String::new()));
            }
            return Err(error);
        }
        #[cfg(test)]
        {
            self.reads += 1;
        }
        let code = String::from_utf8_lossy(&bytes);
        let item = row(
            if watched { &code } else { local_header(&code) },
            format!("{:x}", digest.finalize()),
        );
        if self.cache.len() < CAPACITY {
            self.cache.insert(
                path,
                Cached {
                    stamp,
                    row: item.clone(),
                    seen: true,
                },
            );
        }
        Ok(item)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn unreadable_local_header_does_not_hide_other_scripts_or_allow_mutation() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let path = lib.0.join("locked.js");
        fs::write(&path, "/**name: Hidden*/").unwrap();
        fs::write(lib.0.join("other.js"), "/**name: Visible*/").unwrap();
        let permissions = fs::metadata(&path).unwrap().permissions();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        // Privileged CI containers may still have read access.
        if fs::File::open(&path).is_ok() {
            fs::set_permissions(&path, permissions).unwrap();
            return;
        }
        let mut index = Index::default();
        let rows = index.local_listing(&lib).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].info.name, "locked");
        assert_eq!(rows[1].info.name, "Visible");
        assert!(!index.cache.contains_key(&path));
        assert!(index.scan(&lib, &["locked.js".into()], false).is_err());
        assert!(index.scan(&lib, &["locked.js".into()], true).is_err());
        assert!(lib.install_revision(&rows[0]).is_err());
        assert!(
            lib.remove(&rows[0], |_| panic!("unexpected trash request"))
                .is_err()
        );
        fs::set_permissions(&path, permissions).unwrap();
        assert_eq!(index.local_listing(&lib).unwrap()[0].info.name, "Hidden");
    }

    #[test]
    fn local_header_limit_counts_utf16_units_and_preserves_watched_headers() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let files = ["a.js".to_owned()];
        let name = "🍏".repeat(2042);
        let exact = format!("/**name: {name}x*/");
        assert_eq!(exact.encode_utf16().count(), 4096);
        assert_eq!(local_header(&format!("{exact}more")), exact);
        assert_eq!(local_header(&format!("{}🍏", "a".repeat(4095))).len(), 4095);
        let longer = format!("{name}xy");
        fs::write(lib.0.join("a.js"), format!("/**name: {longer}*/")).unwrap();
        let mut index = Index::default();
        assert_eq!(index.scan(&lib, &files, false).unwrap()[0].info.name, "a");
        assert_eq!(index.scan(&lib, &files, true).unwrap()[0].info.name, longer);
    }

    #[test]
    fn watched_folders_share_one_sweep_even_with_identical_filenames() {
        use crate::watched::native::{add, remove, scan};
        let root = tempfile::tempdir().unwrap();
        let mut index = Index::default();
        for folder in ["a", "b"] {
            let path = root.path().join(folder);
            fs::create_dir(&path).unwrap();
            fs::write(path.join("same.js"), format!("/**name: {folder}*/")).unwrap();
            add(root.path(), &path).unwrap();
        }
        for _ in 0..2 {
            let folders = scan(root.path(), &mut index).unwrap();
            let names = folders
                .iter()
                .map(|f| f.scripts[0].info.name.as_str())
                .collect::<HashSet<_>>();
            assert_eq!(names, HashSet::from(["a", "b"]));
            assert_eq!(index.reads, 2);
        }
        remove(root.path(), &root.path().join("a").canonicalize().unwrap()).unwrap();
        scan(root.path(), &mut index).unwrap();
        assert_eq!(index.cache.len(), 1);
        assert_eq!(index.reads, 2);
    }

    #[test]
    fn large_library_keeps_hot_metadata_across_scans() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let files = (0..4097).map(|i| format!("{i}.js")).collect::<Vec<_>>();
        for file in &files {
            fs::write(lib.0.join(file), "/**name: Grid*/").unwrap();
        }
        let mut index = Index::default();
        let scan = |index: &mut Index| {
            index
                .full_scan(|idx| idx.scan(&lib, &files, false))
                .unwrap()
        };
        scan(&mut index);
        let before = index.reads;
        scan(&mut index);
        assert_eq!(index.reads - before, 1);
        assert_eq!(index.cache.len(), CAPACITY);
        fs::write(lib.0.join(&files[0]), "/**name: Updated*/").unwrap();
        assert_eq!(scan(&mut index)[0].info.name, "Updated");
        let before = index.reads;
        scan(&mut index);
        assert_eq!(index.reads - before, 1);
        index
            .full_scan(|idx| idx.scan(&lib, &files[..2], false))
            .unwrap();
        assert_eq!(index.cache.len(), 2);
    }

    #[test]
    fn same_stamp_body_edit_invalidates_review_but_touch_is_not_an_edit() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let path = lib.0.join("Demo.js");
        let body = " ".repeat(20_000);
        fs::write(&path, format!("{body}one")).unwrap();
        let mut index = Index::default();
        let mut edits = crate::reconcile::Edits::default();
        let titles = ["Demo".into()];
        let first = index.local_listing(&lib).unwrap();
        assert!(edits.compare(&first, &[], &titles).is_empty());

        let stamp = fs::metadata(&path).unwrap().modified().unwrap();
        let handle = fs::File::options().write(true).open(&path).unwrap();
        handle
            .set_modified(stamp - std::time::Duration::from_secs(10))
            .unwrap();
        let touched = index.local_listing(&lib).unwrap();
        assert_ne!(first[0].modified, touched[0].modified);
        assert!(edits.compare(&touched, &[], &titles).is_empty());
        handle.set_modified(stamp).unwrap();
        let restored = index.local_listing(&lib).unwrap();
        assert_eq!(restored, first);
        assert!(edits.compare(&restored, &[], &titles).is_empty());

        fs::write(&path, format!("{body}two")).unwrap();
        handle.set_modified(stamp).unwrap();
        index.invalidate(Some(&HashSet::from(["demo.js".into()])));
        let changed = index.local_listing(&lib).unwrap();
        assert_eq!(changed[0].modified, first[0].modified);
        assert_eq!(changed[0].info, first[0].info);
        assert_ne!(changed, first);
        assert_eq!(edits.compare(&changed, &[], &titles), changed);
        assert!(lib.install_revision(&first[0]).is_err());
        assert!(
            lib.remove(&first[0], |_| panic!("unexpected trash"))
                .is_err()
        );
        assert!(lib.install_revision(&changed[0]).is_ok());
    }

    #[test]
    fn reported_write_overrides_a_matching_stamp_without_flushing_other_rows() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let files = ["Demo.js".to_string(), "other.js".to_string()];
        for file in &files {
            lib.save(file, "/**name: Old\nversion: 1*/", None).unwrap();
        }
        let mut index = Index::default();
        index.scan(&lib, &files, false).unwrap();
        let path = lib.0.join(&files[0]);
        let old = index.cache.remove(&path).unwrap();
        let text = "/**name: New\nversion: 2*/";
        fs::write(&path, text).unwrap();
        // Simulate an unchanged filesystem stamp even on high-resolution Unix volumes.
        index.scan(&lib, &files, false).unwrap();
        index.cache.get_mut(&path).unwrap().row = old.row;
        let before = index.reads;
        index.invalidate(Some(&HashSet::from(["demo.js".into()])));
        let rows = index.scan(&lib, &files, false).unwrap();
        assert_eq!(index.reads, before + 1);
        assert_eq!(rows[0].info.name, "New");
        assert_eq!(rows[0].info.version, "2");
        assert_eq!(lib.read(&files[0]).unwrap(), text);
        index.invalidate(None);
        assert!(index.cache.is_empty());
    }

    #[test]
    fn cache_in_order_refresh_and_disappear() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path()).unwrap();
        let files = (0..25).map(|i| format!("{i}.js")).collect::<Vec<_>>();
        for file in &files {
            library.save(file, file, None).unwrap();
        }
        let mut index = Index::default();
        let first = index.scan(&library, &files, false).unwrap();
        assert_eq!(
            first.iter().map(|s| s.file.clone()).collect::<Vec<_>>(),
            files
        );
        assert_eq!(index.scan(&library, &files, false).unwrap(), first);
        assert_eq!(index.reads, 25);
        library
            .save(&files[7], "/**description: updated*/", Some(&files[7]))
            .unwrap();
        assert_eq!(
            index.scan(&library, &files, false).unwrap()[7]
                .info
                .description,
            "updated"
        );
        assert_eq!(index.reads, 26);
        assert_eq!(
            index.scan(&library, &files[7..8], true).unwrap()[0]
                .folder
                .as_deref(),
            dir.path().canonicalize().unwrap().to_str()
        );
        fs::remove_file(dir.path().join(&files[7])).unwrap();
        assert_eq!(
            index.scan(&library, &files, false).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
