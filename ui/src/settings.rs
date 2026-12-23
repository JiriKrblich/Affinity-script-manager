use crate::call;
use asm_core::{
    language::Dictionary,
    preferences::{Preferences, SIZES, TONES},
};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

pub const VIEW_MODES: [(&str, &str); 3] = [
    ("list", "ui.list"),
    ("grid", "ui.grid"),
    ("compact", "ui.compact"),
];

#[derive(Clone, Deserialize, Default)]
pub struct Settings {
    pub preferences: Preferences,
    active: String,
    profiles: Vec<String>,
    report: Option<Report>,
    load_error: Option<String>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    scripts: usize,
    has_workspace: bool,
    custom_folder: bool,
    missing_folders: usize,
}

#[derive(Clone, Copy)]
pub struct Workspace {
    pub prefs: RwSignal<Preferences>,
    pub open: RwSignal<bool>,
    pub repositories_requested: RwSignal<bool>,
    settings: RwSignal<Settings>,
    saving: RwSignal<bool>,
    error: RwSignal<String>,
    labels: Memo<Dictionary>,
}

impl Workspace {
    pub fn init(page: RwSignal<&'static str>) -> Self {
        let prefs = RwSignal::new(Preferences::default());
        let language = Memo::new(move |_| prefs.with(|p| p.language.clone()));
        let this = Self {
            prefs,
            open: RwSignal::new(false),
            repositories_requested: RwSignal::new(false),
            settings: RwSignal::new(Settings::default()),
            saving: RwSignal::new(false),
            error: RwSignal::new(String::new()),
            labels: Memo::new(move |_| language.with(|id| Dictionary::new(id))),
        };
        Effect::new(move |_| {
            let pref = prefs.get();
            let html = document().document_element().unwrap();
            let body = document().body().unwrap();
            let _ = html.set_attribute("data-appearance", &pref.appearance);
            let _ = html.set_attribute("lang", &pref.language);
            let _ = body.set_attribute("data-tone", &pref.tone);
            let _ = body.set_attribute("data-glass", if pref.glass { "yes" } else { "no" });
        });
        spawn_local(async move {
            match call::<Settings>("settings", json!({})).await {
                Ok(settings) => {
                    if let Some(error) = &settings.load_error {
                        this.error.set(error.clone());
                    }
                    let recovery = settings.load_error.is_some();
                    if !recovery
                        && window().location().hash().is_ok_and(|hash| hash.is_empty())
                        && page.get_untracked() == "local"
                    {
                        page.set(settings.preferences.start_page());
                    }
                    this.prefs.set(settings.preferences.clone());
                    this.settings.set(settings);
                    if recovery || window().location().hash().as_deref() == Ok("#settings") {
                        this.open.set(true);
                    }
                }
                Err(e) => {
                    this.error.set(e);
                    this.open.set(true);
                }
            }
        });
        this
    }
    pub fn profile_ready(self) -> bool {
        self.settings.with(|s| !s.active.is_empty())
    }
    pub fn persist(self, change: impl FnOnce(&mut Preferences)) {
        if self.settings.with_untracked(|s| s.active.is_empty()) {
            return;
        }
        self.prefs.update(change);
        if self.saving.get_untracked() {
            return;
        }
        self.saving.set(true);
        self.error.set(String::new());
        let expected = self.settings.with_untracked(|s| s.active.clone());
        spawn_local(async move {
            // Keep at most one disk write in flight. A burst of changes needs
            // only the newest complete snapshot after the current write.
            loop {
                let preferences = self.prefs.get_untracked();
                let result = call::<()>(
                    "save_settings",
                    json!({"preferences":preferences,"expected":expected}),
                )
                .await;
                let latest = self.prefs.with_untracked(|p| *p == preferences);
                match result {
                    Ok(()) => self.settings.update(|s| s.preferences = preferences),
                    Err(e) if latest => {
                        self.prefs
                            .set(self.settings.with_untracked(|s| s.preferences.clone()));
                        self.error.set(e);
                        self.open.set(true);
                    }
                    Err(_) => (),
                }
                if latest {
                    break;
                }
            }
            self.saving.set(false);
        });
    }
    pub fn t(self, key: &str) -> String {
        self.labels.with(|d| d.get(key).to_owned())
    }
}

