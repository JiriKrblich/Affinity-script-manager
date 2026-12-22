use crate::{call, icon, settings::Workspace};
use asm_core::{
    community::{Catalog, Entry, filter::Filters},
    metadata::{Script, stem},
};
use leptos::prelude::*;
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy, Default)]
pub struct Browser {
    catalog: RwSignal<Catalog>,
    filters: RwSignal<Filters>,
    loading: RwSignal<bool>,
    error: RwSignal<String>,
    notice: RwSignal<String>,
}
impl Browser {
    fn load(self, refresh: bool) {
        if self.loading.get_untracked() {
            return;
        }
        self.loading.set(true);
        spawn_local(async move {
            match call("community_catalog", json!({"refresh":refresh})).await {
                Ok(c) => {
                    self.catalog.set(c);
                    self.error.set(String::new());
                }
                Err(e) => self.error.set(e),
            }
            self.loading.set(false);
        })
    }
}
#[component]
pub fn Tools(w: Workspace, b: Browser) -> impl IntoView {
    let f = b.filters;
    view! {
    <select id="c-category" class="view-select" aria-label=move||w.t("community.category") on:change=move|ev|f.update(|x|x.category=event_target_value(&ev))>
    <option value="" selected=move||f.with(|v|v.category.is_empty())>{move||w.t("community.all")}</option>
    <option value="__favorites" selected=move||f.with(|v|v.category=="__favorites")>{move||w.t("community.favorites")}</option>
    {move||b.catalog.with(|c|c.entries.iter().map(|e|e.category.to_lowercase()).collect::<BTreeSet<_>>()).into_iter().map(|cat|{
    let active=cat.clone();view!{<option value=cat.clone() selected=move||f.with(|v|v.category==active)>{cat.clone()}</option>}
    }).collect_view()}
    </select>
    <select id="c-library-filter" aria-label=move||w.t("community.filterLabel") on:change=move|ev|f.update(|x|x.state=event_target_value(&ev))>
    {[("","allStates"),("present","inLibrary"),("missing","notInLibrary"),("update","updatesAvailable")].into_iter().map(|(value,key)|view!{<option value=value selected=move||f.with(|v|v.state==value)>{move||w.t(&format!("community.{key}"))}</option>}).collect_view()}
    </select>
    <select id="c-sort" aria-label=move||w.t("ui.sort") on:change=move|ev|f.update(|x|x.order=event_target_value(&ev))>
    {[("",""),("downloads","mostDownloaded"),("week","trending"),("recent","recentlyAdded"),("category","category"),("author","author")].into_iter().map(|(value,key)|view!{<option value=value selected=move||f.with(|v|v.order==value)>{move||if key.is_empty(){"A — Z".into()}else{w.t(&format!("community.{key}"))}}</option>}).collect_view()}
    </select>
    <button class="icon-btn" title=move||w.t("affinityStatus.refresh") disabled=b.loading on:click=move|_|b.load(true)>{icon("update",14)}</button>
    }
}

