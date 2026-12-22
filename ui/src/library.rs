use crate::{icons::icon, settings::Workspace};
use leptos::prelude::*;

#[component]
pub fn Library(
    w: Workspace,
    local: RwSignal<bool>,
    files: Memo<Vec<String>>,
    local_files: RwSignal<Vec<String>>,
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
                .filter(|name| items.contains(name))
                .or_else(|| items.first().cloned())
        })
    });
    let details = RwSignal::new(w.prefs.with_untracked(|p| p.details));
    view! {
        <main class="main" id="main">
          <div class="screen">
            <div class="cat-tabs" id="local-tabs">
              <button class="cat-tab" class:active=move ||local.get() on:click=move |_|tab(true)>{move ||w.t("local.tabLocal")}<span class="count">{move ||local_files.with(Vec::len)}</span></button>
              <button class="cat-tab" disabled>{move ||w.t("local.tabWatched")}</button>
              <button class="cat-tab" class:active=move ||!local.get() on:click=move |_|tab(false)>"Affinity"<span class="count">{move ||scripts.with(Vec::len)}</span></button>
              <button class="gh-btn compact" style="margin-left:auto" on:click=move |_|open.run("folder")>{move ||w.t("settings.openFolder")}</button>
            </div>
            <div id="local-content">
              <div class="library-table">
               <For each=move ||files.get() key=|s|s.clone() children=move |name|{
                  let file=StoredValue::new(name);
                  let label=file.with_value(|s|s.trim_end_matches(".js").to_owned());
                  let choose=move || {selected.set(Some(file.get_value()));details.set(true);};
                  view!{
                    <div class="table-row library-row" tabindex="0"
                     class:selected=move ||details.get()&&choice.get().as_ref()==Some(&file.get_value())
                     on:click=move |_|choose() on:keydown=move |e|if e.key()=="Enter"{choose();}>
                      <div class="script-art">{icon("code",22)}</div>
                      <div><div class="row-name-head"><div class="row-name">{label}<span class="row-ext">".js"</span></div></div></div>
                      <div class="script-meta">{move ||if local.get(){w.t("local.tabLocal")}else{w.t("ui.installed")}}</div>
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
            <h2>{move ||choice.get().unwrap_or_default()}</h2>
            <div class="detail-controls">
             <button class="accent-btn compact" disabled=move ||busy.get() on:click=move |_|if let Some(file)=choice.get(){load.run(file)}>{icon("edit",15)}{move ||w.t("nav.codeEditor")}</button>
            </div>
          </aside>
        </Show>
    }
}
