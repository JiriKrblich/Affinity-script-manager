use super::{Catalog, Entry, Receipt};
use crate::metadata::{Script, stem};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub previous: Script,
    pub next: Entry,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Unsaved,
    MissingLocal,
    DownloadFailed(String),
    SaveFailed(String),
    Saved,
    Installed,
    AlreadyInstalled,
    InstallFailed(String),
    Unexpected,
}

/// Check the editor before each request. A failed transfer must not drop
/// the remaining selections or obscure a successful local write.
pub async fn apply_batch(
    batch: Vec<Update>,
    mut prepare: impl FnMut(usize, &Update) -> bool,
    mut transfer: impl AsyncFnMut(Update) -> Result<Receipt, String>,
) -> Vec<(String, Outcome)> {
    let mut report = Vec::with_capacity(batch.len());
    for (i, update) in batch.into_iter().enumerate() {
        let file = update.previous.file.clone();
        let outcome = if !prepare(i, &update) {
            Outcome::Unsaved
        } else {
            match transfer(update).await {
                Err(error) => Outcome::DownloadFailed(error),
                Ok(Receipt::MissingLocal) => Outcome::MissingLocal,
                Ok(Receipt::LocalFailure(error)) => Outcome::SaveFailed(error),
                Ok(Receipt::Local { installation, .. }) => match installation {
                    None => Outcome::Saved,
                    Some(Ok(true)) => Outcome::Installed,
                    Some(Ok(false)) => Outcome::AlreadyInstalled,
                    Some(Err(error)) => Outcome::InstallFailed(error),
                },
                Ok(Receipt::Review { .. }) => Outcome::Unexpected,
            }
        };
        report.push((file, outcome));
    }
    report
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Plan(HashMap<String, Update>);
impl Plan {
    pub fn new(files: &[Script], catalog: &Catalog) -> Self {
        // Never allow repository order to select the source of a bulk replacement.
        let mut sources = HashMap::new();
        for entry in &catalog.entries {
            sources
                .entry(stem(&entry.name))
                .and_modify(|v| *v = None)
                .or_insert(Some(entry));
        }
        let mut targets = HashMap::new();
        for file in files.iter().filter(|f| f.folder.is_none()) {
            targets
                .entry(stem(&file.file))
                .and_modify(|v| *v = None)
                .or_insert(Some(file));
        }
        let mut plan = Self::default();
        for (key, next) in sources {
            if let (Some(next), Some(Some(previous))) = (next, targets.remove(&key))
                && next.can_update(previous)
            {
                plan.0.insert(
                    previous.file.clone(),
                    Update {
                        previous: previous.clone(),
                        next: next.clone(),
                    },
                );
            }
        }
        plan
    }
    pub fn count(&self) -> usize {
        self.0.len()
    }
    pub fn lookup(&self, file: &str) -> Option<&Update> {
        self.0.get(file)
    }
    pub fn visible(&self, rows: &[Script]) -> Vec<Update> {
        rows.iter()
            .filter_map(|row| {
                self.lookup(&row.file)
                    .filter(|u| &u.previous == row)
                    .cloned()
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        listing::{Filters, Status},
        metadata::Metadata,
    };
    fn sample() -> (Vec<Script>, Catalog) {
        let mut catalog = Catalog::default();
        let files = ["Grid", "Grid Extra", "Art"].map(|name| {
            catalog.entries.push(Entry {
                name: name.into(),
                version: "2".into(),
                ..Default::default()
            });
            Script {
                file: format!("{name}.js"),
                info: Metadata {
                    name: name.into(),
                    version: "1".into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
        (files.to_vec(), catalog)
    }
    #[test]
    fn only_visible_matches_are_updated() {
        let (mut files, catalog) = sample();
        let plan = Plan::new(&files, &catalog);
        assert_eq!(plan.count(), 3);
        files.retain(|f| f.matches("grid"));
        Filters {
            status: Status::Installed,
            ..Default::default()
        }
        .apply(
            &mut files,
            Some(&["Grid Extra.js".into(), "Art.js".into()].into()),
            &Default::default(),
        );
        let shown = plan.visible(&files);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].previous.file, "Grid Extra.js");
        files[0].modified += 1;
        assert!(plan.visible(&files).is_empty());
    }
    #[test]
    fn conflicting_sources_and_ambiguous_local_files_are_skipped() {
        let (mut files, mut catalog) = sample();
        let mut duplicate = catalog.entries[0].clone();
        duplicate.source = "custom".into();
        catalog.entries.push(duplicate);
        let mut other = files[1].clone();
        other.file = "grid-extra.js".into();
        files.push(other);
        let plan = Plan::new(&files, &catalog);
        assert_eq!(plan.count(), 1);
        assert!(plan.lookup("Art.js").is_some());
    }
}
