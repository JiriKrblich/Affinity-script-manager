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
                    keys.insert(cap[1].to_owned());
                }
            }
        }
    }

    let english: BTreeMap<String, String> = serde_json::from_str(CATALOGS[0].1).unwrap();
    let mut keys = BTreeSet::new();
    // Include keys stored in tables, conditional branches and menu descriptors.
    // Direct calls must also be checked when the namespace itself is misspelled.
    let namespaces = english
        .keys()
        .filter_map(|key| key.split_once('.').map(|(prefix, _)| regex::escape(prefix)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join("|");
    let pattern = Regex::new(&format!(r#""((?:{namespaces})\.[a-zA-Z0-9.]+)""#)).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src");
    visit(
        &root,
        &Regex::new(r#"\bt\(\s*"([a-zA-Z0-9.]+)""#).unwrap(),
        &mut keys,
    );
    visit(&root, &pattern, &mut keys);
    assert!(keys.len() > 250, "UI scan found only {} keys", keys.len());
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
