pub mod artwork;
pub mod filter;
pub mod history;
pub mod share;
pub mod updates;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Save,
    Install,
    Run,
    Update,
    UpdateInstall,
}

#[derive(Serialize, Deserialize)]
pub enum Receipt {
    MissingLocal,
    LocalFailure(String),
    Review {
        title: String,
        code: String,
    },
    Local {
        file: String,
        installation: Option<Result<bool, String>>,
    },
}

pub const STATS_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Only public counters cross the webview boundary. Bind each to the exact
/// registry record so a refresh cannot attach data to a different release.
#[derive(Serialize, Deserialize)]
pub struct Statistics {
    pub version: String,
    pub url: String,
    pub counts: Counts,
}
pub type Snapshot = std::collections::HashMap<String, Statistics>;

impl Entry {
    pub fn refreshed_counts(&self, snapshot: &Snapshot) -> Option<Counts> {
        if self.source != DEFAULT_REPO || self.problem.is_some() {
            return None;
        }
        let row = snapshot.get(&self.id)?;
        (self.version == row.version && self.download_url == row.url).then(|| row.counts.clone())
    }
}

pub const DEFAULT_REPO: &str = "https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/refs/heads/main/registry.json";

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Counts {
    pub downloads: u64,
    pub week: u64,
    pub month: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Problem {
    Invalid,
    Duplicate,
    Missing,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub source: String,
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub contributors: String,
    pub email: String,
    pub homepage: String,
    pub category: String,
    pub version: String,
    pub download_url: String,
    pub image: String,
    pub featured: bool,
    pub problem: Option<Problem>,
    pub stats: Option<Counts>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepoError {
    pub source: String,
    pub reason: String,
    pub detail: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub errors: Vec<RepoError>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Availability {
    Missing,
    Present,
    Update,
    Unavailable,
}

impl Availability {
    pub fn label(self) -> &'static str {
        match self {
            Self::Missing => "community.install",
            Self::Present => "community.inLibrary",
            Self::Update => "community.update",
            Self::Unavailable => "community.scriptUnavailable",
        }
    }
    pub fn blocked(self) -> bool {
        matches!(self, Self::Present | Self::Unavailable)
    }
}

impl Entry {
    pub fn availability(
        &self,
        files: &[crate::metadata::Script],
        aliases: &std::collections::HashSet<String>,
    ) -> Availability {
        if self.problem.is_some() {
            return Availability::Unavailable;
        }
        if !aliases.contains(&crate::metadata::stem(&self.name)) {
            return Availability::Missing;
        }
        if self.update_target(files).is_some() {
            Availability::Update
        } else {
            Availability::Present
        }
    }

    pub fn update_target<'a>(
        &self,
        files: &'a [crate::metadata::Script],
    ) -> Option<&'a crate::metadata::Script> {
        let mut matching = files.iter().filter(|s| self.can_update(s));
        let item = matching.next()?;
        matching.next().is_none().then_some(item)
    }
    pub fn can_update(&self, local: &crate::metadata::Script) -> bool {
        use crate::metadata::stem;
        self.problem.is_none()
            && local.folder.is_none()
            && !local.info.version.is_empty()
            && stem(&local.file) == stem(&self.name)
            && local.info.name.eq_ignore_ascii_case(self.name.trim())
            && compare_versions(&self.version, &local.info.version).is_gt()
    }
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn number(part: Option<&str>) -> u64 {
        let text = part.unwrap_or("").trim_start();
        let end = text
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len());
        text[..end].parse().unwrap_or_default()
    }
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        let pair = (left.next(), right.next());
        if pair == (None, None) {
            return Ordering::Equal;
        }
        let order = number(pair.0).cmp(&number(pair.1));
        if order != Ordering::Equal {
            return order;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod distribution;
#[cfg(not(target_arch = "wasm32"))]
pub mod registry;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_requires_matching_local_identity() {
        let mut e = Entry {
            name: "Grid A".into(),
            version: "2".into(),
            ..Default::default()
        };
        let mut item = crate::metadata::Script {
            file: "grid-a.js".into(),
            info: crate::metadata::Metadata {
                name: e.name.clone(),
                version: "1".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let aliases = std::collections::HashSet::from(["grid-a".into()]);
        assert_eq!(
            e.availability(&[], &Default::default()),
            Availability::Missing
        );
        assert_eq!(
            e.availability(std::slice::from_ref(&item), &aliases),
            Availability::Update
        );
        assert!(e.can_update(&item));
        item.info.name = "Grid-A".into();
        assert!(!e.can_update(&item));
        item.info.name = e.name.clone();
        e.version = "1".into();
        assert_eq!(
            e.availability(std::slice::from_ref(&item), &aliases),
            Availability::Present
        );
        assert!(!e.can_update(&item));
        e.version = "2".into();
        item.folder = Some("external".into());
        assert_eq!(
            e.availability(std::slice::from_ref(&item), &aliases),
            Availability::Present
        );
        assert!(!e.can_update(&item));
    }
    #[test]
    fn dotted_versions() {
        assert_eq!(compare_versions("1.2.0", "1.2"), Ordering::Equal);
        assert_eq!(compare_versions("1.10", "1.9.4"), Ordering::Greater);
        assert_eq!(compare_versions("2.0", "2.1beta"), Ordering::Less);
    }
}
