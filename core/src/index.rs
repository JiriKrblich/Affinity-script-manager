use crate::{
    library::{Library, validate},
    metadata::{Script, parse},
};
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
#[derive(Default)]
pub struct Index {
    cache: HashMap<PathBuf, (Stamp, Script)>,
    #[cfg(test)]
    reads: usize,
}
impl Index {
    /// A reported write overrides equal size/mtime stamps on coarse filesystems.
    /// Match basenames because watcher paths may lack canonical volume prefixes.
    pub fn invalidate(&mut self, names: Option<&HashSet<String>>) {
        match names {
            None => self.cache.clear(),
            Some(names) if !names.is_empty() => self
                .cache
                .retain(|_, (_, row)| !names.contains(&row.file.to_lowercase())),
            _ => {}
        }
    }

    pub fn scan(
        &mut self,
        library: &Library,
        files: &[String],
        watched: bool,
    ) -> io::Result<Vec<Script>> {
        files
            .iter()
            .map(|file| self.entry(library, file, watched))
            .collect()
    }
    fn entry(&mut self, library: &Library, file: &str, watched: bool) -> io::Result<Script> {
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
        if let Some((old, meta)) = self.cache.get(&path)
            && old == &stamp
        {
            return Ok(meta.clone());
        }
        let mut bytes = Vec::new();
        fs::File::open(&path)?
            .take(if watched { u64::MAX } else { 16384 })
            .read_to_end(&mut bytes)?;
        #[cfg(test)]
        {
            self.reads += 1;
        }
        let code = String::from_utf8_lossy(&bytes);
        let header = if watched {
            &code[..]
        } else {
            &code[..code.char_indices().nth(4096).map_or(code.len(), |i| i.0)]
        };
        let item = Script {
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
        if self.cache.len() >= 4096 {
            self.cache.clear();
        }
        self.cache.insert(path, (stamp, item.clone()));
        Ok(item)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
        index.cache.get_mut(&path).unwrap().1 = old.1;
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
        assert!(
            index.scan(&library, &files[7..8], true).unwrap()[0]
                .folder
                .is_some()
        );
        fs::remove_file(dir.path().join(&files[7])).unwrap();
        assert!(index.scan(&library, &files, false).is_err());
    }
}
