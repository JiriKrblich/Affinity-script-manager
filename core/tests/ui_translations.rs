use asm_core::language::CATALOGS;
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[test]
fn english_covers_ui_keys() {
    fn visit(path: &Path, pattern: &Regex, keys: &mut BTreeSet<String>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, pattern, keys);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                for cap in pattern.captures_iter(&text) {
                    let key = &cap[1];
                    if key.contains('.') {
                        keys.insert(key.to_owned());
                    } else if path.ends_with("health.rs") {
                        keys.insert(format!("affinityStatus.{key}"));
                    }
                }
            }
        }
    }

    let english: BTreeMap<String, String> = serde_json::from_str(CATALOGS[0].1).unwrap();
    let mut keys = BTreeSet::new();
    let pattern = Regex::new(r#"\bt\(\s*"([a-zA-Z0-9.]+)""#).unwrap();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src"),
        &pattern,
        &mut keys,
    );
    assert!(keys.len() > 100, "UI scan found only {} keys", keys.len());
    let missing: Vec<_> = keys
        .iter()
        .filter(|key| {
            english
                .get(*key)
                .is_none_or(|value| value.trim().is_empty())
        })
        .collect();
    assert!(
        missing.is_empty(),
        "Missing or empty English translations: {missing:?}"
    );
}

#[test]
fn release_prompt_names_the_version_in_every_language() {
    for (locale, json) in CATALOGS {
        let translations: BTreeMap<String, String> = serde_json::from_str(json).unwrap();
        assert_eq!(
            translations["release.prompt"].matches("{version}").count(),
            1,
            "{locale}"
        );
    }
}
