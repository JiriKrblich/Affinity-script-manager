mod editor;
mod settings;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window","__TAURI__","core"])]
    async fn invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

async fn call<T: serde::de::DeserializeOwned>(
    name: &str,
    args: serde_json::Value,
) -> Result<T, String> {
    let value = args
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    let answer = invoke(name, value)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(answer).map_err(|e| e.to_string())
}

use serde::Serialize;

#[component]
fn App() -> impl IntoView {
    let w = settings::Workspace::init();
    let scripts = RwSignal::new(Vec::<String>::new());
    let query = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let selected = RwSignal::new(String::new());
    let dirty = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let confirm = RwSignal::new(false);
    let output = RwSignal::new(String::new());
    let preview = RwSignal::new(None::<String>);
    let render = move |_| {
        busy.set(true);
        spawn_local(async move {
            preview.set(None);
            match call::<Option<String>>("preview", json!({})).await {
                Ok(Some(image)) => preview.set(Some(image)),
                Ok(None) => output.set("No active document".into()),
                Err(e) => output.set(e),
            }
            busy.set(false);
        });
    };
    let local = RwSignal::new(false);
    let local_files = RwSignal::new(Vec::<String>::new());
    let original = RwSignal::new(None::<String>);
    let filename = RwSignal::new(String::new());
    let refresh_local = move || {
        spawn_local(async move {
            match call("local_files", json!({})).await {
                Ok(files) => local_files.set(files),
                Err(e) => output.set(e),
            }
        })
    };
    refresh_local();
    let refresh = move || {
        status.set("Connecting…".into());
        spawn_local(async move {
            match call::<Vec<String>>("library", json!({})).await {
                Ok(list) => {
                    status.set(format!("Affinity · {} scripts", list.len()));
                    scripts.set(list);
                }
                Err(e) => status.set(e),
            }
        });
    };
    refresh();
    let may_replace = move || {
        !busy.get_untracked()
            && (!dirty.get_untracked()
                || window()
                    .confirm_with_message("Discard unsaved changes?")
                    .unwrap_or(false))
    };
    let new_file = move |_| {
        if !may_replace() {
            return;
        }
        code.set("/**\n * name: New Script\n * description: \n */\n\n".into());
        filename.set(String::new());
        selected.set("New Script".into());
        original.set(None);
        dirty.set(true);
        output.set(String::new());
        preview.set(None);
    };
    let load = move |title: String| {
        if !may_replace() {
            return;
        }
        busy.set(true);
        let from_disk = local.get_untracked();
        spawn_local(async move {
            let result = if from_disk {
                call::<String>("local_read", json!({"file":title})).await
            } else {
                call::<String>("read_script", json!({"title":title})).await
            };
            match result {
                Ok(source) => {
                    original.set(from_disk.then(|| source.clone()));
                    filename.set(if from_disk {
                        title.clone()
                    } else {
                        format!("{title}.js")
                    });
                    code.set(source);
                    selected.set(title);
                    preview.set(None);
                    dirty.set(false);
                    output.set(String::new());
                }
                Err(e) => output.set(e),
            }
            busy.set(false);
        });
    };
    let save = move || {
        if busy.get_untracked() {
            return;
        }
        let mut file = filename.get_untracked().trim().to_owned();
        if file.is_empty() {
            output.set("Enter a filename first.".into());
            return;
        }
        if !file.ends_with(".js") {
            file.push_str(".js");
        }
        let source = code.get_untracked();
        let base = if file == selected.get_untracked() {
            original.get_untracked()
        } else {
            None
        };
        busy.set(true);
        spawn_local(async move {
            match call::<()>(
                "local_save",
                json!({"file":file,"code":source,"original":base}),
            )
            .await
            {
                Ok(()) => {
                    original.set(Some(source));
                    filename.set(file.clone());
                    selected.set(file);
                    dirty.set(false);
                    output.set("Saved to My Scripts".into());
                    local.set(true);
                    query.set(String::new());
                    refresh_local();
                }
                Err(e) => output.set(e),
            }
            busy.set(false);
        });
    };
    let keys = move |ev: leptos::ev::KeyboardEvent| {
        if (ev.meta_key() || ev.ctrl_key())
            && ev.key().eq_ignore_ascii_case("s")
            && !confirm.get_untracked()
            && !w.open.get_untracked()
        {
            ev.prevent_default();
            save();
        }
    };
    let run = move |_| {
        confirm.set(false);
        preview.set(None);
        busy.set(true);
        let source = code.get_untracked();
        spawn_local(async move {
            output.set(match call::<String>("run", json!({"code":source})).await {
                Ok(s) if s.is_empty() => "Done".into(),
                Ok(s) => s,
                Err(e) => e,
            });
            busy.set(false);
        });
    };
    let filtered = move || {
        let q = query.get().to_lowercase();
        (if local.get() {
            local_files.get()
        } else {
            scripts.get()
        })
        .into_iter()
        .filter(|s| s.to_lowercase().contains(&q))
        .collect::<Vec<_>>()
    };
    view! {
        <div class="app-frame" on:keydown=keys>
          <div class="app-body">
            <aside class="sidebar">
              <div class="brand-lockup" data-tauri-drag-region=""></div>
              <nav class="nav">
                <button class="nav-item" class:active=move ||local.get() on:click=move |_|{local.set(true);refresh_local();}>{move ||w.t("nav.myScripts")}</button>
                <button class="nav-item" class:active=move ||!local.get() on:click=move |_|{local.set(false);refresh();}>"Affinity"</button>
                <button class="nav-item" disabled=move ||busy.get() on:click=move |_|w.open.set(true)>{move ||w.t("nav.appSettings")}</button>
              </nav>
            </aside>
            <div class="workspace">
              <header class="topbar" data-tauri-drag-region="">
                <h1 id="page-title">{move ||w.t("nav.myScripts")}</h1>
                <div id="page-search"><input type="search" placeholder=move ||w.t("local.searchPlaceholder") prop:value=move ||query.get() on:input=move |ev|query.set(event_target_value(&ev))/></div>
                <div class="top-actions">
                  <button class="gh-btn compact" on:click=new_file>{move ||w.t("editor.newScript")}</button>
                  <button class="gh-btn compact" disabled=move ||busy.get() on:click=render>{move ||w.t("ui.preview")}</button>
                  <button class="accent-btn compact" disabled=move ||busy.get()||code.get().is_empty() on:click=move |_|confirm.set(true)>{move ||w.t("action.run")}</button></div>
              </header>
              <div class="work-area">
                <main class="main">
                 <div class="screen">
                   <For each=filtered
                    key=|s|s.clone() children=move |title| {
                        let label=title.clone();
                        view!{<button class="file-choice" on:click=move |_|load(title.clone())>{label}</button>}
                    }/>
                 </div>
                </main>
                <aside id="inspector" style="width:60%;display:flex;flex-direction:column;gap:12px">
                 <h2>{move ||selected.get()} {move ||if dirty.get(){" •"}else{""}}</h2>
                 <div class="save-bar">
                   <input type="text" placeholder="Filename.js" aria-label="Local filename" prop:value=move ||filename.get()
                     disabled=move ||busy.get() on:input=move |ev|filename.set(event_target_value(&ev))/>
                   <button class="accent-btn compact" disabled=move ||busy.get()||filename.get().trim().is_empty() on:click=move |_|save()>
                      {move ||if original.with(|v|v.is_some()) && filename.get()==selected.get(){w.t("action.save")}else{w.t("community.saveCopy")}}
                   </button>
                 </div>
                 <editor::Editor code dirty busy prefs=w.prefs/>
                 {move ||preview.get().map(|src|view!{<img src=src alt="Active spread" style="object-fit:contain;max-height:30%;max-width:100%"/>})}
                 <pre style="white-space:pre-wrap;overflow:auto;max-height:160px">{move ||output.get()}</pre>
                </aside>
              </div>
              <footer class="statusbar">{move ||status.get()}</footer>
            </div>
          </div>
          <Show when=move ||w.open.get()><settings::Panel workspace=w dirty/></Show>
          <Show when=move ||confirm.get()>
            <div class="modal-backdrop"><div class="modal" role="dialog">
              <h2>"Run the current code in Affinity?"</h2>
              <p>"Only run code you trust. It can change your open document."</p>
              <div class="modal-actions"><button class="gh-btn" on:click=move |_|confirm.set(false)>{move ||w.t("action.cancel")}</button>
              <button class="accent-btn" on:click=run>{move ||w.t("action.run")}</button></div>
            </div></div>
          </Show>
        </div>
    }
}

fn main() {
    leptos::mount::mount_to_body(App);
}
