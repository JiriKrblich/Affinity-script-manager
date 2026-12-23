use crate::{call, icons::icon, settings::Workspace};
use asm_core::import::{Fields, Item, Outcome, Report};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_namespace=["window","__TAURI__","event"])]
    async fn listen(name: &str, handler: &js_sys::Function) -> Result<JsValue, JsValue>;
}
#[derive(Clone, Copy, Default)]
pub struct Import {
    batch: RwSignal<Option<(u64, Vec<Item>)>>,
    selected: RwSignal<Vec<bool>>,
    fields: RwSignal<Option<Fields>>,
    result: RwSignal<Vec<Report>>,
    error: RwSignal<String>,
}
impl Import {
    pub fn active(self) -> bool {
        self.batch.with(Option::is_some)
            || !self.result.with(Vec::is_empty)
            || !self.error.with(String::is_empty)
    }
    pub fn setup(self, busy: RwSignal<bool>, confirm: Memo<bool>) -> Callback<Option<u32>> {
        let pending = RwSignal::new(None::<u32>);
        let pick = Callback::new(move |mut dropped: Option<u32>| {
            if pending.get_untracked().is_some() && dropped.is_some() {
                pending.set(dropped);
                return;
            }
            if busy.get_untracked() || confirm.get_untracked() || untrack(|| self.active()) {
                return;
            }
            busy.set(true);
            pending.set(dropped);
            spawn_local(async move {
                loop {
                    match call::<Option<(u64, Vec<Item>)>>(
                        "pick_scripts",
                        json!({"dropped":dropped}),
                    )
                    .await
                    {
                        Ok(Some((id, items))) => {
                            self.fields.set(match items.as_slice() {
                                [item] => Some(Fields {
                                    name: item.name.clone(),
                                    description: item.description.clone(),
                                }),
                                _ => None,
                            });
                            self.selected.set(vec![true; items.len()]);
                            self.batch.set(Some((id, items)));
                        }
                        Ok(None) if pending.get_untracked() != dropped => {
                            // A newer event arrived before Rust took the previous paths.
                            dropped = pending.get_untracked();
                            continue;
                        }
                        Ok(None) => (),
                        Err(e) => self.error.set(e),
                    }
                    break;
                }
                pending.set(None);
                busy.set(false);
            });
        });
        // The listener has the same lifetime as the root webview.
        spawn_local(async move {
            #[derive(serde::Deserialize)]
            struct DropEvent {
                payload: u32,
            }
            let handler = Closure::<dyn Fn(JsValue)>::new(move |event| {
                if let Ok(event) = serde_wasm_bindgen::from_value::<DropEvent>(event) {
                    pick.run(Some(event.payload));
                }
            });
            match listen("scripts-dropped", handler.as_ref().unchecked_ref()).await {
                Ok(_) => handler.forget(),
                Err(e) => self.error.set(format!("{e:?}")),
            }
        });
        pick
    }
}
#[component]
pub fn Dialog(
    w: Workspace,
    import: Import,
    busy: RwSignal<bool>,
    edit: Callback<(String, String)>,
    refresh: Callback<bool>,
    dirty: Memo<bool>,
) -> impl IntoView {
    let Import {
        batch,
        selected,
        fields,
        result,
        error,
    } = import;
    let progress = RwSignal::new(String::new());
    let installed = RwSignal::new(None::<usize>);
    let installation_errors = RwSignal::new(Vec::<String>::new());
    let count = Memo::new(move |_| selected.with(|v| v.iter().filter(|&&b| b).count()));
    let invalid = move || fields.with(|f| f.as_ref().is_some_and(|v| v.name.trim().is_empty()));
    let indices = move || {
        selected.with_untracked(|v| {
            v.iter()
                .enumerate()
                .filter_map(|(i, &b)| b.then_some(i))
                .collect::<Vec<_>>()
        })
    };
    let dialog = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let Some(node) = dialog.get() {
            let _ = node.focus();
        }
    });
    let done = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if let Some(node) = done.get() {
            let _ = node.focus();
        }
    });
    let focus_add = move || {
        request_animation_frame(move || {
            if !untrack(|| import.active())
                && let Some(add) = document().get_element_by_id("btn-open-upload")
                && let Ok(button) = wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(add)
            {
                let _ = button.focus();
            }
        });
    };
    let close = move |editor: Option<usize>| {
        if busy.get_untracked() {
            return;
        }
        installed.set(None);
        installation_errors.set(vec![]);
        result.set(vec![]);
        error.set(String::new());
        if let Some((id, _)) = batch.get_untracked() {
            busy.set(true);
            spawn_local(async move {
                if editor.is_some() && !crate::discard(w, dirty).await {
                    busy.set(false);
                    return;
                }
                let answer = call::<Option<(String, String)>>(
                    "close_import",
                    json!({"id":id,"editor":editor,"fields":fields.get_untracked()}),
                )
                .await;
                if answer.is_ok() || editor.is_none() {
                    batch.set(None);
                }
                busy.set(false);
                match answer {
                    Ok(Some(draft)) => edit.run(draft),
                    Err(e) => error.set(e),
                    Ok(None) => focus_add(),
                }
            });
        } else {
            focus_add();
        }
    };
    let save = move |push: bool| {
        let Some((id, _)) = batch.get_untracked() else {
            return;
        };
        let selection = indices();
        if busy.get_untracked() || selection.is_empty() {
            return;
        }
        error.set(String::new());
        busy.set(true);
        spawn_local(async move {
            if push
                && !crate::library::confirm_install(w, &untrack(|| w.t("drop.saveInstall"))).await
            {
                busy.set(false);
                return;
            }
            progress.set(untrack(|| w.t("action.saving")));
            let answer = call::<Vec<Report>>(
                "save_import",
                json!({"id":id,"selection":selection,"fields":fields.get_untracked()}),
            )
            .await;
            if fields.with_untracked(Option::is_some) {
                let retry = match &answer {
                    Err(e) => Some(e.clone()),
                    Ok(rows) => rows.first().and_then(|row| match &row.outcome {
                        Outcome::Exists => Some(untrack(|| w.t("upload.exists"))),
                        Outcome::Failed(e) => Some(e.clone()),
                        Outcome::Saved => None,
                    }),
                };
                if let Some(message) = retry {
                    error.set(message);
                    progress.set(String::new());
                    busy.set(false);
                    return;
                }
            }
            match answer {
                Ok(rows) => {
                    refresh.run(true);
                    if push {
                        let mut done = 0;
                        let mut issues = vec![];
                        let total = rows
                            .iter()
                            .filter(|r| matches!(r.outcome, Outcome::Saved))
                            .count();
                        let mut stopped = false;
                        let mut seen = std::collections::HashSet::new();
                        for row in &rows {
                            if !matches!(row.outcome, Outcome::Saved) {
                                continue;
                            }
                            let title = &row.name;
                            let label = untrack(|| w.t("action.installing"));
                            progress.set(format!("{label} {}/{total}", done + issues.len() + 1));
                            let msg = if stopped {
                                untrack(|| w.t("ui.notInstalled"))
                            } else if !seen.insert(title.to_lowercase()) {
                                untrack(|| w.t("upload.exists"))
                            } else {
                                match crate::library::install_file(
                                    &row.file,
                                    None,
                                    title,
                                    &row.revision,
                                )
                                .await
                                {
                                    Ok(true) => {
                                        done += 1;
                                        continue;
                                    }
                                    Ok(false) => untrack(|| w.t("ui.installed")),
                                    Err(e) => {
                                        stopped = true;
                                        e
                                    }
                                }
                            };
                            issues.push(format!("{} — {msg}", row.file));
                        }
                        installation_errors.set(issues);
                        installed.set(Some(done));
                        refresh.run(false);
                    }
                    result.set(rows);
                }
                Err(e) => error.set(e),
            }
            batch.set(None);
            progress.set(String::new());
            busy.set(false);
        });
    };
    view! {
        <Show when=move ||import.active()>
          <div class="modal-backdrop">
            <div class="modal import-dialog" node_ref=dialog tabindex="-1"
              on:keydown=move |ev| {
                if ev.key()=="Escape" && !crate::ime_key(&ev) {
                    ev.prevent_default();
                    ev.stop_propagation();
                    close(None);
                }
              }
              role="dialog" aria-modal="true" aria-busy=move ||busy.get().to_string() aria-labelledby="import-title">
              <div class="modal-head">
                <h3 id="import-title">{move ||w.t("app.addScript")}</h3>
                <button class="icon-btn" title=move ||w.t("action.cancel") disabled=move ||busy.get() on:click=move |_|close(None)>{icon("close",12)}</button>
              </div>
              <div class="modal-body">
                {move ||batch.get().map(|(_,items)|{
                    let n=items.len();
                    let first=items[0].name.clone();
                    let description=items[0].description.clone();
                    view!{
                        <p>{move ||if n==1{w.t("drop.readyOne").replace("{name}",&first)}else{w.t("drop.readyMany").replace("{count}",&n.to_string())}}</p>
                        <p>{move ||w.t("upload.convert")}</p>
                        {(n==1).then(||view!{
                            <label>{move ||w.t("upload.title")}
                              <input type="text" required disabled=move||busy.get() prop:value=items[0].name.clone()
                                on:input=move|ev|fields.update(|f|if let Some(v)=f{v.name=event_target_value(&ev)})/>
                            </label>
                            <label>{move ||w.t("upload.optionalDescription")}
                              <input type="text" disabled=move||busy.get() prop:value=description
                                on:input=move|ev|fields.update(|f|if let Some(v)=f{v.description=event_target_value(&ev)})/>
                            </label>
                        })}
                        <div class="import-items" hidden=n==1>
                           <label><input type="checkbox" disabled=move ||busy.get() prop:checked=move ||count.get()==n prop:indeterminate=move ||{count.get()>0&&count.get()<n}
                              on:change=move |ev|selected.set(vec![event_target_checked(&ev);n])/>{move ||w.t("upload.all")}</label>
                           {items.into_iter().enumerate().map(|(i,item)|{
                              let label=if item.category.is_empty(){item.name}else{format!("{} · {}",item.category,item.name)};
                              view!{<label title=item.description><input type="checkbox" disabled=move ||busy.get() prop:checked=move ||selected.with(|v|v.get(i).copied().unwrap_or(false))
                                on:change=move |ev|selected.update(|v|v[i]=event_target_checked(&ev))/>{label}</label>}
                           }).collect_view()}
                        </div>
                    }
                })}
                <Show when=move ||batch.with(Option::is_some)&&count.get()==1>
                  <button class="gh-btn compact" disabled=move ||busy.get()||invalid()||count.get()!=1 on:click=move |_|close(indices().first().copied())>{move ||w.t("nav.codeEditor")}</button>
                </Show>
                <p role="status">{progress}</p>
                <p class="settings-error" role="alert">{error}</p>
                {move ||installed.get().map(|n|view!{<p>{format!("Affinity · {n}")}</p>})}
                <div style="overflow:auto;max-height:22vh">{move ||installation_errors.get().into_iter().map(|e|view!{<p>{e}</p>}).collect_view()}</div>
                {move ||result.with(|rows|{
                    let saved=rows.iter().filter(|r|matches!(r.outcome,Outcome::Saved)).count();
                    (!rows.is_empty()).then(||view!{
                        <p role="status">{format!("{} · {saved}/{}",w.t("nav.myScripts"),rows.len())}</p>
                        <div class="import-items import-summary">{rows.iter().filter_map(|row|{
                            let msg=match &row.outcome{Outcome::Saved=>return None,Outcome::Exists=>w.t("upload.exists"),Outcome::Failed(e)=>e.clone()};
                            Some(view!{<p title=row.file.clone()>{format!("{} — {}",row.name,msg)}</p>})
                        }).collect_view()}</div>
                    })
                })}
              </div>
              <div class="modal-foot">
                <Show when=move ||batch.with(Option::is_some) fallback=move ||view!{<button node_ref=done class="accent-btn" on:click=move |_|close(None)>{move ||w.t("action.done")}</button>}>
                  <button class="gh-btn" disabled=move ||busy.get()||invalid()||count.get()==0 on:click=move |_|save(false)>{move ||format!("{} ({})",w.t("drop.saveOnly"),count.get())}</button>
                  <button class="accent-btn" disabled=move ||busy.get()||invalid()||count.get()==0 on:click=move |_|save(true)>{move ||w.t("drop.saveInstall")}</button>
                </Show>
              </div>
            </div>
          </div>
        </Show>
    }
}
