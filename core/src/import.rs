use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub file: String,
    pub name: String,
    pub description: String,
    pub category: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fields {
    pub name: String,
    pub description: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Outcome {
    Saved,
    Exists,
    Failed(String),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub revision: String,
    pub name: String,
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

    fn field(s: &str) -> String {
        s.replace(['\n', '\r', '\u{2028}', '\u{2029}'], " ")
            .replace("*/", "* /")
    }

    fn with_header(code: &str, name: &str, description: &str) -> String {
        let newline = if code.contains("\r\n") { "\r\n" } else { "\n" };
        let start = code.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let mut out = String::with_capacity(code.len() + name.len() + description.len() + 50);
        let mut fields = [("name", name), ("description", description)];
        if let Some((header, body)) = start.strip_prefix("/**").and_then(|s| s.split_once("*/")) {
            out.push_str(&code[..code.len() - start.len()]);
            out.push_str("/**");
            for line in header.split_inclusive(metadata::LINE_BREAKS) {
                let content = metadata::field_content(line);
                if let Some((key, _)) = content.split_once(':')
                    && let Some((label, value)) = fields
                        .iter_mut()
                        .find(|(k, _)| !k.is_empty() && k.eq_ignore_ascii_case(key))
                {
                    out.push_str(&line[..line.len() - content.len() + key.len() + 1]);
                    out.push(' ');
                    out.push_str(value);
                    // split_inclusive treats CR and LF separately. Preserve
                    // each delimiter exactly, including mixed line endings.
                    out.push_str(&line[line.trim_end_matches(metadata::LINE_BREAKS).len()..]);
                    *label = "";
                } else {
                    out.push_str(line);
                }
            }
            for (key, value) in fields {
                if !key.is_empty() && !value.is_empty() {
                    out.push_str(&format!("{newline} * {key}: {value}{newline} "));
                }
            }
            out.push_str("*/");
            out.push_str(body);
        } else {
            let bom = if code.starts_with('\u{feff}') {
                "\u{feff}"
            } else {
                ""
            };
            out.push_str(&format!("{bom}/**{newline} * name: {name}{newline} * description: {description}{newline} */{newline}{newline}"));
            out.push_str(&code[bom.len()..]);
        }
        out
    }

    #[derive(Clone)]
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
        pub fn edited(&self, fields: Fields) -> Result<Self, String> {
            let [draft] = self.0.as_slice() else {
                return Err("Editing requires one script".into());
            };
            let name = field(fields.name.trim());
            let description = field(fields.description.trim());
            if name.is_empty() || draft.code.trim().is_empty() {
                return Err("Missing title or script".into());
            }
            let file = if name == draft.item.name {
                draft.item.file.clone()
            } else {
                format!("{}.js", metadata::stem(&name))
            };
            crate::library::validate(&file).map_err(|e| e.to_string())?;
            let mut draft = draft.clone();
            if name != draft.item.name || description != draft.item.description {
                draft.code = with_header(&draft.code, &name, &description);
                draft.item.file = file;
                draft.item.name = name;
                draft.item.description = description;
            }
            Ok(Self(vec![draft]))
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
                        revision: crate::library::revision(&d.code),
                        name: d.item.name.clone(),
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
        fn edit_single_import_preserves_code_and_licenses() {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("Original.js");
            let body = "\r\n// license\r\nconsole.log('č');\r\n";
            for header in [
                "",
                "/**\r\n * Name: First\r\n * description: old\r\n * version: 2\r\n * author: A\r\n */",
                "/**\r * Name: First\r * description: old\r * version: 2\r * author: A\r */",
                "/**name: First\u{2028}description: old\u{2029}version: 2\nauthor: A*/",
                "/****name: license\n * version: 2\n * author: A\n */",
            ] {
                let original = format!("\u{feff}{header}{body}");
                fs::write(&input, &original).unwrap();
                let batch = Batch::read(vec![input.clone()]).unwrap();
                let batch = batch
                    .edited(Fields {
                        name: "New Title".into(),
                        description: "Test */\nline".into(),
                    })
                    .unwrap();
                let (file, code) = batch.draft(0).unwrap();
                assert_eq!(file, "new-title.js");
                assert!(code.starts_with('\u{feff}') && code.ends_with(body));
                if header.contains("license") {
                    assert!(code.contains("****name: license"));
                }
                let meta = metadata::parse(code, file);
                assert_eq!(meta.name, "New Title");
                assert_eq!(meta.description, "Test * / line");
                if !header.is_empty() {
                    assert_eq!((meta.author.as_str(), meta.version.as_str()), ("A", "2"));
                }
                assert_eq!(fs::read_to_string(&input).unwrap(), original);
                let batch = batch
                    .edited(Fields {
                        name: "New Title".into(),
                        description: String::new(),
                    })
                    .unwrap();
                assert_eq!(
                    metadata::parse(batch.draft(0).unwrap().1, "new-title.js").description,
                    ""
                );
            }
        }
        #[test]
        fn rename_after_conflict_does_not_change_the_source_or_existing_copy() {
            let inputs = tempfile::tempdir().unwrap();
            let root = tempfile::tempdir().unwrap();
            let lib = Library::open(root.path()).unwrap();
            let path = inputs.path().join("Script.js");
            let code = "/** @license MIT */\nconst answer = 42;";
            fs::write(&path, code).unwrap();
            let original = Batch::read(vec![path.clone()]).unwrap();
            let fields = |name: &str| Fields {
                name: name.into(),
                description: "added".into(),
            };
            assert!(original.edited(fields("   ")).is_err());
            assert!(original.edited(fields("NUL")).is_err());
            assert!(
                Batch::read(vec![fixture()])
                    .unwrap()
                    .edited(fields("Test"))
                    .is_err()
            );
            lib.save("duplicate.js", "keep", None).unwrap();
            let first = original.edited(fields("Duplicate")).unwrap();
            assert!(matches!(
                first.save(&lib, &[0]).unwrap()[0].outcome,
                Outcome::Exists
            ));
            let retry = original.edited(fields("My Script")).unwrap();
            let rows = retry.save(&lib, &[0]).unwrap();
            assert!(matches!(rows[0].outcome, Outcome::Saved));
            let saved = lib.read(&rows[0].file).unwrap();
            assert_eq!(rows[0].name, "My Script");
            assert!(saved.contains("@license MIT"));
            assert_eq!(metadata::parse(&saved, &rows[0].file).description, "added");
            assert_eq!(lib.read("duplicate.js").unwrap(), "keep");
            assert_eq!(fs::read_to_string(path).unwrap(), code);
        }
        #[test]
        #[ignore = "requires original export in ASM_SAMPLE_DIR"]
        fn edited_native_export_preserves_original_script_body() {
            let dir = PathBuf::from(std::env::var_os("ASM_SAMPLE_DIR").unwrap());
            let path = dir.join("Export JPEG with File Size Limit.afscript");
            let bytes = fs::read(&path).unwrap();
            let archive = decode(&bytes, false).unwrap();
            let batch = Batch::read(vec![path.clone()]).unwrap();
            let edited = batch
                .edited(Fields {
                    name: "JPEG copy".into(),
                    description: "Test".into(),
                })
                .unwrap();
            let (file, code) = edited.draft(0).unwrap();
            assert_eq!(file, "jpeg-copy.js");
            assert!(code.ends_with(&archive.scripts[0].code));
            assert_eq!(metadata::parse(code, file).name, "JPEG copy");
            assert_eq!(fs::read(path).unwrap(), bytes);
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
