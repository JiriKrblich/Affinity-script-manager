use crate::{call, settings::Workspace};
use asm_core::{listing::Inventory, watched::Folder};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy, Default)]
pub struct Watched {
    pub folders: RwSignal<Vec<Folder>>,
    pub active: RwSignal<bool>,
    generation: RwSignal<u64>,
    busy: RwSignal<bool>,
    error: RwSignal<String>,
}
impl Watched {
    pub fn is_busy(self) -> bool {
        self.busy.get_untracked()
    }
    pub fn refresh(self) {
        self.load(None, false);
    }
    pub fn reconcile(self) {
        self.load(None, true);
    }
    fn change(self, action: Option<Option<String>>) {
        self.load(action, false);
    }
    fn load(self, action: Option<Option<String>>, background: bool) {
        if self.busy.get_untracked() {
            return;
        }
        let generation = self.generation.get_untracked().wrapping_add(1);
        self.generation.set(generation);
        if !background {
            self.busy.set(true);
            self.error.set(String::new());
        }
        spawn_local(async move {
            let result = async {
                match action {
                    Some(Some(folder)) => {
                        call::<()>("remove_watched_folder", json!({"folder":folder})).await?
                    }
                    Some(None) => call::<()>("add_watched_folder", json!({})).await?,
                    None => (),
                }
                call::<Vec<Folder>>("watched_folders", json!({})).await
            }
            .await;
            if self.generation.get_untracked() != generation {
                return;
            }
            match result {
                Ok(folders) => {
                    if self.error.with_untracked(|error| !error.is_empty()) {
                        self.error.set(String::new());
                    }
                    if self.folders.with_untracked(|current| current != &folders) {
                        self.folders.set(folders)
                    }
                }
                Err(e) => self.error.set(e),
            }
            if !background {
                self.busy.set(false);
            }
        });
    }
    pub fn count(self) -> usize {
        self.folders
            .with(|dirs| dirs.iter().map(|d| d.scripts.len()).sum())
    }
}
fn open_folder(path: String) {
    spawn_local(async move {
        if let Err(error) =
            call::<()>("open_target", json!({"target":"folder","folder":path})).await
        {
            crate::message(error, false).await;
        }
    });
}

#[component]
pub fn Controls(w: Workspace, watched: Watched) -> impl IntoView {
    view! {
        <h2>{move ||w.t("settings.watchedFolders")}</h2>
        <Show when=move ||watched.folders.with(Vec::is_empty)&&!watched.busy.get()><p>{move ||w.t("settings.noWatchedFolders")}</p></Show>
        {move ||watched.folders.get().into_iter().map(|folder|{
            let path=folder.path;
            let open_path=path.clone();
            view!{<div class="option-row"><span style="overflow-wrap:anywhere">{path.clone()}</span>
                <button class="gh-btn compact" disabled=folder.error.is_some() on:click=move |_|open_folder(open_path.clone())>{move ||w.t("action.open")}</button>
                <button class="gh-btn compact" disabled=move ||watched.busy.get() on:click=move |_|watched.change(Some(Some(path.clone())))>{move ||w.t("action.remove")}</button></div>
                {folder.error.map(|err|view!{<p class="settings-error">{err}</p>})}}
        }).collect_view()}
        <button class="gh-btn compact" disabled=move ||watched.busy.get() on:click=move |_|watched.change(Some(None))>{move ||w.t("settings.addWatchedFolder")}</button>
        <p class="settings-error" role="alert">{watched.error}</p>
    }
}

#[component]
pub fn Table(
    differences: crate::reconcile::Differences,
    request_run: Callback<crate::run::Target>,
    w: Workspace,
    watched: Watched,
    query: RwSignal<String>,
    inventory: Memo<Inventory>,
    connected: RwSignal<bool>,
    busy: RwSignal<bool>,
    install: Callback<asm_core::metadata::Script>,
) -> impl IntoView {
    let rows = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        watched.folders.with(|dirs| {
            dirs.iter()
                .flat_map(|d| {
                    d.scripts
                        .iter()
                        .filter(|s| s.matches(&q) || d.path.to_lowercase().contains(&q))
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    view! {
        <div class="settings-error" role="alert">{watched.error}
          {move ||watched.folders.with(|dirs|dirs.iter().filter_map(|d|d.error.as_ref().map(|e|format!("{} · {}",d.path,e))).map(|text|view!{<p>{text}</p>}).collect_view())}
        </div>
        <div class="table watched-table">
          <div class="table-row header">{["local.status","local.name","local.modified","local.size","local.folder"].into_iter().map(|key|view!{<div class="col">{move ||w.t(key)}</div>}).collect_view()}</div>
          <Show when=move ||rows.with(Vec::is_empty)>
            <div class="empty">{move ||w.t(if watched.busy.get(){"common.loading"}else if watched.folders.with(Vec::is_empty){"settings.noWatchedFolders"}else if watched.count()==0{"local.empty"}else{"local.noMatches"})}</div>
          </Show>
          <For each=move ||rows.get() key=|s|s.clone() children=move |s|{
             let installed=Memo::new({let item=s.clone();move |_|inventory.with(|inv|inv.includes(&item))});
             let target=StoredValue::new(s.clone());
             let path=s.folder.unwrap_or_default();
             let modified=s.modified;
             view!{<div class="table-row">
               <div><button class="install-dot" disabled=move ||busy.get()||!connected.get()||installed.get() on:click=move |_|install.run(target.get_value()) class:on=move ||connected.get()&&installed.get() title=move ||w.t(if !connected.get(){"affinityStatus.offlineMyScripts"}else if installed.get(){"ui.installed"}else{"community.install"})></button></div>
               <div class="row-name">{s.info.name}<div class="row-desc">{s.info.description}</div></div>
               <span>{move ||String::from(js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(modified as f64)).to_locale_date_string(&w.prefs.with(|p|p.language.clone()),&wasm_bindgen::JsValue::UNDEFINED))}</span>
               <span>{format!("{:.1} KiB",s.size as f64/1024.)}</span>
               <div style="display:flex;align-items:center;min-width:0;gap:6px"><button class="detail-link" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title=path.clone() on:click=move |_|open_folder(path.clone())>{target.with_value(|s|s.folder.clone().unwrap_or_default())}</button>
               <Show when=move||target.with_value(|s|differences.with(|set|set.contains(s)))>
                  <button class="icon-btn" disabled=move||busy.get()||!connected.get() title=move||w.t("sync.changed") on:click=move |_|install.run(target.get_value())>{crate::icons::icon("update",15)}</button>
               </Show>
               <button class="icon-btn" title=move ||w.t("community.runWithoutInstall") disabled=move ||busy.get()||!connected.get()
                on:click=move |_|request_run.run(crate::run::Target::Disk(target.get_value()))>{crate::icons::icon("play",15)}</button></div>
             </div>}
          }/>
        </div>
    }
}
