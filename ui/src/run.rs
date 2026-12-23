use crate::{call, icons::icon, settings::Workspace};
use asm_core::{
    metadata::Script,
    review::{Review, check},
};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone)]
pub enum Target {
    Disk(Script),
    Affinity(String),
    Editor(String, String),
    Community(String, String),
}
impl Target {
    async fn read(&self) -> Result<String, String> {
        match self {
            Self::Disk(item) => {
                call(
                    "library_source",
                    json!({"file":item.file,"folder":item.folder}),
                )
                .await
            }
            Self::Affinity(title) => call("read_script", json!({"title":title})).await,
            Self::Community(_, code) | Self::Editor(_, code) => Ok(code.clone()),
        }
    }
}

#[component]
pub fn Dialog(
    w: Workspace,
    target: Target,
    busy: RwSignal<bool>,
    close: Callback<()>,
    editor_output: RwSignal<crate::EditorOutput>,
    editor_preview: RwSignal<Option<String>>,
) -> impl IntoView {
    let title = match &target {
        Target::Disk(item) => item.file.clone(),
        Target::Community(title, _) | Target::Affinity(title) | Target::Editor(title, _) => {
            title.clone()
        }
    };
    let editor = matches!(target, Target::Editor(..));
    let target = StoredValue::new(target);
    let code = RwSignal::new(String::new());
    let output = RwSignal::new(String::new());
    let preview = RwSignal::new(None::<String>);
    let warning = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let ran = RwSignal::new(false);
    let rendering = RwSignal::new(false);
    busy.set(true);
    spawn_local(async move {
        match target.get_value().read().await {
            Ok(source) => code.set(source),
            Err(msg) => {
                failed.set(true);
                output.set(msg);
            }
        }
        busy.set(false);
    });
    let execute = move |_| {
        if busy.get_untracked() || code.with_untracked(|s| s.trim().is_empty()) {
            return;
        }
        busy.set(true);
        failed.set(false);
        warning.set(false);
        output.set(String::new());
        preview.set(None);
        spawn_local(async move {
            let current = target.get_value().read().await;
            let source = match code.with_untracked(|displayed| check(displayed, current)) {
                Review::Ready(source) => source,
                Review::Changed(changed) => {
                    code.set(changed);
                    warning.set(true);
                    ran.set(false);
                    busy.set(false);
                    return;
                }
                Review::ReadError(e) => {
                    failed.set(true);
                    output.set(e);
                    busy.set(false);
                    return;
                }
            };
            ran.set(true);
            if editor {
                editor_preview.set(None);
            }
            let result = call::<String>("run", json!({"code":source})).await;
            let message = match result {
                Ok(value) if value.trim().is_empty() => untrack(|| w.t("run.empty")),
                Ok(value) => value,
                Err(e) => {
                    failed.set(true);
                    e
                }
            };
            if editor {
                editor_output.set(crate::EditorOutput::Text(message.clone()));
            }
            output.set(message);
            if !failed.get_untracked() {
                rendering.set(true);
                if let Ok(Some(image)) = call::<Option<String>>("preview", json!({})).await {
                    if editor {
                        editor_preview.set(Some(image.clone()));
                    }
                    preview.set(Some(image));
                }
                rendering.set(false);
            }
            busy.set(false);
        });
    };
    view! {
        <div class="modal-backdrop" on:keydown=move |e|if e.key()=="Escape"&&!crate::ime_key(&e)&&!busy.get_untracked(){close.run(())}>
          <div class="modal run-modal" node_ref=crate::dialog_focus(busy) tabindex="-1" role="dialog" aria-modal="true" aria-labelledby="run-title">
            <div class="modal-head">
              <h3 id="run-title">{move ||w.t("community.runWithoutInstall")} " — " {title}</h3>
              <button class="icon-btn" title=move ||w.t("action.cancel") disabled=move ||busy.get() on:click=move |_|close.run(())>{icon("close",12)}</button>
            </div>
            <div class="modal-body">
              <p class="run-note">{move ||w.t("run.trust")}</p>
              <p class="settings-error" role="alert" hidden=move ||!warning.get()>{move ||w.t("run.changed")}</p>
              <details prop:open=move ||!ran.get()>
                <summary>{move ||w.t("community.source")}</summary>
                <pre class="run-console">{code}</pre>
              </details>
              {move ||preview.get().map(|src|view!{<div class="run-preview"><img src=src alt=move ||w.t("ui.preview")/></div>})}
              <div class="run-console-label">{move ||w.t("run.consoleOutput")}</div>
              <pre class="run-console" class:run-error=move ||failed.get() role="status">{move ||if busy.get()&&!rendering.get(){w.t("common.loading")}else{output.get()}}</pre>
            </div>
            <div class="modal-foot">
              <button class="gh-btn" disabled=move ||busy.get() on:click=move |_|close.run(())>{move ||w.t(if ran.get(){"action.done"}else{"action.cancel"})}</button>
              <button class="accent-btn" disabled=move ||busy.get()||code.with(|s|s.trim().is_empty()) on:click=execute>{icon("play",14)}{move ||w.t(if ran.get(){"run.again"}else{"action.run"})}</button>
            </div>
          </div>
        </div>
    }
}
