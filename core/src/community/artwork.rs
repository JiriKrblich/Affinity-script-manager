//! Display metadata only. Update eligibility belongs to updates::Plan.
use super::Catalog;
use crate::metadata::{Script, stem};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub image: String,
    pub author: String,
    pub description: String,
    pub category: String,
}

#[derive(Default, PartialEq, Eq)]
pub struct Artwork(HashMap<String, Option<Card>>);

impl Artwork {
    pub fn new(catalog: &Catalog) -> Self {
        let mut map = HashMap::new();
        for entry in &catalog.entries {
            map.entry(stem(&entry.name))
                .and_modify(|slot| *slot = None)
                .or_insert_with(|| {
                    entry.problem.is_none().then(|| Card {
                        image: entry.image.clone(),
                        author: entry.author.clone(),
                        category: entry.category.clone(),
                        description: entry.description.clone(),
                    })
                });
        }
        Self(map)
    }

    pub fn get(&self, script: &Script) -> Option<&Card> {
        let key = stem(&script.info.name);
        if key != stem(&script.file) || !key.bytes().any(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        self.0.get(&key)?.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::community::Entry;

    #[test]
    fn ambiguous_or_mismatched_names_do_not_borrow_previews() {
        let mut catalog = Catalog::default();
        let entry = Entry {
            name: "Grid Tool".into(),
            category: "Layout".into(),
            ..Default::default()
        };
        catalog.entries.push(entry.clone());
        let index = Artwork::new(&catalog);
        let mut local = Script {
            file: "grid-tool.js".into(),
            ..Default::default()
        };
        local.info.name = "Grid Tool".into();
        assert_eq!(index.get(&local).unwrap().category, "Layout");
        catalog.entries.push(entry);
        assert!(Artwork::new(&catalog).get(&local).is_none());
        local.info.name = "Different".into();
        assert!(index.get(&local).is_none());
    }
}
