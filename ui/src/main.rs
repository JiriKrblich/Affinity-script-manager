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
    let load = move |title: String| {
        if busy.get_untracked()
            || (dirty.get_untracked()
                && !window()
                    .confirm_with_message("Discard unsaved changes?")
                    .unwrap_or(false))
        {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            match call::<String>("read_script", json!({"title":title})).await {
                Ok(source) => {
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
        scripts
            .get()
            .into_iter()
            .filter(|s| s.to_lowercase().contains(&q))
            .collect::<Vec<_>>()
    };
    view! {
        <div class="app-frame">
          <div class="app-body">
            <aside class="sidebar">
              <div class="brand-lockup" data-tauri-drag-region=""></div>
              <nav class="nav"><button class="nav-item active" on:click=move |_|refresh()>"Affinity"</button></nav>
            </aside>
            <div class="workspace">
              <header class="topbar" data-tauri-drag-region="">
                <h1 id="page-title">"My Scripts"</h1>
                <div id="page-search"><input type="search" placeholder="Search scripts" on:input=move |ev|query.set(event_target_value(&ev))/></div>
                <div class="top-actions">
                  <button class="gh-btn compact" disabled=move ||busy.get() on:click=render>"Preview"</button>
                  <button class="accent-btn compact" disabled=move ||busy.get()||code.get().is_empty() on:click=move |_|confirm.set(true)>"Run in Affinity"</button></div>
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
                 <textarea aria-label="JavaScript" spellcheck="false" disabled=move ||busy.get()
                    style="flex:1;width:100%;font:13px/1.6 monospace;background:var(--bg-app);color:var(--text);padding:16px;resize:none"
                    prop:value=move ||code.get() on:input=move |ev|{code.set(event_target_value(&ev));dirty.set(true);}></textarea>
                 {move ||preview.get().map(|src|view!{<img src=src alt="Active spread" style="object-fit:contain;max-height:30%;max-width:100%"/>})}
                 <pre style="white-space:pre-wrap;overflow:auto;max-height:160px">{move ||output.get()}</pre>
                </aside>
              </div>
              <footer class="statusbar">{move ||status.get()}</footer>
            </div>
          </div>
          <Show when=move ||confirm.get()>
            <div class="modal-backdrop"><div class="modal" role="dialog">
              <h2>"Run the current code in Affinity?"</h2>
              <p>"Only run code you trust. It can change your open document."</p>
              <div class="modal-actions"><button class="gh-btn" on:click=move |_|confirm.set(false)>"Cancel"</button>
              <button class="accent-btn" on:click=run>"Run"</button></div>
            </div></div>
          </Show>
        </div>
    }
}

fn main() {
    leptos::mount::mount_to_body(App);
}
