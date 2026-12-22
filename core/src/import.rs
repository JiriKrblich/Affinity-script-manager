use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub file: String,
    pub name: String,
    pub description: String,
    pub category: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Outcome {
    Saved,
    Exists,
    Failed(String),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub file: String,
    pub outcome: Outcome,
}
#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use super::*;
    use crate::{
        archive::{MAX_ARCHIVE, decode},
        library::Library,
        metadata,
    };
    use std::{
        fs,
        io::{ErrorKind, Read},
        path::{Path, PathBuf},
    };

    struct Draft {
        item: Item,
        code: String,
    }
    pub struct Batch(Vec<Draft>);
    impl Batch {
        pub fn read(paths: Vec<PathBuf>) -> Result<Self, String> {
            if paths.is_empty() || paths.len() > 1000 {
                return Err("Invalid selection size".into());
            }
            let mut drafts = Vec::new();
            let mut total = 0;
            for path in paths {
                let label = path.file_name().unwrap_or_default().to_string_lossy();
                for draft in import(&path).map_err(|e| format!("{label} — {e}"))? {
                    total += draft.code.len()
                        + draft.item.name.len()
                        + draft.item.description.len()
                        + draft.item.category.len();
                    if total > 64 * 1024 * 1024 || drafts.len() >= 1000 {
                        return Err("Select fewer scripts at once".into());
                    }
                    drafts.push(draft);
                }
            }
            if drafts.is_empty() {
                return Err("No scripts".into());
            }
            Ok(Self(drafts))
        }
        pub fn items(&self) -> Vec<Item> {
            self.0.iter().map(|d| d.item.clone()).collect()
        }
        pub fn draft(&self, index: usize) -> Option<(&str, &str)> {
            self.0
                .get(index)
                .map(|d| (d.item.file.as_str(), d.code.as_str()))
        }
        pub fn save(&self, lib: &Library, selection: &[usize]) -> Result<Vec<Report>, String> {
            if selection.is_empty()
                || selection.windows(2).any(|w| w[0] >= w[1])
                || selection.last().is_some_and(|&i| i >= self.0.len())
            {
                return Err("Invalid script selection".into());
            }
            Ok(selection
                .iter()
                .map(|&i| {
                    let d = &self.0[i];
                    let outcome = match lib.save(&d.item.file, &d.code, None) {
                        Ok(()) => Outcome::Saved,
                        Err(e) if e.kind() == ErrorKind::AlreadyExists => Outcome::Exists,
                        Err(e) => Outcome::Failed(e.to_string()),
                    };
                    Report {
                        file: d.item.file.clone(),
                        outcome,
                    }
                })
                .collect())
        }
    }
    fn import(path: &Path) -> Result<Vec<Draft>, String> {
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "js" | "afscript" | "afscripts")
            || !fs::symlink_metadata(path).is_ok_and(|s| s.is_file())
        {
            return Err("Unsupported file".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(MAX_ARCHIVE as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > MAX_ARCHIVE {
            return Err("File exceeds 16 MiB".into());
        }
        if ext == "js" {
            let file = format!(
                "{}.js",
                path.file_stem()
                    .and_then(|v| v.to_str())
                    .ok_or("Invalid filename")?
            );
            let code = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            let info = metadata::parse(&code, &file);
            return Ok(vec![Draft {
                item: Item {
                    file,
                    name: info.name,
                    description: info.description,
                    category: String::new(),
                },
                code,
            }]);
        }
        let archive = decode(&bytes, ext == "afscripts").ok_or("Invalid Affinity archive")?;
        let field = |s: &str| {
            s.replace(['\n', '\r', '\u{2028}', '\u{2029}'], " ")
                .replace("*/", "* /")
        };
        let mut drafts = Vec::new();
        let mut size = 0;
        for s in archive.scripts {
            size += archive.category.len() + s.name.len() + s.description.len() + s.code.len();
            if size > 64 * 1024 * 1024 {
                return Err("Collection metadata too large".into());
            }
            let code = format!(
                "/**\n * name: {}\n * description: {}\n */\n\n{}",
                field(&s.name),
                field(&s.description),
                s.code
            );
            let file = format!("{}.js", metadata::stem(&s.name));
            drafts.push(Draft {
                item: Item {
                    file,
                    name: s.name,
                    description: s.description,
                    category: archive.category.clone(),
                },
                code,
            });
        }
        Ok(drafts)
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        fn fixture() -> PathBuf {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/collection.afscripts")
        }
        #[test]
        fn subset_order_and_duplicates() {
            let root = tempfile::tempdir().unwrap();
            let lib = Library::open(root.path()).unwrap();
            let inputs = tempfile::tempdir().unwrap();
            let raw = inputs.path().join("Mixed.JS");
            fs::write(&raw, "// license\n// raw").unwrap();
            let batch = Batch::read(vec![fixture(), raw]).unwrap();
            assert_eq!(batch.items()[0].name, "Příliš žlutý");
            assert!(
                batch
                    .draft(0)
                    .unwrap()
                    .1
                    .ends_with(r#"throw Error("+ltit +gfnC");"#)
            );
            assert_eq!(batch.items()[1].file, "hello.js");
            for bad in [&[0, 3][..], &[0, 0], &[], &[1, 0]] {
                assert!(batch.save(&lib, bad).is_err());
            }
            assert!(!root.path().join("hello.js").exists());
            lib.save("hello.js", "old", None).unwrap();
            let result = batch.save(&lib, &[1, 2]).unwrap();
            assert!(matches!(result[0].outcome, Outcome::Exists));
            assert_eq!(lib.read("hello.js").unwrap(), "old");
            assert!(!root.path().join(&batch.items()[0].file).exists());
            assert_eq!(lib.read("Mixed.js").unwrap(), "// license\n// raw");
            assert_eq!(batch.draft(2).unwrap().1, "// license\n// raw");
        }
        #[test]
        #[ignore = "requires original exports in ASM_SAMPLE_DIR"]
        fn original_batch() {
            let root = tempfile::tempdir().unwrap();
            let lib = Library::open(root.path()).unwrap();
            let dir = PathBuf::from(std::env::var_os("ASM_SAMPLE_DIR").unwrap());
            let paths = [
                dir.join("Export JPEG with File Size Limit.afscript"),
                dir.join("Examples.afscripts"),
            ];
            let before = paths.each_ref().map(|p| fs::read(p).unwrap());
            let batch = Batch::read(paths.to_vec()).unwrap();
            let selection = (0..batch.items().len()).collect::<Vec<_>>();
            assert!(selection.len() > 2);
            let results = batch.save(&lib, &selection).unwrap();
            for (i, row) in results.iter().enumerate() {
                assert!(matches!(row.outcome, Outcome::Saved), "{row:?}");
                assert_eq!(lib.read(&row.file).unwrap(), batch.draft(i).unwrap().1);
            }
            assert!(
                batch
                    .save(&lib, &selection)
                    .unwrap()
                    .iter()
                    .all(|r| matches!(r.outcome, Outcome::Exists))
            );
            assert_eq!(before, paths.each_ref().map(|p| fs::read(p).unwrap()));
            println!("{} scripts saved and skipped on repeat", selection.len());
        }
    }
}
