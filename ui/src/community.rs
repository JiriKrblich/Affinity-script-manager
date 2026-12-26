mod detail;
pub use detail::Detail;
mod featured;
use crate::{
    call, icon,
    panel::{Panel as RequestPanel, Request},
    settings::Workspace,
};
use asm_core::{
    community::{Catalog, Entry, STATS_TTL, Snapshot, filter::Filters},
    metadata::{Script, stem},
};
use leptos::prelude::*;
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use wasm_bindgen_futures::spawn_local;

fn empty_label(filters: &Filters, query: &str) -> &'static str {
    if !query.trim().is_empty() {
        return "local.noMatches";
    }
    match filters.state.as_str() {
        "missing" => "community.emptyAllSaved",
        "present" => "community.emptyNoneSaved",
        "update" => "community.emptyNoUpdates",
        _ if filters.category == "__favorites" => "community.emptyNoFavorites",
        _ => "community.emptyCategory",
    }
}

fn count_label(w: Workspace, value: u64) -> String {
    w.prefs.with(|p| {
        js_sys::Number::from(value as f64)
            .to_locale_string(&p.language)
            .into()
    })
}

fn summary(w: Workspace, stats: &asm_core::community::Counts) -> String {
    w.t("community.downloadSummary")
        .replace("{total}", &count_label(w, stats.downloads))
        .replace("{week}", &count_label(w, stats.week))
        .replace("{month}", &count_label(w, stats.month))
}

#[derive(Clone, Copy, Default)]
pub struct Browser {
    pub(crate) catalog: RwSignal<Catalog>,
    filters: RwSignal<Filters>,
    pub(crate) loading: RwSignal<bool>,
    generation: RwSignal<u64>,
    pub(crate) error: RwSignal<String>,
    notice: RwSignal<String>,
    pub detail: RwSignal<Option<Entry>>,
}
impl Browser {
    pub fn show_favorites(self) {
        self.filters.update(Filters::show_favorites);
    }

    fn watch_statistics(self) {
        Effect::new(move |_| {
            if self.loading.get() {
                return;
            }
            // Restart the timer after a manual refresh. Disposing this panel
            // also invalidates any response still in flight.
            let pending = RwSignal::new(false);
            let request = Request::new(RequestPanel::Statistics);
            if let Ok(timer) = leptos::leptos_dom::helpers::set_interval_with_handle(
                move || {
                    if pending.try_get_untracked() != Some(false) {
                        return;
                    }
                    pending.set(true);
                    spawn_local(async move {
                        let reply = request
                            .run::<Snapshot>("community_statistics", json!({}))
                            .await;
                        if pending.is_disposed() {
                            return;
                        }
                        pending.set(false);
                        if self.loading.get_untracked() {
                            return;
                        }
                        let Ok(snapshot) = reply else {
                            return;
                        };
                        let changed = self.catalog.with_untracked(|c| {
                            c.entries
                                .iter()
                                .any(|e| e.stats != e.refreshed_counts(&snapshot))
                        });
                        if changed {
                            self.catalog.update(|c| {
                                for entry in &mut c.entries {
                                    entry.stats = entry.refreshed_counts(&snapshot);
                                }
                            });
                        }
                    });
                },
                STATS_TTL,
            ) {
                on_cleanup(move || timer.clear());
            }
        });
    }

    pub(crate) fn repositories_changed(self) {
        // A request made before removing a registry may still be in flight.
        self.generation.update(|id| *id = id.wrapping_add(1));
        self.loading.set(false);
        self.catalog.set(Catalog::default());
        self.detail.set(None);
        self.filters.update(|filters| filters.category.clear());
        self.load(false);
    }

