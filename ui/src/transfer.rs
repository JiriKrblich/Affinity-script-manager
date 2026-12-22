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
            let _ = window().alert_with_message(&e);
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
        <div class="modal-backdrop" on:keydown=move |ev|if ev.key()=="Escape"&&!busy.get_untracked(){close.run(())}>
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

#[component]
pub fn RemoteDetails(w: Workspace, title: String) -> impl IntoView {
    let data = RwSignal::new(None::<Result<Metadata, String>>);
    spawn_local(async move {
        let answer = call("remote_metadata", json!({"title":title})).await;
        data.try_set(Some(answer));
    });
    view! {
        {move ||match data.get(){
            Some(Ok(info))=>view!{<p>{info.description}</p><p>{info.author} " " {info.version}</p>}.into_any(),
            Some(Err(e))=>view!{<p class="settings-error">{e}</p>}.into_any(),
            None=>view!{<p>{w.t("common.loading")}</p>}.into_any(),
        }}
    }
}
