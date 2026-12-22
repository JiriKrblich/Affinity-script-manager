use crate::call;
use asm_core::{
    language::Dictionary,
    preferences::{Preferences, SIZES, TONES},
};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Deserialize, Default)]
pub struct Settings {
    pub preferences: Preferences,
    active: String,
    profiles: Vec<String>,
    report: Option<Report>,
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
    settings: RwSignal<Settings>,
    error: RwSignal<String>,
    labels: RwSignal<Dictionary>,
}

impl Workspace {
    pub fn init() -> Self {
        let prefs = RwSignal::new(Preferences::default());
        let this = Self {
            prefs,
            open: RwSignal::new(false),
            settings: RwSignal::new(Settings::default()),
            error: RwSignal::new(String::new()),
            labels: RwSignal::new(Dictionary::new("en")),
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
                    this.apply(settings.preferences.clone());
                    this.settings.set(settings);
                    if window().location().hash().as_deref() == Ok("#settings") {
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
    fn apply(self, pref: Preferences) {
        self.labels.set(Dictionary::new(&pref.language));
        self.prefs.set(pref);
    }
    pub fn persist(self, change: impl FnOnce(&mut Preferences)) {
        self.prefs.update(change);
        let preferences = self.prefs.get_untracked();
        self.settings
            .update(|s| s.preferences = preferences.clone());
        spawn_local(async move {
            if let Err(e) = call::<()>("save_settings", json!({"preferences":preferences})).await {
                self.error.set(e);
                self.open.set(true);
            }
        });
    }
    pub fn t(self, key: &str) -> String {
        self.labels.with(|d| d.get(key).to_owned())
    }
}

#[component]
pub fn Panel(workspace: Workspace, dirty: RwSignal<bool>) -> impl IntoView {
    let w = workspace;
    let p = w.prefs;
    let pending = RwSignal::new(false);
    let active = w.settings.with_untracked(|s| s.active.clone());
    let chosen = RwSignal::new(active.clone());
    let close = move |_| {
        w.apply(w.settings.with_untracked(|s| s.preferences.clone()));
        w.open.set(false);
    };
    let save = move |_| {
        pending.set(true);
        let preferences = p.get_untracked();
        spawn_local(async move {
            match call::<()>("save_settings", json!({"preferences":preferences})).await {
                Ok(()) => {
                    w.settings.update(|s| s.preferences = preferences);
                    w.error.set(String::new());
                    w.open.set(false);
                }
                Err(e) => w.error.set(e),
            }
            pending.set(false);
        });
    };
    let switch = move |_| {
        if dirty.get_untracked()
            || !window()
                .confirm_with_message(&w.t("profiles.confirm"))
                .unwrap_or(false)
        {
            return;
        }
        pending.set(true);
        spawn_local(async move {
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
    let profiles = w.settings.with_untracked(|s| s.profiles.clone());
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
    let can_save = !profiles.is_empty();
    view! {
        <div class="modal-backdrop">
        <section class="modal pref-panel" role="dialog" aria-modal="true" aria-labelledby="prefs-title">
         <div class="pref-content"><h2 id="prefs-title">{move ||w.t("nav.appSettings")}</h2>
         <label>{move ||w.t("settings.language")}
           <select on:change=move |ev|{let mut next=p.get_untracked();next.language=event_target_value(&ev);w.apply(next);}>
             {language_names.into_iter().map(|(id,name)|view!{<option value=id selected=move ||p.with(|v|v.language==id)>{name}</option>}).collect_view()}
           </select>
         </label>
         <label>{move ||w.t("ui.appearance")}
           <select on:change=move |ev|p.update(|v|v.appearance=event_target_value(&ev))>
            <option value="dark" selected=move ||p.with(|v|v.appearance=="dark")>{move ||w.t("ui.dark")}</option>
            <option value="light" selected=move ||p.with(|v|v.appearance=="light")>{move ||w.t("ui.light")}</option>
           </select>
         </label>
         <label>{move ||w.t("ui.tone")}
           <select on:change=move |ev|p.update(|v|v.tone=event_target_value(&ev))>
           {TONES.into_iter().map(|tone|view!{<option selected=move ||p.with(|v|v.tone==tone)>{tone}</option>}).collect_view()}
           </select>
         </label>
         <label>{move ||w.t("ui.liquidGlass")}<input type="checkbox" class="option-switch" role="switch" prop:checked=move ||p.with(|v|v.glass) on:change=move |ev|p.update(|v|v.glass=event_target_checked(&ev))/></label>
         <h3>{move ||w.t("settings.editor")}</h3>
         <label>{move ||w.t("ui.size")}
           <select on:change=move |ev|p.update(|v|v.size=event_target_value(&ev).parse().unwrap_or(13))>
           {SIZES.into_iter().map(|n|view!{<option value=n selected=move ||p.with(|v|v.size==n)>{n}" px"</option>}).collect_view()}
           </select>
         </label>
         <label>{move ||w.t("settings.indentWith")}
           <select on:change=move |ev|p.update(|v|v.tabs=event_target_value(&ev)=="tabs")>
             <option value="spaces" selected=move ||p.with(|v|!v.tabs)>{move ||w.t("settings.spaces")}</option>
             <option value="tabs" selected=move ||p.with(|v|v.tabs)>{move ||w.t("settings.tabs")}</option>
           </select>
         </label>
         <label>{move ||w.t("settings.tabWidth")}
           <select on:change=move |ev|p.update(|v|v.tab_size=event_target_value(&ev).parse().unwrap_or(2))>
           {(1..=8u8).map(|n|view!{<option value=n selected=move ||p.with(|v|v.tab_size==n)>{n}</option>}).collect_view()}
           </select>
         </label>
         <label>{move ||w.t("ui.wrap")}<input type="checkbox" class="option-switch" role="switch" prop:checked=move ||p.with(|v|v.wrap) on:change=move |ev|p.update(|v|v.wrap=event_target_checked(&ev))/></label>
         <h3>{move ||w.t("profiles.title")}</h3>
         <label><select aria-label="Profile" on:change=move |ev|chosen.set(event_target_value(&ev))>
           {profiles.into_iter().map(|name|{let selected=name==active;view!{<option selected=selected>{name}</option>}}).collect_view()}
         </select>
         <button class="gh-btn compact" disabled=move ||pending.get()||dirty.get()||chosen.get()==active on:click=switch>{move ||w.t("profiles.switch")}</button></label>
         {report.map(|r|view!{<small>{move ||format!("{} {} {}", w.t("profiles.summary").replace("{n}",&r.scripts.to_string()).replace("{m}",&r.missing_folders.to_string()),if r.has_workspace{String::new()}else{w.t("profiles.noExport")},if r.custom_folder{w.t("profiles.linked")}else{String::new()})}</small>})}
         {move ||dirty.get().then(||w.t("profiles.unsaved"))}
         <div role="alert">{move ||w.error.get()}</div>
         </div><div class="modal-actions"><button class="gh-btn" disabled=move ||pending.get() on:click=close>{move ||w.t("action.cancel")}</button>
         <button class="accent-btn" disabled=move ||pending.get()||!can_save on:click=save>{move ||w.t("action.save")}</button></div>
        </section></div>
    }
}