    pub(crate) fn load(self, refresh: bool) {
        if self.loading.get_untracked() {
            return;
        }
        let generation = self.generation.get_untracked();
        self.loading.set(true);
        spawn_local(async move {
            let response = call::<Catalog>("community_catalog", json!({"refresh":refresh})).await;
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            match response {
                Ok(c) => {
                    self.filters.update(|f| f.reconcile_category(&c.entries));
                    self.catalog.set(c);
                    self.error.set(String::new());
                }
                Err(e) => {
                    self.catalog.set(Catalog::default());
                    self.error.set(e)
                }
            }
            self.loading.set(false);
        })
    }
}
#[component]
pub fn Tools(w: Workspace, b: Browser) -> impl IntoView {
    let f = b.filters;
    view! {
    <div class="category-field"><select id="c-category" class="view-select" aria-label=move||w.t("community.category") on:change=move|ev|f.update(|x|x.category=event_target_value(&ev))>
    <option value="" prop:selected=move||f.with(|v|v.category.is_empty())>{move||w.t("community.all")}</option>
    <option value="__favorites" prop:selected=move||f.with(|v|v.category=="__favorites")>{move||w.t("community.favorites")}</option>
    {move||b.catalog.with(|c|c.entries.iter().map(|e|e.category.to_lowercase()).collect::<BTreeSet<_>>()).into_iter().map(|cat|{
    let active=cat.clone();view!{<option value=cat.clone() prop:selected=move||f.with(|v|v.category==active)>{cat.clone()}</option>}
    }).collect_view()}
    </select>{icon("chevronD",14)}</div>
    <button class="icon-btn" class:filtered=move||f.with(|v|!v.state.is_empty()||!v.order.is_empty()) title=move||format!("{} · {}",w.t("community.filterLabel"),w.t("ui.sort")) popovertarget="community-filters" style="anchor-name:--filters">{icon("filters",15)}</button>
    <div class="tool-menu" id="community-filters" popover="auto" style="position-anchor:--filters">
    <label>{move||w.t("ui.sort")}
    <select id="c-sort" aria-label=move||w.t("ui.sort") on:change=move|ev|f.update(|x|x.order=event_target_value(&ev))>
    {[("",""),("downloads","community.mostDownloaded"),("downloads-asc","community.leastDownloaded"),("week","community.trending"),("recent","community.recentlyAdded"),("category","community.category"),("author","community.author")].into_iter().map(|(value,key)|view!{<option value=value prop:selected=move||f.with(|v|v.order==value)>{move||if key.is_empty(){"A — Z".into()}else{w.t(key)}}</option>}).collect_view()}
    </select></label>
    <label>{move||w.t("community.filterLabel")}
    <select id="c-library-filter" aria-label=move||w.t("community.filterLabel") on:change=move|ev|f.update(|x|x.state=event_target_value(&ev))>
    {[("","community.allStates"),("present","community.inLibrary"),("missing","community.notInLibrary"),("update","community.updatesAvailable")].into_iter().map(|(value,key)|view!{<option value=value prop:selected=move||f.with(|v|v.state==value)>{move||w.t(key)}</option>}).collect_view()}
    </select></label></div>
    }
}
#[component]
pub fn Menu(
    w: Workspace,
    b: Browser,
    share: crate::share::Share,
    open: Callback<&'static str>,
    navigate: Callback<&'static str>,
    busy: RwSignal<bool>,
) -> impl IntoView {
    let summary = move || {
        b.catalog.with(|c| {
            let sources = c
                .entries
                .iter()
                .map(|e| &e.source)
                .chain(c.errors.iter().map(|e| &e.source))
                .collect::<HashSet<_>>()
                .len();
            w.t(if sources == 1 {
                "ui.oneRepo"
            } else {
                "community.countSummary"
            })
            .replace("{scripts}", &c.entries.len().to_string())
            .replace("{repositories}", &sources.to_string())
        })
    };
    view! {
    <button class="icon-btn" title=move||w.t("nav.community") popovertarget="community-actions" style="anchor-name:--more">{icon("more",15)}</button>
    <div class="tool-menu" id="community-actions" popover="auto" style="position-anchor:--more">
    <div id="c-summary">{summary}</div>
    <button class="gh-btn compact" popovertarget="community-actions" popovertargetaction="hide" on:click=move|_|open.run("community")>{icon("github",13)}{move||w.t("community.source")}</button>
    <button class="gh-btn compact" popovertarget="community-actions" popovertargetaction="hide" on:click=move|_|{w.repositories_requested.set(true);navigate.run("app-settings")}>{icon("gear",13)}{move||w.t("community.manageRepos")}</button>
    <button class="accent-btn compact" popovertarget="community-actions" popovertargetaction="hide" disabled=busy on:click=move|_|share.set(Some(asm_core::community::share::Source::Template))>{icon("plus",13)}{move||w.t("community.submitScript")}</button>
    <button class="gh-btn compact" popovertarget="community-actions" popovertargetaction="hide" title=move||w.t("affinityStatus.refresh") disabled=b.loading on:click=move|_|b.load(true)>{icon("update",14)}{move||w.t("affinityStatus.refresh")}</button></div>
    }
}

