use crate::{call, icons::icon, settings::Workspace};
use asm_core::metadata::{Script, renamed_file};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn Dialog(
    w: Workspace,
    item: Script,
    remove: bool,
    busy: RwSignal<bool>,
    close: Callback<()>,
    changed: Callback<(String, Option<String>)>,
) -> impl IntoView {
    let old = item.file.clone();
    let name = RwSignal::new(old.strip_suffix(".js").unwrap_or(&old).to_owned());
    let next = Memo::new(move |_| name.with(|s| renamed_file(s)));
    let error = RwSignal::new(String::new());
    let target = StoredValue::new(item);
    let invalid = move || {
        !remove
            && next.with(|n| {
                n.as_ref()
                    .is_none_or(|file| target.with_value(|s| file == &s.file))
            })
    };
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if invalid() || busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let item = target.get_value();
        let value = name.get_untracked();
        spawn_local(async move {
            let result = if remove {
                call::<()>("trash_local", json!({"item":item}))
                    .await
                    .map(|_| None)
            } else {
                call::<String>("rename_local", json!({"item":item,"name":value}))
                    .await
                    .map(Some)
            };
            busy.set(false);
            match result {
                Ok(new) => changed.run((item.file, new)),
                Err(msg) => {
                    error.try_set(msg);
                }
            }
        });
    };
    view! {
        <div class="modal-backdrop" on:keydown=move |ev|if ev.key()=="Escape"&&!crate::ime_key(&ev)&&!busy.get_untracked(){close.run(())}>
          <form class="modal" role="dialog" aria-modal="true" aria-labelledby="mutation-title" style="max-width:400px" on:submit=submit>
            <div class="modal-head">
              <h3 id="mutation-title">{move ||w.t(if remove{"local.trash"}else{"rename.heading"})}</h3>
              <button type="button" class="icon-btn" title=move ||w.t("action.cancel") disabled=move ||busy.get() on:click=move |_|close.run(())>{icon("close",12)}</button>
            </div>
            <div class="modal-body">
              <p hidden=!remove>{move ||w.t("local.trashConfirm").replace("{name}",&old)}</p>
              <div hidden=remove>
                <label for="m-name">{move ||w.t("rename.fileName")}</label>
                <input id="m-name" type="text" autofocus=!remove spellcheck="false" autocomplete="off" disabled=move ||busy.get() prop:value=move ||name.get() on:input=move |e|name.set(event_target_value(&e))/>
                <p>{move ||next.get().map_or_else(||w.t("rename.invalid"),|s|w.t("rename.preview").replace("{name}",&s))}</p>
              </div>
              <p class="settings-error" role="alert">{error}</p>
            </div>
            <div class="modal-foot">
              <button type="button" class="gh-btn" autofocus=remove disabled=move ||busy.get() on:click=move |_|close.run(())>{move ||w.t("action.cancel")}</button>
              <button type="submit" class=if remove{"gh-btn danger"}else{"accent-btn"} disabled=move ||busy.get()||invalid()>{move ||w.t(if remove{"local.trash"}else if busy.get(){"action.renaming"}else{"action.rename"})}</button>
            </div>
          </form>
        </div>
    }
}
