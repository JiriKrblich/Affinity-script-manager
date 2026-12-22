use crate::{call, icons::icon, settings::Workspace};
use asm_core::relocation::{Choice, Summary};
use leptos::{portal::Portal, prelude::*};
use serde_json::json;
use std::collections::BTreeMap;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn MainFolder(w: Workspace, dirty: RwSignal<bool>) -> impl IntoView {
    let current = RwSignal::new(None::<(String, bool)>);
    let plan = RwSignal::new(None::<(u64, Summary)>);
    let choices = RwSignal::new(BTreeMap::<String, Choice>::new());
    let moving = RwSignal::new(true);
    let pending = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    spawn_local(async move {
        match call("main_folder", json!({})).await {
            Ok(info) => current.set(Some(info)),
            Err(e) => error.set(e),
        }
    });
    let open = move |_| {
        spawn_local(async move {
            if let Err(e) = call::<()>("open_target", json!({"target":"folder"})).await {
                error.set(e);
            }
        })
    };
    let choose = move |use_default: bool| {
        pending.set(true);
        error.set(String::new());
        spawn_local(async move {
            match call::<Option<(u64, Summary)>>("plan_folder", json!({"useDefault":use_default}))
                .await
            {
                Ok(Some((id, item))) => {
                    moving.set(item.unavailable.is_none());
                    choices.set(
                        item.conflicts
                            .iter()
                            .map(|name| (name.clone(), Choice::Keep))
                            .collect(),
                    );
                    plan.set(Some((id, item)));
                }
                Ok(None) => (),
                Err(e) => error.set(e),
            }
            pending.set(false);
        });
    };
    let apply = move |_| {
        if pending.get_untracked() || dirty.get_untracked() {
            return;
        }
        let Some((id, _)) = plan.get_untracked() else {
            return;
        };
        pending.set(true);
        let args =
            json!({"id":id,"moving":moving.get_untracked(),"choices":choices.get_untracked()});
        spawn_local(async move {
            match call::<Vec<String>>("apply_folder", args).await {
                Ok(_) => {
                    let _ = window().location().reload();
                }
                Err(e) => {
                    error.set(e);
                    plan.set(None);
                    pending.set(false);
                }
            }
        });
    };
    let cancel = move |_| plan.set(None);
    view! {
        <h2>{move ||w.t("settings.mainFolder")}</h2>
        <p>{move ||w.t("settings.mainFolderDescription")}</p>
        <p class="settings-path">{move ||current.get().map(|(path,_)|path)}</p>
        <div class="settings-actions">
          <button class="gh-btn compact" on:click=open>{move ||w.t("settings.openFolder")}</button>
          <button class="gh-btn compact" disabled=move ||dirty.get()||pending.get() on:click=move |_|choose(false)>{move ||w.t("settings.changeFolder")}</button>
          <Show when=move ||current.with(|info|matches!(info,Some((_,false))))>
            <button class="gh-btn compact" disabled=move ||dirty.get()||pending.get() on:click=move |_|choose(true)>{move ||w.t("settings.useDefault")}</button>
          </Show>
        </div>
        <p class="settings-error" role="alert">{error}</p>
        <Portal>
        {move ||plan.get().map(|(_,summary)|{
            let available=summary.unavailable.is_none();
            let conflicts=!summary.conflicts.is_empty();
            view!{
              <div class="modal-backdrop">
                <div class="modal folder-change-modal" role="dialog" aria-modal="true" aria-labelledby="folder-heading">
                  <div class="modal-head"><h3 id="folder-heading">{move ||w.t("folder.changeHeading")}</h3>
                    <button class="icon-btn" disabled=move ||pending.get() on:click=cancel title=move ||w.t("action.cancel")>{icon("close",12)}</button>
                  </div>
                  <div class="modal-body">
                    <p class="settings-path">{summary.target}</p>
                    <p>{move ||w.t("folder.counts").replace("{source}",&summary.source_count.to_string()).replace("{target}",&summary.target_count.to_string())}</p>
                    {summary.unavailable.map(|msg|view!{<p class="settings-error">{move ||w.t("folder.sourceUnavailable").replace("{error}",&msg)}</p>})}
                    <label class="folder-choice"><input type="radio" name="folder-action" disabled=move ||!available||pending.get() prop:checked=move ||moving.get() on:change=move |_|moving.set(true)/>{move ||w.t("folder.move")}</label>
                    <label class="folder-choice"><input type="radio" name="folder-action" disabled=move ||pending.get() prop:checked=move ||!moving.get() on:change=move |_|moving.set(false)/>{move ||w.t("folder.keep")}</label>
                    <p>{move ||w.t("folder.keepNote")}</p>
                    <div id="folder-conflicts" hidden=move ||!moving.get()||!conflicts>
                      <h4>{move ||w.t("folder.conflicts")}</h4>
                      <p>{move ||w.t("folder.conflictHelp")}</p>
                      {summary.conflicts.into_iter().map(|name|{
                        let key=name.clone();
                        view!{<label class="folder-conflict-row"><span>{name}</span>
                          <select disabled=move ||pending.get() on:change=move |e|{
                            let choice=match event_target_value(&e).as_str(){"rename"=>Choice::Rename,"replace"=>Choice::Replace,_=>Choice::Keep};
                            choices.update(|map|{map.insert(key.clone(),choice);});
                          }>
                           <option value="keep">{move ||w.t("folder.keepExisting")}</option>
                           <option value="rename">{move ||w.t("folder.keepBoth")}</option>
                           <option value="replace">{move ||w.t("folder.replace")}</option>
                          </select></label>}
                      }).collect_view()}
                    </div>
                  </div>
                  <div class="modal-foot">
                    <button class="gh-btn" disabled=move ||pending.get() on:click=cancel>{move ||w.t("action.cancel")}</button>
                    <button class="accent-btn" disabled=move ||pending.get()||dirty.get() on:click=apply>{move ||w.t(if pending.get(){"folder.changing"}else{"settings.changeFolder"})}</button>
                  </div>
                </div>
              </div>
            }
        })}
        </Portal>
    }
}
