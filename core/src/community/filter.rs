use super::Entry;
use crate::metadata::{Script, stem};
use std::collections::HashSet;

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Filters {
    pub category: String,
    pub state: String,
    pub order: String,
}
impl Filters {
    pub fn ranks_downloads(&self) -> bool {
        matches!(self.order.as_str(), "downloads" | "downloads-asc" | "week")
    }

    pub fn show_favorites(&mut self) {
        self.category = "__favorites".into();
        self.state.clear();
    }

    pub fn reconcile_category(&mut self, entries: &[Entry]) {
        if !matches!(self.category.as_str(), "" | "__favorites")
            && !entries
                .iter()
                .any(|e| e.category.to_lowercase() == self.category)
        {
            self.category.clear();
        }
    }

    /// Local favorite rows are keyed by file name, even for renamed scripts.
    pub fn remote_favorites(
        entries: &[Entry],
        query: &str,
        stars: &HashSet<String>,
        files: &[Script],
    ) -> Vec<usize> {
        let local: HashSet<_> = files.iter().map(|f| stem(&f.file)).collect();
        Self {
            category: "__favorites".into(),
            ..Default::default()
        }
        .select(entries, query, stars, &[])
        .into_iter()
        .filter(|&idx| !local.contains(&stem(&entries[idx].name)))
        .collect()
    }

    pub fn select(
        &self,
        entries: &[Entry],
        query: &str,
        stars: &HashSet<String>,
        files: &[Script],
    ) -> Vec<usize> {
        let local: HashSet<_> = files
            .iter()
            .flat_map(|f| f.aliases().into_iter().map(|name| stem(&name)))
            .collect();
        let q = query.trim().to_lowercase();
        let mut ids: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let key = stem(&e.name);
                let present = local.contains(&key);
                let matches_state = match self.state.as_str() {
                    "present" => present,
                    "missing" => !present,
                    "update" => e.update_target(files).is_some(),
                    _ => true,
                };
                let matches_category = match self.category.as_str() {
                    "" | "all" => true,
                    "__favorites" => stars.contains(&key),
                    category => category == e.category.to_lowercase(),
                };
                matches_state
                    && matches_category
                    && (q.is_empty()
                        || [&e.name, &e.author, &e.description]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&q)))
            })
            .map(|(i, _)| i)
            .collect();
        match self.order.as_str() {
            "recent" => ids.reverse(),
            _ if self.ranks_downloads() => ids.sort_by_cached_key(|&i| {
                let entry = &entries[i];
                let count = entry.stats.as_ref().map(|stats| match self.order.as_str() {
                    "week" => stats.week,
                    _ => stats.downloads,
                });
                // Unknown totals always follow known counts, including zero.
                let rank = count.map(|n| {
                    if self.order == "downloads-asc" {
                        n
                    } else {
                        u64::MAX - n
                    }
                });
                (rank.is_none(), rank, entry.name.to_lowercase())
            }),
            key => ids.sort_by_cached_key(|&i| {
                match key {
                    "category" => &entries[i].category,
                    "author" => &entries[i].author,
                    _ => &entries[i].name,
                }
                .to_lowercase()
            }),
        }
        ids
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{community::Counts, metadata::Metadata};
    #[test]
    fn refreshing_categories_and_opening_favorites_preserve_sort() {
        let mut filters = Filters {
            category: "text".into(),
            state: "missing".into(),
            order: "downloads".into(),
        };
        filters.reconcile_category(&[Entry {
            category: "Text".into(),
            ..Default::default()
        }]);
        assert_eq!(filters.category, "text");
        filters.reconcile_category(&[]);
        assert!(filters.category.is_empty());
        assert_eq!(filters.state, "missing");
        filters.show_favorites();
        filters.reconcile_category(&[]);
        assert_eq!(filters.category, "__favorites");
        assert!(filters.state.is_empty());
        assert_eq!(filters.order, "downloads");
    }

    #[test]
    fn download_orders_keep_unknown_counts_last_and_break_ties_by_name() {
        let entries = [
            ("Unknown", None),
            ("Zero", Some(0)),
            ("Z", Some(12)),
            ("A", Some(12)),
            ("Two", Some(2)),
        ]
        .map(|(name, total)| Entry {
            name: name.into(),
            stats: total.map(|downloads| Counts {
                downloads,
                week: 0,
                month: 0,
            }),
            ..Default::default()
        });
        let sorted = |order: &str| {
            Filters {
                order: order.into(),
                ..Default::default()
            }
            .select(&entries, "", &HashSet::new(), &[])
        };
        assert_eq!(sorted("downloads"), [3, 2, 4, 1, 0]);
        assert_eq!(sorted("downloads-asc"), [1, 4, 3, 2, 0]);
    }

    #[test]
    fn filters_and_ranking() {
        let entries = ["Zoom In", "Alpha", "Bravo"].map(|name| Entry {
            name: name.into(),
            version: "1.10".into(),
            category: "Text".into(),
            author: "Editor".into(),
            stats: (name != "Alpha").then_some(Counts {
                downloads: if name == "Zoom In" { 10 } else { 1 },
                week: if name == "Zoom In" { 0 } else { 1 },
                month: 1,
            }),
            ..Default::default()
        });
        let files = [Script {
            file: "Zoom In.js".into(),
            info: Metadata {
                version: "1.9".into(),
                name: "Zoom In".into(),
                ..Default::default()
            },
            size: 0,
            modified: 0,
            ..Default::default()
        }];
        let check = |order: &str, category: &str, state: &str| {
            Filters {
                order: order.into(),
                category: category.into(),
                state: state.into(),
            }
            .select(&entries, " Edi ", &HashSet::from(["alpha".into()]), &files)
        };
        assert_eq!(check("downloads", "text", ""), [0, 2, 1]);
        assert_eq!(check("downloads-asc", "text", ""), [2, 0, 1]);
        assert_eq!(check("week", "", ""), [2, 0, 1]);
        assert_eq!(check("name", "__favorites", "missing"), [1]);
        let stars = HashSet::from([stem("Zoom In"), stem("Bravo")]);
        assert_eq!(
            Filters::remote_favorites(&entries, "editor", &stars, &files),
            [2]
        );
        assert!(Filters::remote_favorites(&entries, "zoom", &stars, &files).is_empty());
        let mut renamed = files.clone();
        renamed[0].file = "Copy.js".into();
        assert_eq!(
            Filters::remote_favorites(&entries, "zoom", &stars, &renamed),
            [0]
        );
        assert_eq!(check("name", "", "update"), [0]);
        assert_eq!(check("recent", "", "missing"), [2, 1]);
    }
}