#[component]
pub fn Panel(
    browser: crate::community::Browser,
    watched: crate::watched::Watched,
    workspace: Workspace,
    dirty: Memo<bool>,
    query: RwSignal<String>,
) -> impl IntoView {
    let w = workspace;
    let p = w.prefs;
    let pending = RwSignal::new(false);
    let active = w.settings.with_untracked(|s| s.active.clone());
    let recovery = w.settings.with_untracked(|s| s.load_error.is_some());
    let profiles = w.settings.with_untracked(|s| s.profiles.clone());
    let chosen = RwSignal::new(if recovery {
        profiles.first().cloned().unwrap_or_default()
    } else {
        active.clone()
    });
    let category = RwSignal::new(if w.repositories_requested.get_untracked() {
        "repositories"
    } else {
        "general"
    });
    w.repositories_requested.set(false);
    let hidden = move |section: &str, keys: &[&str]| {
        let text = query.get().trim().to_lowercase();
        if text.is_empty() {
            return section != category.get();
        }
        !keys
            .iter()
            .filter(|&&key| key != "ui.tone" || p.with(|prefs| prefs.appearance == "dark"))
            .any(|key| w.t(key).to_lowercase().contains(&text))
    };
    let switch = move |_| {
        if dirty.get_untracked() || pending.get_untracked() || w.saving.get_untracked() {
            return;
        }
        pending.set(true);
        spawn_local(async move {
            if !crate::message(untrack(|| w.t("profiles.confirm")), true).await {
                pending.set(false);
                return;
            }
            match call::<Settings>("switch_profile", json!({"name":chosen.get_untracked()})).await {
                Ok(_) => {
                    let _ = window().location().reload();
                }
                Err(e) => w.error.set(e),
            }
            pending.set(false);
        });
    };
    let report = w.settings.with_untracked(|s| s.report.clone());
    let selector = view! {
         <h2>{move ||w.t("profiles.title")}</h2>
         <div class="option-row"><select class="view-select" aria-label=move ||w.t("profiles.title") on:change=move |ev|chosen.set(event_target_value(&ev))>
           {profiles.into_iter().map(|name|{let selected=name==chosen.get_untracked();view!{<option selected=selected>{name}</option>}}).collect_view()}
         </select>
         <button class="gh-btn compact" disabled=move ||pending.get()||w.saving.get()||dirty.get()||chosen.get().is_empty()||chosen.get()==active on:click=switch>{move ||w.t("profiles.switch")}</button></div>
    };
    if recovery {
        return view! {
            <main class="main" id="main">
                <div class="screen app-settings-screen">
                    <section class="settings-card">
                        <p>{move ||w.t("profiles.recovery")}</p>
                        {selector}
                        <p class="settings-error" role="alert">{move ||w.error.get()}</p>
                        {move ||dirty.get().then(||w.t("profiles.unsaved"))}
                    </section>
                </div>
            </main>
        }
        .into_any();
    }
    let language_names = [
        ("en", "English"),
        ("cs", "Čeština"),
        ("de", "Deutsch"),
        ("fr", "Français"),
        ("es", "Español"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("zh-CN", "简体中文"),
    ];
    view! {
        <main class="main" id="main">
        <div class="screen app-settings-screen">
         <nav class="settings-categories" aria-label=move ||w.t("settings.categoriesLabel")>
            {[("general","settings.general"),("folders","settings.folders"),("editor","settings.editor"),("repositories","settings.repositories")].into_iter().map(|(name,key)|view!{
              <button data-settings-category=name class:active=move ||category.get()==name
                on:click=move |_|{category.set(name);query.set(String::new());}>{move ||w.t(key)}</button>
            }).collect_view()}
         </nav>
         <section class="settings-card workspace-settings" data-settings-panel="general" hidden=move ||hidden("general",&["ui.workspace","ui.start","ui.appearance","ui.tone","ui.liquidGlass","community.details","community.featured","nav.myScripts","community.favorites","ui.updates","nav.community","ui.list","ui.grid","ui.compact"])>
           <h2>{move ||w.t("ui.workspace")}</h2>
         <label class="option-row">{move||w.t("ui.start")}
           <select class="view-select" on:change=move |ev|w.persist(|v|v.start=event_target_value(&ev))>
           {asm_core::preferences::STARTS.into_iter().map(|route|view!{<option value=route prop:selected=move||p.with(|v|v.start==route)>{move||w.t(crate::nav::title(route))}</option>}).collect_view()}
           </select>
         </label>
         <label class="option-row">{move ||w.t("ui.appearance")}
           <select class="view-select" on:change=move |ev|w.persist(|v|v.appearance=event_target_value(&ev))>
            <option value="dark" prop:selected=move ||p.with(|v|v.appearance=="dark")>{move ||w.t("ui.dark")}</option>
            <option value="light" prop:selected=move ||p.with(|v|v.appearance=="light")>{move ||w.t("ui.light")}</option>
           </select>
         </label>
         <label class="option-row">{move ||w.t("ui.tone")}
           <select id="setting-tone" class="view-select" on:change=move |ev|w.persist(|v|v.tone=event_target_value(&ev))>
           {TONES.into_iter().map(|tone|view!{<option prop:selected=move ||p.with(|v|v.tone==tone)>{tone}</option>}).collect_view()}
           </select>
         </label>
         <label class="option-row">{move ||w.t("ui.liquidGlass")}<input type="checkbox" class="option-switch" role="switch" prop:checked=move ||p.with(|v|v.glass) on:change=move |ev|w.persist(|v|v.glass=event_target_checked(&ev))/></label>
         <label class="option-row">{move ||w.t("community.details")}<input type="checkbox" class="option-switch" role="switch" prop:checked=move ||p.with(|v|v.details) on:change=move |ev|w.persist(|v|v.details=event_target_checked(&ev))/></label>
         <label class="option-row">{move ||w.t("community.featured")}<input type="checkbox" class="option-switch" role="switch" prop:checked=move ||p.with(|v|v.featured) on:change=move |ev|w.persist(|v|v.featured=event_target_checked(&ev))/></label>
         {["local","favorites","updates","community"].into_iter().map(|route|view! {
             <label class="option-row">{move||w.t(crate::nav::title(route))}
               <select class="view-select" on:change=move|ev|w.persist(|prefs|prefs.set_view(route,&event_target_value(&ev)))>
                {crate::settings::VIEW_MODES.into_iter().map(|(mode,key)|view!{
                    <option value=mode prop:selected=move||p.with(|prefs|prefs.view(route)==mode)>{move||w.t(key)}</option>
                }).collect_view()}
               </select>
             </label>
         }).collect_view()}
         </section>
         <section class="settings-card" data-settings-panel="general" hidden=move ||hidden("general",&["settings.language","settings.languageDescription"])>
         <h2>{move ||w.t("settings.language")}</h2>
         <p>{move ||w.t("settings.languageDescription")}</p>
         <label class="option-row">{move ||w.t("settings.language")}
           <select class="view-select" on:change=move |ev|{let language=event_target_value(&ev);w.persist(|v|v.language=language);}>
             {language_names.into_iter().map(|(id,name)|view!{<option value=id prop:selected=move ||p.with(|v|v.language==id)>{name}</option>}).collect_view()}
           </select>
         </label>
         </section>
         <section class="settings-card" data-settings-panel="editor" hidden=move ||hidden("editor",&["settings.editor","settings.indentWith","settings.tabWidth","ui.size","ui.wrap"])>
         <h2>{move ||w.t("settings.editor")}</h2>

         <label class="option-row">{move ||w.t("ui.size")}
           <select class="view-select" on:change=move |ev|w.persist(|v|v.size=event_target_value(&ev).parse().unwrap_or(13))>
           {SIZES.into_iter().map(|n|view!{<option value=n prop:selected=move ||p.with(|v|v.size==n)>{n}" px"</option>}).collect_view()}
           </select>
         </label>
         <label class="option-row">{move ||w.t("settings.indentWith")}
           <select class="view-select" on:change=move |ev|w.persist(|v|v.tabs=event_target_value(&ev)=="tabs")>
             <option value="spaces" prop:selected=move ||p.with(|v|!v.tabs)>{move ||w.t("settings.spaces")}</option>
             <option value="tabs" prop:selected=move ||p.with(|v|v.tabs)>{move ||w.t("settings.tabs")}</option>
           </select>
         </label>
         <label class="option-row">{move ||w.t("settings.tabWidth")}
           <select class="view-select" on:change=move |ev|w.persist(|v|v.tab_size=event_target_value(&ev).parse().unwrap_or(2))>
           {(1..=8u8).map(|n|view!{<option value=n prop:selected=move ||p.with(|v|v.tab_size==n)>{n}</option>}).collect_view()}
           </select>
         </label>
         <label class="option-row">{move ||w.t("ui.wrap")}<input type="checkbox" class="option-switch" role="switch" prop:checked=move ||p.with(|v|v.wrap) on:change=move |ev|w.persist(|v|v.wrap=event_target_checked(&ev))/></label>
         </section>
         <section class="settings-card" data-settings-panel="folders" hidden=move ||hidden("folders",&["profiles.title","settings.folders","settings.watchedFolders","settings.addWatchedFolder","settings.mainFolder","settings.changeFolder"])>
         <crate::folders::MainFolder w dirty/>
         <crate::watched::Controls w watched/>
         {selector}
         {report.map(|r|view!{<small>{move ||format!("{} {} {}", w.t("profiles.summary").replace("{n}",&r.scripts.to_string()).replace("{m}",&r.missing_folders.to_string()),if r.has_workspace{String::new()}else{w.t("profiles.noExport")},if r.custom_folder{w.t("profiles.linked")}else{String::new()})}</small>})}
         {move ||dirty.get().then(||w.t("profiles.unsaved"))}
         </section>
         <section class="settings-card" id="settings-repositories" data-settings-panel="repositories" hidden=move ||hidden("repositories",&["settings.repositories","settings.repositoriesDescription","settings.repoUrl"])>
           <Repositories w browser/>
         </section>
         <div role="alert" class="settings-error">{move ||w.error.get()}</div>
        </div></main>
    }.into_any()
}

#[component]
fn Repositories(w: Workspace, browser: crate::community::Browser) -> impl IntoView {
    let repos = RwSignal::new(Vec::<String>::new());
    let pending = RwSignal::new(true);
    let input = RwSignal::new(String::new());
    let error = RwSignal::new(String::new());
    spawn_local(async move {
        match call("repositories", json!({})).await {
            Ok(rows) => {
                repos.try_set(rows);
            }
            Err(e) => {
                error.try_set(e);
            }
        }
        pending.try_set(false);
    });
    let change = move |url: String, remove: bool| {
        if pending.get_untracked() || url.trim().is_empty() {
            return;
        }
        error.set(String::new());
        pending.set(true);
        spawn_local(async move {
            if remove
                && !crate::message(
                    format!("{} · {url}?", untrack(|| w.t("action.remove"))),
                    true,
                )
                .await
            {
                pending.try_set(false);
                return;
            }
            match call("change_repository", json!({"url":url,"remove":remove})).await {
                Ok(rows) => {
                    browser.repositories_changed();
                    repos.try_set(rows);
                    if !remove {
                        input.try_set(String::new());
                    }
                }
                Err(e) => {
                    error.try_set(e);
                }
            }
            pending.try_set(false);
        });
    };
    view! {
        <h2>{move ||w.t("settings.repositories")}</h2>
        <p>{move ||w.t("settings.repositoriesDescription")}</p>
        <form class="add-repo" on:submit=move |ev|{ev.prevent_default();change(input.get_untracked(),false)}>
          <input id="settings-repo-input" type="text" aria-label=move ||w.t("settings.repoUrl") placeholder="https://github.com/user/repository" autocomplete="off" disabled=move ||pending.get() prop:value=move ||input.get() on:input=move |ev|input.set(event_target_value(&ev))/>
          <button type="submit" class="accent-btn compact" disabled=move ||pending.get()||input.with(|s|s.trim().is_empty())>{move ||w.t("action.add")}</button>
        </form>
        <p role="alert" class="settings-error">{error}</p>
        <div class="settings-repo-list">
            <For each=move ||repos.get() key=|url|url.clone() children=move |url|{
                let name=url.strip_prefix("https://raw.githubusercontent.com/").map(|s|s.split('/').take(2).collect::<Vec<_>>().join("/")).unwrap_or_else(||url.clone());
                let default=url==asm_core::community::DEFAULT_REPO;
                view!{
                    <div class="repo-row">
                        <div class="name" title=url.clone()>{name}</div>
                        {if default{
                            view!{<span class="kind">{move ||w.t("settings.defaultRepo")}</span>}.into_any()
                        }else{
                            view!{<button class="gh-btn compact danger" disabled=move ||pending.get() on:click=move |_|change(url.clone(),true)>{move ||w.t("action.remove")}</button>}.into_any()
                        }}
                    </div>
                }
            }/>
        </div>
    }
}
