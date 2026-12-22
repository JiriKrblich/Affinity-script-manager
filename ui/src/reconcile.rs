use crate::{call, watched::Watched};
use asm_core::{metadata::Script, reconcile::Edits};
use leptos::prelude::*;
use serde_json::json;
use std::collections::HashSet;
use wasm_bindgen_futures::spawn_local;

pub type Differences = RwSignal<HashSet<Script>>;

pub fn observe(
    files: RwSignal<Vec<Script>>,
    watched: Watched,
    titles: RwSignal<Vec<String>>,
    error: RwSignal<Option<String>>,
) -> Differences {
    let changed = Differences::default();
    let tracker = StoredValue::new(Edits::default());
    let revision = RwSignal::new(0u64);
    Effect::new(move |_| {
        let id = revision.get_untracked().wrapping_add(1);
        revision.set(id);
        let mut candidates = vec![];
        if error.with(Option::is_none) {
            files.with(|local| {
                watched.folders.with(|folders| {
                    titles.with(|installed| {
                        tracker.update_value(|edits| {
                            candidates = edits.compare(local, folders, installed)
                        });
                    })
                })
            });
        }
        changed.update(|set| set.retain(|item| candidates.contains(item)));
        spawn_local(async move {
            for item in candidates {
                if revision.try_get_untracked() != Some(id) {
                    break;
                }
                let result = call::<bool>(
                    "installed_differs",
                    json!({"file":item.file,"folder":item.folder,"title":item.info.name}),
                )
                .await;
                if revision.try_get_untracked() != Some(id) {
                    break;
                }
                changed.update(|set| {
                    if matches!(result, Ok(true)) {
                        set.insert(item);
                    } else {
                        set.remove(&item);
                    }
                });
            }
        });
    });
    changed
}
