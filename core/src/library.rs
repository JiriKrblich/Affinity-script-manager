//! An editor library is rooted at a directory chosen by the native application.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub struct Library(pub(crate) PathBuf);

pub(crate) fn validate(file: &str) -> io::Result<()> {
    let stem = file.strip_suffix(".js").unwrap_or("");
    let device = stem
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if stem.trim().is_empty()
        || file.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || file.chars().any(char::is_control)
        || file.len() > 255
        || matches!(device.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        || (device.len() == 4
            && (device.starts_with("LPT") || device.starts_with("COM"))
            && device.as_bytes()[3].is_ascii_digit())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid JavaScript filename",
        ));
    }
    Ok(())
}

impl Library {
    pub fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        if !fs::symlink_metadata(root)?.is_dir() {
            return Err(io::Error::other("Expected a script directory"));
        }
        Ok(Self(root.canonicalize()?))
    }

    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut files = vec![];
        for entry in fs::read_dir(&self.0)? {
            let item = entry?;
            if !item.file_type()?.is_file() {
                continue;
            }
            if let Ok(name) = item.file_name().into_string()
                && validate(&name).is_ok()
            {
                files.push(name);
            }
        }
        files.sort_by_cached_key(|s| s.to_lowercase());
        Ok(files)
    }
    pub fn read(&self, file: &str) -> io::Result<String> {
        validate(file)?;
        let path = self.0.join(file);
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(io::Error::other("Expected a regular script file"));
        }
        fs::read_to_string(path)
    }

    /// The original source is required for replacements. Never recreate a removed script.
    pub fn save(&self, file: &str, code: &str, original: Option<&str>) -> io::Result<()> {
        validate(file)?;
        let path = self.0.join(file);
        let mut temp = NamedTempFile::new_in(&self.0)?;
        temp.write_all(code.as_bytes())?;
        temp.as_file().sync_all()?;
        if let Some(expected) = original {
            if self.read(file)? != expected {
                return Err(io::Error::other(
                    "File changed on disk. Reload or save a copy.",
                ));
            }
            temp.as_file()
                .set_permissions(fs::metadata(&path)?.permissions())?;
            temp.persist(path)?;
        } else {
            temp.persist_noclobber(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_files_and_stale_edits_do_not_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        lib.save("Grid.js", "one", None).unwrap();
        assert_eq!(
            lib.save("Grid.js", "new", None).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        lib.save("Grid.js", "two", Some("one")).unwrap();
        assert!(lib.save("Grid.js", "three", Some("one")).is_err());
        assert_eq!(lib.read("Grid.js").unwrap(), "two");
        assert_eq!(lib.list().unwrap(), ["Grid.js"]);
        fs::remove_file(d.path().join("Grid.js")).unwrap();
        assert!(lib.save("Grid.js", "four", Some("two")).is_err());
        assert!(lib.list().unwrap().is_empty());
    }
    #[test]
    fn paths_are_single_script_names() {
        for name in [
            ".js", "../x.js", "a/b.js", "a\\b.js", "C:x.js", "file.txt", "NUL.js", "com1.js",
            "foo\0.js",
        ] {
            assert!(validate(name).is_err(), "{name}");
        }
        assert!(validate("Příklad 東京.js").is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn ignore_symbolic_links() {
        let d = tempfile::tempdir().unwrap();
        let lib = Library::open(d.path()).unwrap();
        fs::write(d.path().join("data"), "private").unwrap();
        std::os::unix::fs::symlink("data", d.path().join("alias.js")).unwrap();
        assert!(lib.list().unwrap().is_empty());
        assert!(lib.read("alias.js").is_err());
        assert!(lib.save("alias.js", "x", None).is_err());
        assert!(lib.save("alias.js", "x", Some("private")).is_err());
        assert_eq!(
            fs::read_to_string(d.path().join("data")).unwrap(),
            "private"
        );
    }
}