use asm_core::community::{Action, Receipt};
#[derive(Clone, Copy)]
pub struct Actions {
    pub files: RwSignal<Vec<Script>>,
    pub edited_file: Memo<Option<String>>,
    pub dirty: RwSignal<bool>,
    pub busy: RwSignal<bool>,
    pub refresh: Callback<bool>,
    pub request_run: Callback<crate::run::Target>,
}
impl Actions {
    fn update(self, e: &Entry) -> Option<Script> {
        self.files.with(|list| e.update_target(list).cloned())
    }
    fn start(self, w: Workspace, b: Browser, e: &Entry, action: Action) {
        if self.busy.get_untracked()
            || (action == Action::Install && !crate::library::confirm_install(w, &e.name))
        {
            return;
        }
        let previous = if matches!(action, Action::Update | Action::UpdateInstall) {
            let Some(local) = untrack(|| self.update(e)) else {
                return;
            };
            if self.dirty.get_untracked()
                && self.edited_file.get_untracked().as_ref() == Some(&local.file)
            {
                b.notice.set(untrack(|| w.t("update.unsaved")));
                return;
            }
            let label = untrack(|| {
                w.t(if action == Action::Update {
                    "update.saveOnly"
                } else {
                    "update.install"
                })
            });
            let warning = untrack(|| w.t("update.otherNote"));
            if !window()
                .confirm_with_message(&format!(
                    "{label} · {}  {} → {}\n\n{warning}\n\n{}.bak",
                    e.name, local.info.version, e.version, local.file
                ))
                .unwrap_or(false)
            {
                return;
            }
            Some(local)
        } else {
            None
        };
        let args = json!({"source":e.source,"id":e.id,"version":e.version,"action":action,"previous":previous});
        self.busy.set(true);
        b.notice.set(untrack(|| w.t("action.downloading")));
        spawn_local(async move {
            let result = call::<Receipt>("community_script", args).await;
            let msg = match result {
                Err(err) => err,
                Ok(Receipt::Review { title, code }) => {
                    self.busy.set(false);
                    self.request_run
                        .run(crate::run::Target::Community(title, code));
                    String::new()
                }
                Ok(Receipt::Local { file, installation }) => {
                    self.refresh.run(true);
                    if installation.is_some() {
                        self.refresh.run(false)
                    }
                    match installation {
                        Some(Ok(true)) => format!("{} · {file}", untrack(|| w.t("ui.installed"))),
                        Some(Ok(false)) => format!(
                            "{} · {file}\n{}",
                            untrack(|| w.t("nav.myScripts")),
                            untrack(|| w.t("update.activeNote"))
                        ),
                        Some(Err(err)) => format!("{} {err}", untrack(|| w.t("upload.offline"))),
                        None => format!("{} · {file}", untrack(|| w.t("nav.myScripts"))),
                    }
                }
            };
            b.notice.set(msg);
            self.busy.set(false);
        })
    }
}
#[component]
fn Card(
    b: Browser,
    w: Workspace,
    e: Entry,
    starred: Memo<HashSet<String>>,
    toggle: Callback<Option<String>>,
    b_actions: Actions,
) -> impl IntoView {
    let disabled = e.problem.is_some();
    let item = StoredValue::new(e.clone());
    let start = move |action| item.with_value(|e| b_actions.start(w, b, e, action));
    let updating = Memo::new(move |_| item.with_value(|e| b_actions.update(e).is_some()));
    let blocked = move || disabled || b_actions.busy.get();
    let key = stem(&e.name);
    let target = key.clone();
    let broken = RwSignal::new(false);
    let image = e.image;
    let preview = image.starts_with("https://raw.githubusercontent.com/");
    view! {
    <div class="c-card">
    {preview.then(||view!{<div class="c-card-preview">
    <img src=image alt="" loading="lazy" referrerpolicy="no-referrer" hidden=broken on:error=move|_|broken.set(true)/>
    <Show when=move||broken.get()><div class="c-card-preview-ph">{move||w.t("community.previewUnavailable")}</div></Show>
    </div>})}
    <div class="top-row"><h3>{e.name}</h3><div class="card-actions">
    <Show when=move||e.featured && w.prefs.with(|p|p.featured)><span class="c-featured-badge">{move||w.t("community.featured")}</span></Show>
    <span class="tag">"v"{e.version}</span>
    <button class="icon-btn c-favorite" class:active=move||starred.with(|s|s.contains(&key)) title=move||w.t("community.favorites") on:click=move|_|toggle.run(Some(target.clone()))>{icon("star",14)}</button>
    </div></div>
    <div class="author">{e.stats.map(|s|view!{<span class="community-downloads" title=move||w.t("community.downloadSummary").replace("{total}",&s.downloads.to_string()).replace("{week}",&s.week.to_string()).replace("{month}",&s.month.to_string())>{icon("download",13)}{s.downloads}</span>})}{move||w.t("community.by").replace("{author}",&e.author)}</div>
    <div class="desc">{e.description}</div>
    {e.problem.map(|_|view!{<div class="community-unavailable-note">{move||w.t("community.scriptUnavailableHelp")}</div>})}
    <div class="foot"><span class="tag">{e.category.to_lowercase()}</span>
    <div style="display:flex;gap:6px;align-items:center">
    <button class="icon-btn" title=move||w.t("community.runWithoutInstall") disabled=blocked on:click=move|_|start(Action::Run)>{icon("play",13)}</button>
    <button class="icon-btn c-save" title=move||w.t(if updating.get(){"update.saveOnly"}else{"community.saveCopy"}) disabled=blocked on:click=move|_|start(if updating.get_untracked(){Action::Update}else{Action::Save})>{icon("download",13)}</button>
    <button class="install-btn" class:update=updating disabled=blocked on:click=move|_|start(if updating.get_untracked(){Action::UpdateInstall}else{Action::Install})>{move||w.t(if updating.get(){"community.update"}else{"community.install"})}</button>
    </div></div>
    </div>
    }
}
#[component]
pub fn Panel(
    w: Workspace,
    b: Browser,
    query: RwSignal<String>,
    starred: Memo<HashSet<String>>,
    files: RwSignal<Vec<Script>>,
    toggle: Callback<Option<String>>,
    b_actions: Actions,
) -> impl IntoView {
    b.load(false);
    let rows = Memo::new(move |_| {
        b.catalog.with(|c| {
            starred.with(|stars| {
                files.with(|list| {
                    b.filters
                        .get()
                        .select(&c.entries, &query.get(), stars, list)
                        .into_iter()
                        .map(|i| c.entries[i].clone())
                        .collect::<Vec<_>>()
                })
            })
        })
    });
    view! {
    <main class="main" id="main"><div class="screen">
    <Show when=move||!b.notice.with(String::is_empty)><div role="status" class="community-error"><div class="community-error-text">{b.notice}</div><button class="icon-btn" disabled=b_actions.busy on:click=move|_|b.notice.set(String::new())>{icon("close",14)}</button></div></Show>
    <div class="community-errors" hidden=move||b.error.with(String::is_empty)&&b.catalog.with(|c|c.errors.is_empty())>{b.error}
    {move||b.catalog.get().errors.into_iter().map(|err|view!{<div class="community-error"><div class="community-error-text"><div class="community-error-url">{err.source}</div><div class="community-error-detail">{err.detail}</div></div></div>}).collect_view()}
    </div>
    <div class="community-grid" id="c-grid">
    <Show when=move||b.loading.get()&&rows.with(Vec::is_empty)>{(0..9).map(|_|view!{<div class="c-card c-skeleton"><div class="sk sk-preview"></div><div class="sk sk-title"></div><div class="sk sk-text"></div><div class="sk sk-text sk-text-short"></div><div class="sk sk-foot"></div></div>}).collect_view()}</Show>
    <Show when=move||!b.loading.get()&&rows.with(Vec::is_empty)><div class="empty">{move||w.t("community.emptyCategory")}</div></Show>
    {move||rows.get().into_iter().map(|e|view!{<Card w e starred toggle b b_actions/>}).collect_view()}
    </div></div></main>
    }
}
