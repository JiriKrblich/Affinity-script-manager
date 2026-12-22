pub mod filter;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Save,
    Install,
    Run,
}

#[derive(Serialize, Deserialize)]
pub enum Receipt {
    Review {
        title: String,
        code: String,
    },
    Local {
        file: String,
        installation: Option<Result<bool, String>>,
    },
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
    fn dotted_versions() {
        assert_eq!(compare_versions("1.2.0", "1.2"), Ordering::Equal);
        assert_eq!(compare_versions("1.10", "1.9.4"), Ordering::Greater);
        assert_eq!(compare_versions("2.0", "2.1beta"), Ordering::Less);
    }
}
