use crate::{call, settings::Workspace};
use asm_core::api::{Scan, Status};
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

fn cancel(ticket: u32) {
    spawn_local(async move {
        let _ = call::<()>("api_cancel", json!({"ticket":ticket})).await;
    });
}

// One operation at a time per mounted monitor. The panel can disappear
// while the native ticket is still in transit.
async fn request<T: serde::de::DeserializeOwned>(
    active: RwSignal<Option<u32>>,
    command: &str,
    mut args: serde_json::Value,
) -> Result<T, String> {
    if active.is_disposed() {
        return Err("Request cancelled".into());
    }
    let ticket = call::<u32>("api_begin", json!({})).await?;
    if active.is_disposed() {
        cancel(ticket);
        return Err("Request cancelled".into());
    }
    active.set(Some(ticket));
    args["ticket"] = json!(ticket);
    let result = call(command, args).await;
    active.try_set(None);
    result
}

#[component]
pub fn Monitor(w: Workspace, reload: Callback<()>) -> impl IntoView {
    let active = RwSignal::new(None::<u32>);
    on_cleanup(move || {
        if let Some(ticket) = active.try_get_untracked().flatten() {
            cancel(ticket);
        }
    });
    let checking = RwSignal::new(false);
    let scanning = RwSignal::new(false);
    let status = RwSignal::new(Status::default());
    let warning = RwSignal::new(String::new());
    let report = RwSignal::new(None::<Scan>);
    let scan_error = RwSignal::new(String::new());
    let busy = move || checking.get() || scanning.get();
    let refresh = move |manual: bool| {
        if untrack(busy) {
            return;
        }
        checking.set(true);
        report.set(None);
        warning.set(String::new());
        scan_error.set(String::new());
        spawn_local(async move {
            let result = request::<(Status, Option<String>)>(active, "api_status", json!({})).await;
            if status.is_disposed() {
                return;
            }
            match result {
                Ok((current, error)) => {
                    let changed =
                        status.with_untracked(|old| old.current_version != current.current_version);
                    status.set(current);
                    warning.set(error.unwrap_or_default());
                    if manual && changed {
                        reload.run(())
                    }
                }
                Err(e) => warning.set(e),
            }
            checking.set(false);
        });
    };
    refresh(false);
    let scan = move |_| {
        if untrack(busy) {
            return;
        }
        let Some(version) = status.with_untracked(|s| s.current_version.clone()) else {
            return;
        };
        scanning.set(true);
        report.set(None);
        scan_error.set(String::new());
        spawn_local(async move {
            let result =
                request::<Scan>(active, "scan_compatibility", json!({"version":version})).await;
            if report.is_disposed() {
                return;
            }
            match result {
                Ok(answer) => report.set(Some(answer)),
                Err(msg) => scan_error.set(msg),
            }
            scanning.set(false);
        });
    };
    let summary = move || {
        if checking.get() {
            return w.t("docs.checkingSdk");
        }
        status.with(|s| match (&s.current_version, &s.previous_version) {
            (None, _) => w.t("docs.noSnapshot"),
            (Some(v), None) => w.t("docs.firstSnapshot").replace("{version}", v),
            (Some(v), Some(p)) => w
                .t("docs.changeCount")
                .replace("{previous}", p)
                .replace("{current}", v)
                .replace("{count}", &s.changes.len().to_string()),
        })
    };
    view! {
    <section class="api-monitor">
    <div class="api-monitor-head"><div><h2>{move||w.t("docs.apiChanges")}</h2><p id="api-monitor-status" class:loading-indicator=checking>{summary}" "{warning}</p></div>
    <button class="gh-btn compact" disabled=busy on:click=move|_|refresh(true)>{move||w.t("docs.checkNow")}</button></div>
    <Show when=move||!checking.get()&&status.with(|s|!s.changes.is_empty())>
    <div class="api-change-list">
    {move||status.get().changes.into_iter().map(|change|{
    let kind=match change.kind.as_str(){"added"=>"docs.added","removed"=>"docs.removed",_=>"docs.changed"};
    view!{<div class="api-change-row">
    <div class="api-change-label">{change.module}" · "{move||w.t(kind)}</div>
    <code>{change.before.unwrap_or_else(||"—".into())}</code><code>{change.after.unwrap_or_else(||"—".into())}</code>
    </div>}
    }).collect_view()}
    </div>
    <button class="gh-btn compact" disabled=busy on:click=scan>{move||w.t("docs.scanScripts")}</button>
    <div role="status" class="api-scan-result" class:loading-indicator=scanning>
    {move||scanning.get().then(||w.t("docs.scanningScripts"))}
    {scan_error}
    {move||report.get().map(|r|view!{
    <p>{if r.scripts.is_empty(){w.t("docs.noDirectCalls")}else{w.t("docs.possibleScripts").replace("{count}",&r.scripts.len().to_string())}}</p>
    {r.scripts.into_iter().map(|(title,calls)|view!{<p>{title}" · "{calls.join(", ")}</p>}).collect_view()}
    {(r.failed>0).then(||view!{<p>{w.t("docs.unreadableScripts").replace("{count}",&r.failed.to_string())}</p>})}
    })}
    </div>
    </Show></section>
    }
}
