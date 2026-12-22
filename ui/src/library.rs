use crate::{icons::icon, settings::Workspace};
use asm_core::metadata::{Script, stem};
use leptos::prelude::*;

#[component]
pub fn Library(
    w: Workspace,
    local: RwSignal<bool>,
    files: Memo<Vec<Script>>,
    saved: Memo<bool>,
    starred: Memo<std::collections::HashSet<String>>,
    pending: RwSignal<bool>,
    update_favorites: Callback<Option<String>>,
    local_files: RwSignal<Vec<Script>>,
    scripts: RwSignal<Vec<String>>,
    load: Callback<String>,
    open: Callback<&'static str>,
    refresh: Callback<bool>,
    busy: RwSignal<bool>,
) -> impl IntoView {
    let selected = RwSignal::new(None::<String>);
    let tab = move |on_disk| {
        selected.set(None);
        local.set(on_disk);
        refresh.run(on_disk);
    };
    let choice = Memo::new(move |_| {
        let selected = selected.get();
        files.with(|items| {
            selected
                .and_then(|name| items.iter().find(|s| s.file == name).cloned())
                .or_else(|| items.first().cloned())
        })
    });
    let details = RwSignal::new(w.prefs.with_untracked(|p| p.details));
    view! {
        <main class="main" id="main">
          <div class="screen">
            <Show when=move || !saved.get()><div class="cat-tabs" id="local-tabs">
              <button class="cat-tab" class:active=move ||local.get() on:click=move |_|tab(true)>{move ||w.t("local.tabLocal")}<span class="count">{move ||local_files.with(Vec::len)}</span></button>
              <button class="cat-tab" disabled>{move ||w.t("local.tabWatched")}</button>
              <button class="cat-tab" class:active=move ||!local.get() on:click=move |_|tab(false)>"Affinity"<span class="count">{move ||scripts.with(Vec::len)}</span></button>
              <button class="gh-btn compact" style="margin-left:auto" on:click=move |_|open.run("folder")>{move ||w.t("settings.openFolder")}</button>
            </div>
            </Show>
            <div id="local-content">
              <Show when=move ||saved.get()&&files.with(Vec::is_empty)&&!pending.get()><div class="empty">{move ||w.t("community.emptyNoFavorites")}</div></Show>
              <div class="library-table">
               <For each=move ||files.get() key=|s|s.clone() children=move |script|{
                  let key=StoredValue::new(stem(&script.file));
                  let installed=Memo::new({let item=script.clone();move |_|scripts.with(|titles|item.installed(titles))});
                  let file=StoredValue::new(script.file);
                  let label=script.info.name;
                  let choose=move || {selected.set(Some(file.get_value()));details.set(true);};
                  view!{
                    <div class="table-row library-row" tabindex="0"
                     class:selected=move ||details.get()&&choice.with(|s|s.as_ref().is_some_and(|s|s.file==file.get_value()))
                     on:click=move |_|choose() on:keydown=move |e|if e.key()=="Enter"{choose();}>
                      <div class="script-art">{icon("code",22)}</div>
                      <div><div class="row-name-head"><Show when=move ||local.get()><button class="row-fav" disabled=move ||pending.get()
                        title=move ||w.t("community.favorites")
                        class:active=move ||starred.with(|keys|keys.contains(&key.get_value()))
                        aria-pressed=move ||starred.with(|keys|keys.contains(&key.get_value())).to_string()
                        on:keydown=move |e|e.stop_propagation()
                        on:click=move |e|{e.stop_propagation();update_favorites.run(Some(file.get_value()));}>{icon("star",13)}</button></Show>
                        <div class="row-name">{label}</div></div><div class="row-desc">{script.info.description}</div></div>
                      <div class="script-meta">{move ||if installed.get(){w.t("ui.installed")}else{w.t("ui.notInstalled")}}</div>
                      <div class="library-actions"><button class="icon-btn" disabled=move ||busy.get() title=move ||w.t("nav.codeEditor")
                       on:click=move |ev|{ev.stop_propagation();load.run(file.get_value());}>{icon("edit",15)}</button></div>
                    </div>
                  }
               }/>
              </div>
            </div>
          </div>
        </main>
        <Show when=move ||details.get()&&choice.get().is_some()>
          <aside id="inspector">
            <div class="panel-title">{move ||w.t("community.details")}<button class="icon-btn" on:click=move |_|details.set(false)>{icon("close",14)}</button></div>
            <div class="script-art">{icon("code",40)}</div>
            <h2>{move ||choice.get().unwrap_or_default().info.name}</h2>
            {move ||choice.get().filter(|_|local.get()).map(|s|{
                let date=js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(s.modified as f64)).to_locale_date_string(&w.prefs.with(|p|p.language.clone()),&wasm_bindgen::JsValue::UNDEFINED);
                view!{<p>{s.info.description}</p><p>{s.info.author} " " {s.info.version}</p><p>{s.file}</p><p>{format!("{:.1} KiB · {}",s.size as f64/1024.,String::from(date))}</p>}
            })}
            <div class="detail-controls">
             <button class="accent-btn compact" disabled=move ||busy.get() on:click=move |_|if let Some(file)=choice.get(){load.run(file.file)}>{icon("edit",15)}{move ||w.t("nav.codeEditor")}</button>
            </div>
          </aside>
        </Show>
    }
}
