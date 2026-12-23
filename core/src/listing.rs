use crate::metadata::{Script, stem};
use std::cmp::Reverse;
use std::collections::HashSet;

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Inventory {
    pub installed: HashSet<String>,
    pub remote_only: Vec<String>,
    aliases: HashSet<String>,
}
fn without_js(name: &str) -> &str {
    name.strip_suffix(".js").unwrap_or(name)
}

fn inventory_names(script: &Script) -> [String; 2] {
    let [file, name] = script.aliases();
    [file, without_js(&name).to_owned()]
}

impl Inventory {
    pub fn includes(&self, script: &Script) -> bool {
        inventory_names(script)
            .iter()
            .any(|a| self.aliases.contains(a))
    }
    pub fn new(files: &[Script], titles: &[String], watched: &[crate::watched::Folder]) -> Self {
        let local: HashSet<_> = files
            .iter()
            .chain(watched.iter().flat_map(|d| d.scripts.iter()))
            .flat_map(inventory_names)
            .collect();
        let mut aliases = HashSet::new();
        let mut remote_only = Vec::new();
        for title in titles {
            let raw = without_js(&title.to_lowercase()).to_owned();
            let key = stem(title);
            if !local.contains(&raw) && !local.contains(&key) {
                remote_only.push(title.clone());
            }
            aliases.extend([raw, key]);
        }
        let installed = files
            .iter()
            .filter(|s| inventory_names(s).iter().any(|a| aliases.contains(a)))
            .map(|s| s.file.clone())
            .collect();
        Self {
            installed,
            remote_only,
            aliases,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    All,
    Installed,
    Local,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Favorites,
    Name,
    Modified,
    Size,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub status: Status,
    pub order: Order,
}
impl Filters {
    pub fn apply(
        self,
        items: &mut Vec<Script>,
        installed: Option<&HashSet<String>>,
        stars: &HashSet<String>,
    ) {
        if let Some(active) = installed
            && self.status != Status::All
        {
            items.retain(|s| active.contains(&s.file) == (self.status == Status::Installed));
        }
        match self.order {
            Order::Favorites => items.sort_by_cached_key(|s| !stars.contains(&stem(&s.file))),
            Order::Name => items.sort_by_cached_key(|s| s.info.name.to_lowercase()),
            Order::Modified => items.sort_by_key(|s| Reverse(s.modified)),
            Order::Size => items.sort_by_key(|s| Reverse(s.size)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<Script> {
        [
            ("grid-tools.JS", "Grid", 5, 40),
            ("a.js", "Art board", 8, 15),
            ("b.js", "Blue", 3, 16),
        ]
        .into_iter()
        .map(|(file, name, size, modified)| Script {
            file: file.into(),
            info: crate::metadata::Metadata {
                name: name.into(),
                ..Default::default()
            },
            size,
            modified,
            ..Default::default()
        })
        .collect()
    }
    #[test]
    fn watched_titles_do_not_mark_same_filename_in_main_folder() {
        let mut watched = sample().remove(0);
        watched.info.name = "Independent".into();
        let dirs = [crate::watched::Folder {
            scripts: vec![watched.clone()],
            ..Default::default()
        }];
        let inv = Inventory::new(&sample(), &["Independent".into()], &dirs);
        assert!(inv.remote_only.is_empty());
        assert!(inv.installed.is_empty());
        assert!(inv.includes(&watched));
    }
    #[test]
    fn recognize_titles_with_spaces_and_optional_extension_in_both_directions() {
        for (local, remote) in [("Art board", "Art board.js"), ("Art board.JS", "Art board")] {
            let mut item = sample().remove(1);
            item.info.name = local.into();
            let inventory = Inventory::new(std::slice::from_ref(&item), &[remote.into()], &[]);
            assert!(inventory.includes(&item));
            assert!(inventory.installed.contains("a.js"));
            assert!(inventory.remote_only.is_empty());
        }
    }

    #[test]
    fn reconcile_both_directions() {
        let inv = Inventory::new(
            &sample(),
            &["Grid Tools".into(), "ART BOARD".into(), "Remote".into()],
            &[],
        );
        assert_eq!(inv.remote_only, ["Remote"]);
        assert_eq!(
            inv.installed,
            HashSet::from(["grid-tools.JS".into(), "a.js".into()])
        );
    }
    #[test]
    fn offline_does_not_hide_files_and_orders_are_stable() {
        let active = HashSet::from(["a.js".into()]);
        let stars = HashSet::from(["b".into()]);
        let names = |status, order, online: bool| {
            let mut rows = sample();
            Filters { status, order }.apply(&mut rows, online.then_some(&active), &stars);
            rows.into_iter().map(|s| s.info.name).collect::<Vec<_>>()
        };
        use Order::*;
        use Status::*;
        assert_eq!(
            names(Installed, Favorites, false),
            ["Blue", "Grid", "Art board"]
        );
        assert_eq!(names(Installed, Size, true), ["Art board"]);
        assert_eq!(names(Local, Modified, true), ["Grid", "Blue"]);
        assert_eq!(names(All, Name, true), ["Art board", "Blue", "Grid"]);
        assert_eq!(names(All, Size, true), ["Art board", "Grid", "Blue"]);
        assert_eq!(names(All, Modified, true), ["Grid", "Blue", "Art board"]);
    }
}
