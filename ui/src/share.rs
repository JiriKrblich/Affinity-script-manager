use crate::{call, icon, settings::Workspace};
use asm_core::community::share::Source;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

pub type Share = RwSignal<Option<Source>>;
#[component]
pub fn Dialog(w: Workspace, source: Source, share: Share, busy: RwSignal<bool>) -> impl IntoView {
    let template = matches!(source, Source::Template);
    let steps = if template {
        [
            "share.genericStart",
            "share.signIn",
            "share.genericDetails",
            "share.genericSubmit",
            "share.genericFinish",
        ]
    } else {
        [
            "share.scriptStart",
            "share.signIn",
            "share.scriptPaste",
            "share.scriptPreview",
            "share.scriptFinish",
        ]
    };
    let label = match &source {
        Source::Template => String::new(),
        Source::Local(s) | Source::Affinity(s) => s.clone(),
    };
    let done = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let close = move || {
        if !busy.get_untracked() {
            share.set(None)
        }
    };
    let open = move |_| {
        if busy.get_untracked() {
            return;
        }
        let args = json!({"source":source});
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            let result = call::<()>("prepare_issue", args).await;
            busy.set(false);
            match result {
                Ok(()) if template => close(),
                Ok(()) => done.set(true),
                Err(e) => error.set(e),
            }
        });
    };
    view! {
    <div class="modal-backdrop" on:click=move|_|close() on:keydown=move|ev|if ev.key()=="Escape"&&!crate::ime_key(&ev){close()}>
    <div class="modal" node_ref=crate::dialog_focus(busy) tabindex="-1" role="dialog" aria-modal="true" aria-labelledby="share-title" on:click=move|ev|ev.stop_propagation()>
    <div class="modal-head"><h3 id="share-title">{move||w.t("share.heading")}</h3>
    <button class="icon-btn" disabled=busy title=move||w.t("action.cancel") on:click=move|_|close()>{icon("close",14)}</button></div>
    <div class="modal-body">
    <Show when=move||!done.get() fallback=move||view!{<div class="share-done" role="status"><span class="share-done-ico">{icon("check",16)}</span><p>{move||w.t("share.copied")}</p></div>}>
    <strong>{label.clone()}</strong>
    <p>{move||w.t("share.description")}</p>
    <ol class="share-steps">{steps.into_iter().map(|step|view!{<li>{move||w.t(step)}</li>}).collect_view()}</ol>
    <p role="alert">{error}</p></Show>
    </div>
    <div class="modal-foot">
    <button class="gh-btn" disabled=busy on:click=move|_|close()>{move||w.t(if done.get(){"action.done"}else{"action.cancel"})}</button>
    <button class="accent-btn" hidden=done disabled=busy on:click=open>{icon("github",13)}{move||w.t("share.openIssue")}</button>
    </div></div></div>
    }
}