use asm_core::community::{Action, Availability, Receipt};
#[derive(Clone, Copy)]
pub struct Actions {
    pub updates: crate::updates::Updates,
    pub files: Memo<Vec<Script>>,
    pub aliases: Memo<HashSet<String>>,
    pub edited_file: Memo<Option<String>>,
    pub dirty: Memo<bool>,
    pub busy: RwSignal<bool>,
    pub refresh: Callback<bool>,
    pub request_run: Callback<crate::run::Target>,
}
impl Actions {
    fn availability(self, item: StoredValue<Entry>) -> Memo<Availability> {
        Memo::new(move |_| {
            item.with_value(|e| {
                self.aliases
                    .with(|keys| self.files.with(|files| e.availability(files, keys)))
            })
        })
    }

    fn update(self, e: &Entry) -> Option<Script> {
        self.files.with(|list| e.update_target(list).cloned())
    }
    fn start(self, w: Workspace, b: Browser, e: &Entry, action: Action) {
        if self.busy.get_untracked() {
            return;
        }
        if matches!(action, Action::Update | Action::UpdateInstall) {
            if let Some(previous) = untrack(|| self.update(e)) {
                self.updates
                    .selection
                    .set(vec![asm_core::community::updates::Update {
                        previous,
                        next: e.clone(),
                    }]);
            }
            return;
        }
        let args = json!({"source":e.source,"id":e.id,"version":e.version,"action":action,"previous":null});
        self.busy.set(true);
        let title = e.name.clone();
        spawn_local(async move {
            if action == Action::Install && !crate::library::confirm_install(w, &title).await {
                self.busy.set(false);
                return;
            }
            b.notice.set(untrack(|| w.t("action.downloading")));
            let result = call::<Receipt>("community_script", args).await;
            let msg = match result {
                Err(err) => format!("{} · {err}", untrack(|| w.t("action.download"))),
                Ok(Receipt::MissingLocal) => untrack(|| w.t("community.scriptUnavailable")),
                Ok(Receipt::LocalFailure(err)) => {
                    format!("{} · {err}", untrack(|| w.t("action.save")))
                }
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
fn InstallControls(
    w: Workspace,
    state: Memo<Availability>,
    busy: RwSignal<bool>,
    start: Callback<Action>,
    class: &'static str,
    #[prop(optional)] save_class: Option<&'static str>,
) -> impl IntoView {
    let blocked = move || busy.get() || state.get().blocked();
    let update = move || state.get() == Availability::Update;
    let present = move || state.get() == Availability::Present;
    view! {
        {save_class.map(|style|view!{
            <button class=style disabled=blocked title=move||w.t(match state.get(){
                Availability::Update=>"update.saveOnly",
                Availability::Missing=>"community.saveCopy",
                other=>other.label(),
            }) on:click=move|ev|{ev.stop_propagation();start.run(if state.get_untracked()==Availability::Update{Action::Update}else{Action::Save})}>{icon("download",14)}</button>
        })}
        <button class=class class:update=update class:installed=present disabled=blocked
            on:click=move|ev|{ev.stop_propagation();start.run(if state.get_untracked()==Availability::Update{Action::UpdateInstall}else{Action::Install})}>
            <Show when=present>{icon("check",13)}</Show>
            {move||w.t(state.get().label())}
        </button>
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
    let state = b_actions.availability(item);
    let blocked = move || disabled || b_actions.busy.get();
    let key = stem(&e.name);
    let target = key.clone();
    let broken = RwSignal::new(false);
    let image = e.image;
    let preview = image.starts_with("https://raw.githubusercontent.com/");
    view! {
    <div class="c-card" tabindex="0" on:click=move|_|b.detail.set(Some(item.get_value())) on:keydown=move|ev|if ev.key()=="Enter"&&!crate::ime_key(&ev){b.detail.set(Some(item.get_value()))}>
    <div class="c-card-preview">
      <Show when=move||preview&&!broken.get() fallback=move||{
        let label=move||w.t(if preview{"community.previewUnavailable"}else{"community.noPreview"});
        view!{<div class="c-card-preview-ph" title=label aria-label=label role="img">
          {icon("code",18)}<span>{label}</span>
        </div>}
      }>
        <img src=image.clone() alt="" loading="lazy" referrerpolicy="no-referrer" on:error=move|_|broken.set(true)/>
      </Show>
    </div>
    <div class="card-summary">
    <div class="top-row"><h3>{e.name}</h3><div class="card-actions" on:click=move|ev|ev.stop_propagation() on:keydown=move|ev|ev.stop_propagation()>
    <Show when=move||e.featured && w.prefs.with(|p|p.featured)><span class="c-featured-badge">{move||w.t("community.featured")}</span></Show>
    <span class="tag">"v"{e.version}</span>
    <button class="icon-btn c-favorite" class:active=move||starred.with(|s|s.contains(&key)) title=move||w.t("community.favorites") on:click=move|_|toggle.run(Some(target.clone()))>{icon("star",14)}</button>
    </div></div>
    <div class="author">{e.stats.map(|s|{let accessible=s.clone();let total=s.downloads;view!{<span class="community-downloads" title=move||summary(w,&s) aria-label=move||summary(w,&accessible)>{icon("download",13)}{move||count_label(w,total)}</span>}})}{move||w.t("community.by").replace("{author}",&e.author)}</div>
    <div class="desc">{e.description}</div>
    {e.problem.map(|_|view!{<div class="community-unavailable-note">{move||w.t("community.scriptUnavailableHelp")}</div>})}
    </div>
    <div class="foot"><span class="tag">{e.category.to_lowercase()}</span>
    <div style="display:flex;gap:6px;align-items:center" on:click=move|ev|ev.stop_propagation() on:keydown=move|ev|ev.stop_propagation()>
    <button class="icon-btn" title=move||w.t("community.runWithoutInstall") disabled=blocked on:click=move|_|start(Action::Run)>{icon("play",13)}</button>
    <InstallControls w state busy=b_actions.busy start=Callback::new(start) class="install-btn" save_class="icon-btn c-save"/>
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
    toggle: Callback<Option<String>>,
    b_actions: Actions,
) -> impl IntoView {
    b.watch_statistics();
    let rows = Memo::new(move |_| {
        b.catalog.with(|c| {
            starred.with(|stars| {
                b_actions.files.with(|list| {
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
    {move||b.catalog.with(|catalog|catalog.errors.clone()).into_iter().map(|err|{
        let title=if err.source==asm_core::community::DEFAULT_REPO {w.t("community.mainUnavailable")} else {w.t("community.repoUnavailable")};
        let help=match err.reason.as_str(){
            "invalid-json"=>w.t("community.badRegistry"),
            "unavailable"=>w.t("community.missingRegistry"),
            _=>w.t("community.checkConnection"),
        };
        view!{<div class="community-error" role="status">
            <span class="community-error-ico" aria-hidden="true">"!"</span>
            <div class="community-error-text">
              <div class="community-error-title">{title}</div>
              <div class="community-error-body">{help}</div>
              <div class="community-error-url">{err.source}</div>
              <div class="community-error-detail">{err.detail}</div>
            </div>
        </div>}
    }).collect_view()}
    </div>
    <div class="community-grid" id="c-grid">
    <featured::Featured w b actions=b_actions query/>
    <Show when=move||b.loading.get()&&rows.with(Vec::is_empty)>{(0..9).map(|_|view!{<div class="c-card c-skeleton"><div class="sk sk-preview"></div><div class="sk sk-title"></div><div class="sk sk-text"></div><div class="sk sk-text sk-text-short"></div><div class="sk sk-foot"></div></div>}).collect_view()}</Show>
    <Show when=move||!b.loading.get()&&rows.with(Vec::is_empty)&&b.error.with(String::is_empty)&&b.catalog.with(|c|!c.entries.is_empty()||c.errors.is_empty())><div class="empty" role="status">{move||w.t(b.filters.with(|filters|query.with(|q|empty_label(filters,q))))}</div></Show>
    {move||rows.get().into_iter().map(|e|view!{<Card w e starred toggle b b_actions/>}).collect_view()}
    </div></div></main>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_library_filters_take_priority_over_category() {
        let mut filters = Filters::default();
        assert_eq!(empty_label(&filters, ""), "community.emptyCategory");
        filters.show_favorites();
        assert_eq!(empty_label(&filters, " "), "community.emptyNoFavorites");
        for (state, expected) in [
            ("missing", "community.emptyAllSaved"),
            ("present", "community.emptyNoneSaved"),
            ("update", "community.emptyNoUpdates"),
        ] {
            filters.state = state.into();
            assert_eq!(empty_label(&filters, ""), expected);
            assert_eq!(empty_label(&filters, "query"), "local.noMatches");
        }
    }
}
