use crate::{
    call,
    community::{Actions, Browser},
    icon,
    settings::Workspace,
};
use asm_core::{
    community::{
        Action, Receipt,
        artwork::Artwork,
        updates::{Outcome, Plan, Update, apply_batch},
    },
    listing::Inventory,
    metadata::Script,
};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy)]
pub struct Updates {
    pub page: Memo<bool>,
    pub plan: Memo<Plan>,
    pub artwork: Memo<Artwork>,
    pub selection: RwSignal<Vec<Update>>,
    pub browser: Browser,
}
impl Updates {
    pub fn new(
        page: RwSignal<&'static str>,
        files: RwSignal<Vec<Script>>,
        browser: Browser,
    ) -> Self {
        let active = Memo::new(move |_| page.get() == "updates");
        Effect::new(move |_| {
            if matches!(page.get(), "local" | "favorites" | "updates" | "community") {
                browser.load(false)
            }
        });
        let plan = Memo::new(move |_| {
            files.with(|items| browser.catalog.with(|catalog| Plan::new(items, catalog)))
        });
        Self {
            page: active,
            artwork: Memo::new(move |_| browser.catalog.with(Artwork::new)),
            plan,
            selection: RwSignal::new(vec![]),
            browser,
        }
    }
    pub fn unavailable(self) -> bool {
        !self.browser.error.with(String::is_empty)
            || self.browser.catalog.with(|c| !c.errors.is_empty())
    }
    pub fn show(self, rows: &[Script]) {
        let selected = self.plan.with_untracked(|p| p.visible(rows));
        if !selected.is_empty() {
            self.selection.set(selected)
        }
    }
}
#[component]
pub fn Tools(
    w: Workspace,
    updates: Updates,
    files: Memo<Vec<Script>>,
    busy: RwSignal<bool>,
    scanning: RwSignal<bool>,
    local_error: RwSignal<Option<String>>,
) -> impl IntoView {
    let loading = updates.browser.loading;
    view! {
    <button class="icon-btn" title=move||w.t("affinityStatus.refresh") disabled=move||loading.get()||busy.get() on:click=move|_|updates.browser.load(true)>{icon("update",14)}</button>
    <Show when=move||!files.with(Vec::is_empty)>
    <button class="gh-btn compact row-update" disabled=move||loading.get()||busy.get()||scanning.get()||local_error.with(Option::is_some)
    on:click=move |_|files.with_untracked(|rows|updates.show(rows))>{move||format!("{} ({})",w.t("local.updateAll"),files.with(Vec::len))}</button>
    </Show>
    }
}
#[component]
pub fn Dialog(
    w: Workspace,
    updates: Updates,
    actions: Actions,
    inventory: Memo<Inventory>,
) -> impl IntoView {
    let selection = updates.selection;
    let busy = actions.busy;
    let progress = RwSignal::new(String::new());
    let results = RwSignal::new(Vec::<(String, Outcome)>::new());
    let closed = move || {
        if !busy.get_untracked() {
            selection.set(vec![]);
            results.set(vec![]);
            progress.set(String::new())
        }
    };
    let run = move |install: bool| {
        if busy.get_untracked() {
            return;
        }
        let batch = selection.get_untracked();
        let total = batch.len();
        if total == 0 {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let action = if install {
                Action::UpdateInstall
            } else {
                Action::Update
            };
            let report = apply_batch(batch, |i, update| {
                progress.set(format!("{} {}/{total} · {}", untrack(|| w.t("action.updating")), i+1, update.next.name));
                !(actions.dirty.get_untracked()
                    && actions.edited_file.get_untracked().as_ref() == Some(&update.previous.file))
            }, async |update| {
                let entry = update.next;
                let args = json!({"source":entry.source,"id":entry.id,"version":entry.version,"previous":update.previous,"action":action});
                call::<Receipt>("community_script", args).await
            }).await;
            actions.refresh.run(true);
            if install {
                actions.refresh.run(false)
            }
            progress.set(String::new());
            results.set(report);
            busy.set(false);
        });
    };
    let summary = move || {
        results.with(|rows| {
            rows.iter()
                .map(|(file, outcome)| {
                    let status = match outcome {
                        Outcome::MissingLocal => w.t("community.scriptUnavailable"),
                        Outcome::Unsaved => w.t("update.unsaved"),
                        Outcome::Saved => w.t("editor.saved"),
                        Outcome::Installed => w.t("ui.installed"),
                        Outcome::AlreadyInstalled => w.t("update.alreadyInstalled"),
                        Outcome::InstallFailed(e) => format!("{} {e}", w.t("update.savedOnly")),
                        Outcome::SaveFailed(e) => format!("{} · {e}", w.t("action.save")),
                        Outcome::DownloadFailed(e) => format!("{} · {e}", w.t("action.download")),
                        Outcome::Unexpected => w.t("ui.unavailable"),
                    };
                    view! { <p class="update-result"><strong>{file.clone()}</strong>{status}</p> }
                })
                .collect_view()
        })
    };
    view! {
    <Show when=move||!selection.with(Vec::is_empty)>
    <div class="modal-backdrop" on:keydown=move|ev|if ev.key()=="Escape"&&!crate::ime_key(&ev){closed()}>
    <div class="modal update-dialog" node_ref=crate::dialog_focus(busy) tabindex="-1" role="dialog" aria-modal="true" aria-labelledby="update-heading">
    <div class="modal-head"><h3 id="update-heading">{move||selection.with(|rows|match rows.as_slice(){[one]=>format!("{} {}",w.t("community.update"),one.next.name),_=>format!("{} ({})",w.t("community.update"),rows.len())})}</h3>
    <button class="icon-btn" disabled=busy title=move||w.t("action.cancel") on:click=move|_|closed()>{icon("close",12)}</button></div>
    <div class="modal-body">
    <Show when=move||results.with(Vec::is_empty) fallback=move||view!{<div role="status">{summary}</div>}>
    <img class="update-illustration" src="assets/updatescript.png" alt=""/>
    <div class="update-versions">
    {move||selection.get().into_iter().map(|row|view!{
    <div class="update-ver-line"><span>{row.next.name}</span><span class="updates-ver-old">"v"{row.previous.info.version}</span>" → "<span class="updates-ver-new">"v"{row.next.version}</span></div>
    }).collect_view()}
    </div>
    <div class="update-note"><div class="update-note-title">{move||w.t("update.noteTitle")}</div>
    <p>{move||w.t(if selection.with(|rows|inventory.with(|inv|rows.iter().any(|r|inv.includes(&r.previous)))){"update.activeNote"}else{"update.otherNote"})}</p></div>
    <div role="status">{progress}</div>
    </Show></div>
    <div class="modal-foot">
    <Show when=move||results.with(Vec::is_empty) fallback=move||view!{<button class="accent-btn" on:click=move|_|closed()>{move||w.t("action.done")}</button>}>
    <button class="gh-btn" disabled=busy on:click=move|_|run(false)>{move||w.t("update.saveOnly")}</button>
    <button class="accent-btn" disabled=busy on:click=move|_|run(true)>{move||w.t("update.install")}</button>
    </Show></div>
    </div></div></Show>
    }
}
