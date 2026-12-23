//! Track edits across complete disk snapshots. No new file or rename can
//! become an automatic installation candidate.
use crate::{
    metadata::{Script, stem},
    watched::Folder,
};
use std::collections::{HashMap, HashSet};

/// Preserve collisions even when the visible library deduplicates titles.
/// A filename match may rule out a comparison but never authorize one.
pub struct TitleIndex<'a>(HashMap<String, Option<&'a str>>);

impl<'a> TitleIndex<'a> {
    pub fn new(titles: impl Iterator<Item = &'a str>) -> Self {
        let mut entries = HashMap::new();
        for title in titles {
            entries
                .entry(stem(title))
                .and_modify(|v| *v = None)
                .or_insert(Some(title));
        }
        Self(entries)
    }

    pub fn identifies(&self, file: &str, title: &str) -> bool {
        let name = stem(title);
        let filename = stem(file);
        !name.is_empty()
            && !filename.is_empty()
            && self.0.get(&name) == Some(&Some(title))
            && (name == filename || !self.0.contains_key(&filename))
    }
}

type Key = (Option<String>, String);

#[derive(Default)]
pub struct Edits {
    previous: HashMap<Key, Script>,
    edited: HashSet<Key>,
}

impl Edits {
    pub fn compare(
        &mut self,
        local: &[Script],
        folders: &[Folder],
        titles: &[String],
    ) -> Vec<Script> {
        let mut next = HashMap::new();
        let mut names = HashMap::<String, usize>::new();
        for item in local.iter().chain(folders.iter().flat_map(|d| &d.scripts)) {
            let key = (item.folder.clone(), item.file.clone());
            if let Some(old) = self.previous.get(&key) {
                if old.info.name != item.info.name
                    || old.revision.is_empty()
                    || item.revision.is_empty()
                {
                    self.edited.remove(&key);
                } else if item.revision != old.revision || item.size != old.size {
                    self.edited.insert(key.clone());
                }
            }
            for alias in aliases(item) {
                *names.entry(alias).or_default() += 1;
            }
            next.insert(key, item.clone());
        }
        self.edited.retain(|key| next.contains_key(key));
        self.previous = next;
        if self.edited.is_empty() || folders.iter().any(|d| d.error.is_some()) {
            return vec![];
        }
        let index = TitleIndex::new(titles.iter().map(String::as_str));
        self.edited
            .iter()
            .filter_map(|key| {
                let item = &self.previous[key];
                let keys = aliases(item);
                if keys.iter().any(|k| k.is_empty() || names[k] != 1) {
                    return None;
                }
                index
                    .identifies(&item.file, &item.info.name)
                    .then(|| item.clone())
            })
            .collect()
    }
}

fn aliases(item: &Script) -> HashSet<String> {
    HashSet::from([stem(&item.file), stem(&item.info.name)])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(file: &str, title: &str, time: u64) -> Script {
        let mut s = Script {
            file: file.into(),
            modified: time,
            revision: time.to_string(),
            ..Default::default()
        };
        s.info.name = title.into();
        s
    }
    #[test]
    fn only_existing_unique_unchanged_titles_are_compared() {
        let mut edits = Edits::default();
        let titles = ["Grid".into()];
        let first = row("layout.js", "Grid", 1);
        let second = row("layout.js", "Grid", 2);
        let files = std::slice::from_ref(&second);
        assert!(edits.compare(&[first], &[], &titles).is_empty());
        assert_eq!(edits.compare(files, &[], &titles), files);
        for remote in [
            vec![],
            vec!["grid".into()],
            vec!["Grid".into(), "Layout".into()],
            vec!["Grid".into(), "Grid".into()],
        ] {
            assert!(edits.compare(files, &[], &remote).is_empty());
        }
        let mut folder = Folder {
            path: "extra".into(),
            error: Some("offline".into()),
            ..Default::default()
        };
        assert!(edits.compare(files, &[folder.clone()], &titles).is_empty());
        folder.error = None;
        folder.scripts.push(row("grid.js", "Other", 1));
        assert!(edits.compare(files, &[folder], &titles).is_empty());
        assert!(
            edits
                .compare(&[row("layout.js", "New", 3)], &[], &["New".into()])
                .is_empty()
        );
        assert!(edits.compare(&[], &[], &titles).is_empty());
        assert!(edits.compare(files, &[], &titles).is_empty());
    }
    #[test]
    fn watched_paths_do_not_carry_edits_across_folders() {
        let mut edits = Edits::default();
        let mut script = row("one.js", "One", 1);
        script.folder = Some("a".into());
        let mut folder = Folder {
            scripts: vec![script],
            ..Default::default()
        };
        let titles = ["One".into()];
        assert!(edits.compare(&[], &[folder.clone()], &titles).is_empty());
        folder.scripts[0].size = 8;
        assert_eq!(
            edits.compare(&[], &[folder.clone()], &titles),
            folder.scripts
        );
        folder.scripts[0].folder = Some("b".into());
        assert!(edits.compare(&[], &[folder], &titles).is_empty());
    }
}
