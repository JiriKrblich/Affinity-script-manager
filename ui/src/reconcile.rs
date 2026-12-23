use crate::{call, watched::Watched};
use asm_core::{metadata::Script, reconcile::Edits};
use leptos::prelude::*;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use wasm_bindgen_futures::spawn_local;

pub type Differences = RwSignal<HashSet<Script>>;

// A fresh Affinity listing invalidates comparisons even when titles didn't
// change. Disk notifications alone only invalidate the affected revisions.
#[derive(Default)]
struct Comparisons {
    listing: u64,
    results: HashMap<(Option<String>, String, String, String), bool>,
}

impl Comparisons {
    fn key(s: &Script) -> (Option<String>, String, String, String) {
        (
            s.folder.clone(),
            s.file.clone(),
            s.info.name.clone(),
            s.revision.clone(),
        )
    }

    fn pending(&mut self, listing: u64, candidates: &mut Vec<Script>) -> HashSet<Script> {
        let mut previous = std::mem::take(&mut self.results);
        if self.listing != listing {
            self.listing = listing;
            return HashSet::new();
        }
        let mut changed = HashSet::new();
        candidates.retain(|item| {
            let key = Self::key(item);
            let Some(differs) = previous.remove(&key) else {
                return true;
            };
            self.results.insert(key, differs);
            if differs {
                changed.insert(item.clone());
            }
            false
        });
        changed
    }
}

pub fn observe(
    files: RwSignal<Vec<Script>>,
    watched: Watched,
    titles: RwSignal<Vec<String>>,
    error: RwSignal<Option<String>>,
) -> Differences {
    let changed = Differences::default();
    let tracker = StoredValue::new(Edits::default());
    let comparisons = StoredValue::new(Comparisons::default());
    let listing = Memo::new(move |last: Option<&u64>| {
        titles.track();
        last.copied().unwrap_or_default().wrapping_add(1)
    });
    let revision = RwSignal::new(0u64);
    Effect::new(move |_| {
        let id = revision.get_untracked().wrapping_add(1);
        revision.set(id);
        let mut candidates = vec![];
        if error.with(Option::is_none) {
            files.with(|local| {
                watched.folders.with(|folders| {
                    titles.with_untracked(|installed| {
                        tracker.update_value(|edits| {
                            candidates = edits.compare(local, folders, installed)
                        });
                    })
                })
            });
        }
        let epoch = listing.get();
        comparisons.update_value(|cache| {
            let visible = cache.pending(epoch, &mut candidates);
            if changed.with_untracked(|set| set != &visible) {
                changed.set(visible);
            }
        });
        spawn_local(async move {
            for item in candidates {
                if revision.try_get_untracked() != Some(id) {
                    break;
                }
                let result = call::<bool>(
                    "installed_differs",
                    json!({"file":item.file,"folder":item.folder,"title":item.info.name,"revision":item.revision}),
                )
                .await;
                if revision.try_get_untracked() != Some(id) {
                    break;
                }
                if let Ok(differs) = result {
                    comparisons.update_value(|cache| {
                        cache.results.insert(Comparisons::key(&item), differs);
                    });
                    if differs {
                        changed.update(|set| {
                            set.insert(item);
                        });
                    }
                }
            }
        });
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_reuse_successful_comparisons_for_current_unambiguous_revisions() {
        let mut cache = Comparisons::default();
        let mut a = Script {
            file: "a.js".into(),
            revision: "1".into(),
            ..Default::default()
        };
        let b = Script {
            file: "b.js".into(),
            ..a.clone()
        };
        let c = Script {
            file: "c.js".into(),
            ..a.clone()
        };
        let mut batch = vec![a.clone(), b.clone(), c.clone()];
        assert!(cache.pending(1, &mut batch).is_empty());
        assert_eq!(batch.len(), 3);
        cache.results.insert(Comparisons::key(&a), true);
        cache.results.insert(Comparisons::key(&b), false);
        // c failed. Retry it while preserving both successful outcomes.
        a.modified += 1;
        batch[0] = a.clone();
        assert_eq!(cache.pending(1, &mut batch), HashSet::from([a.clone()]));
        assert_eq!(batch, [c]);
        a.revision = "2".into();
        let mut next = vec![a.clone()];
        assert!(cache.pending(1, &mut next).is_empty());
        assert_eq!(next, [a.clone()]);
        // b disappeared from eligible candidates and must be checked again.
        next.push(b);
        cache.results.insert(Comparisons::key(&a), true);
        assert!(cache.pending(1, &mut next.clone()).contains(&a));
        assert_eq!(cache.results.len(), 1);
        assert!(cache.pending(2, &mut next).is_empty());
        assert_eq!(next.len(), 2);
    }
}
