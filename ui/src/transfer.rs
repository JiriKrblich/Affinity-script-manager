use crate::{call, settings::Workspace};
use asm_core::metadata::{Metadata, stem};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

pub fn export(file: String, remote: bool, busy: RwSignal<bool>) {
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    spawn_local(async move {
        let result = call::<bool>("export_script", json!({"file":file,"remote":remote})).await;
        busy.set(false);
        if let Err(e) = result {
            crate::message(e, false).await;
        }
    });
}

#[component]
pub fn Download(
    w: Workspace,
    title: String,
    busy: RwSignal<bool>,
    close: Callback<()>,
    saved: Callback<String>,
) -> impl IntoView {
    let name = RwSignal::new(stem(&title));
    let error = RwSignal::new(String::new());
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let value = name.get_untracked();
        if busy.get_untracked() || stem(value.trim()).is_empty() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let args = json!({"name":value,"title":title});
        spawn_local(async move {
            let answer = call::<Option<String>>("download_script", args).await;
            busy.set(false);
            match answer {
                Ok(Some(file)) => saved.run(file),
                Ok(None) => error.set(untrack(|| w.t("upload.exists"))),
                Err(e) => error.set(e),
            }
        });
    };
    view! {
        <div class="modal-backdrop" on:keydown=move |ev|if ev.key()=="Escape"&&!crate::ime_key(&ev)&&!busy.get_untracked(){close.run(())}>
          <form class="modal" style="max-width:400px" role="dialog" aria-modal="true" aria-labelledby="download-title" on:submit=submit>
            <div class="modal-head"><h3 id="download-title">{move ||w.t("download.toLibrary")}</h3></div>
            <div class="modal-body">
              <div><label for="m-name">{move ||w.t("download.saveAs")}</label>
                <input type="text" id="m-name" autofocus autocomplete="off" disabled=move ||busy.get() prop:value=move ||name.get() on:input=move |ev|name.set(event_target_value(&ev))/>
                <small>{move ||format!("{}.js",stem(name.get().trim()))}</small>
              </div>
              <p role="alert" class="settings-error">{error}</p>
            </div>
            <div class="modal-foot">
              <button type="button" class="gh-btn" disabled=move ||busy.get() on:click=move |_|close.run(())>{move ||w.t("action.cancel")}</button>
              <button type="submit" class="accent-btn" disabled=move ||busy.get()||stem(name.get().trim()).is_empty()>{move ||w.t(if busy.get(){"action.downloading"}else{"action.download"})}</button>
            </div>
          </form>
        </div>
    }
}

type Answer = Result<Metadata, String>;
type Lookup = ArcRwSignal<Option<Answer>>;

/// Scope cached headers to one library refresh. A late reply only updates
/// the old lookup, never a new entry with the same title.
#[derive(Clone, Copy, Default)]
pub struct Headers {
    entries: StoredValue<std::collections::HashMap<String, Lookup>>,
    batch: RwSignal<Option<Result<u32, String>>>,
}

impl Headers {
    // All visible rows and the detail share a ticket. Leaving the remote
    // library drops both queued and active MCP reads for this batch.
    pub fn refresh(self, active: bool) {
        self.entries.update_value(|entries| entries.clear());
        self.batch.set(None);
        if active {
            let request = crate::panel::Request::new(crate::panel::Panel::Metadata);
            let alive = RwSignal::new(());
            spawn_local(async move {
                let ticket = request.begin().await;
                if !alive.is_disposed() {
                    self.batch.set(Some(ticket));
                }
            });
        }
    }

    fn read(self, title: &str) -> Option<Answer> {
        let ticket = match self.batch.get()? {
            Ok(ticket) => ticket,
            Err(error) => return Some(Err(error)),
        };
        let lookup = self.entries.try_update_value(|entries| {
            entries
                .entry(title.to_owned())
                .or_insert_with(|| {
                    let signal = Lookup::new(None);
                    let result = signal.clone();
                    let title = title.to_owned();
                    spawn_local(async move {
                        let answer =
                            call("remote_metadata", json!({"title":title,"ticket":ticket})).await;
                        result.set(Some(answer));
                    });
                    signal
                })
                .clone()
        })?;
        lookup.get()
    }
}

#[component]
pub fn RemoteDescription(headers: Headers, title: String) -> impl IntoView {
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{IntersectionObserver, IntersectionObserverEntry};

    let row = NodeRef::<leptos::html::Div>::new();
    let revealed = RwSignal::new(false);
    Effect::new(move |_| {
        let Some(node) = row.get() else { return };
        let callback = Closure::<dyn Fn(js_sys::Array, IntersectionObserver)>::new(
            move |entries: js_sys::Array, observer: IntersectionObserver| {
                if entries
                    .at(-1)
                    .dyn_ref::<IntersectionObserverEntry>()
                    .is_some_and(|entry| entry.is_intersecting())
                {
                    observer.disconnect();
                    revealed.try_set(true);
                }
            },
        );
        if let Ok(observer) = IntersectionObserver::new(callback.as_ref().unchecked_ref()) {
            observer.observe(&node);
            let handle = StoredValue::new_local((observer, callback));
            on_cleanup(move || handle.with_value(|(observer, _)| observer.disconnect()));
        } else {
            revealed.set(true);
        }
    });
    view! {
        <div node_ref=row class="row-desc">{move || {
            if !revealed.get() { return String::new(); }
            headers.read(&title).and_then(Result::ok).map(|meta|meta.description).unwrap_or_default()
        }}</div>
    }
}

#[component]
pub fn RemoteDetails(w: Workspace, title: String, headers: Headers) -> impl IntoView {
    view! {
        {move ||match headers.read(&title){
            Some(Ok(info))=>view!{<p>{info.description}</p><p>{info.author} " " {info.version}</p>}.into_any(),
            Some(Err(e))=>view!{<p class="settings-error">{e}</p>}.into_any(),
            None=>view!{<p>{w.t("common.loading")}</p>}.into_any(),
        }}
    }
}
