use crate::{call, settings::Workspace};
use asm_core::health::Health;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone)]
struct Entry {
    time: String,
    tag: &'static str,
    message: String,
}

fn log(entries: RwSignal<Vec<Entry>>, tag: &'static str, message: String) {
    let now = js_sys::Date::new_0();
    let time = format!(
        "{:02}:{:02}:{:02}",
        now.get_hours(),
        now.get_minutes(),
        now.get_seconds()
    );
    entries.update(|items| {
        items.insert(0, Entry { time, tag, message });
        items.truncate(20);
    });
}

fn row(label: String, value: String, badge: Option<bool>) -> impl IntoView {
    let class = match badge {
        Some(true) => "affinity-status-badge good",
        Some(false) => "affinity-status-badge bad",
        None => "",
    };
    view! {<div class="affinity-status-row"><span>{label}</span><span class=class>{value}</span></div>}
}

#[component]
pub fn Status(
    w: Workspace,
    query: RwSignal<String>,
    connected: RwSignal<bool>,
    status: RwSignal<String>,
) -> impl IntoView {
    let result = RwSignal::new(None::<Result<Health, String>>);
    let entries = RwSignal::new(Vec::<Entry>::new());
    let pending = RwSignal::new(false);
    let t = move |key: &str| w.t(&format!("affinityStatus.{key}"));
    let matches = move |values: Vec<String>| {
        let q = query.get().trim().to_lowercase();
        q.is_empty() || values.iter().any(|s| s.to_lowercase().contains(&q))
    };
    let check = move || {
        if pending.get_untracked() {
            return;
        }
        pending.set(true);
        result.set(None);
        log(entries, "info", t("checking"));
        spawn_local(async move {
            let reply = call::<Health>("affinity_health", json!({})).await;
            if result.is_disposed() {
                return;
            }
            connected.set(reply.is_ok());
            status.set(format!(
                "Affinity · {}",
                t(if reply.is_ok() {
                    "connected"
                } else {
                    "disconnected"
                })
            ));
            match &reply {
                Ok(health) => {
                    log(
                        entries,
                        "ok",
                        t("connectedIn").replace("{ms}", &health.latency_ms.to_string()),
                    );
                    if let Err(e) = &health.access {
                        log(entries, "warn", e.clone());
                    }
                }
                Err(e) => log(entries, "warn", e.clone()),
            }
            result.set(Some(reply));
            pending.set(false);
        });
    };
    check();
    let render = move || {
        let Some(reply) = result.get() else {
            return view!{
                <div class="affinity-status-loading loading-indicator">{t("checking")}</div>
                <div class="ghost-list" role="status">{(0..3).map(|_|view!{
                    <div class="ghost-row"><i class="sk"></i><div><i class="sk"></i><i class="sk"></i></div><i class="sk"></i></div>
                }).collect_view()}</div>
            }.into_any();
        };
        let online = reply.is_ok();
        let state = t(if online { "connected" } else { "disconnected" });
        let version = reply
            .as_ref()
            .ok()
            .and_then(|h| h.version.clone())
            .unwrap_or("—".into());
        let latency = reply
            .as_ref()
            .map(|h| format!("{} ms", h.latency_ms))
            .unwrap_or_default();
        let show_connection = matches(vec![
            t("connection"),
            t("address"),
            "localhost:6767".into(),
            t("serverVersion"),
            version.clone(),
            t("latency"),
            latency.clone(),
            state.clone(),
            t("status"),
            reply.as_ref().err().cloned().unwrap_or_default(),
        ]);
        let connection = view! {
            <div class="affinity-status-card" hidden=!show_connection>
             <h2>{t("connection")}</h2>
             {row(t("address"),"localhost:6767".into(),None)}
             {online.then(||row(t("serverVersion"),version,None))}
             {online.then(||row(t("latency"),latency,None))}
             {row(t("status"),state,Some(online))}
             {reply.as_ref().err().map(|e|view!{<p>{t("offlineHelp")}</p><p class="affinity-status-error">{e.clone()}</p>})}
            </div>
        };
        let Ok(health) = reply else {
            return connection.into_any();
        };
        let access=match health.access{
            Ok(data)=>data,
            Err(e)=>return view!{ {connection}<section class="affinity-status-card"><h2>{t("permissions")}</h2><p class="affinity-status-error">{e}</p></section> }.into_any()
        };
        let permissions = [
            ("fileSystem", Some(access.permissions.file_system)),
            ("desktop", Some(access.desktop_allowed)),
            ("network", access.permissions.network),
            ("ai", access.permissions.ai),
        ];
        let mut keys = vec![t("permissions"), t("allowed"), t("denied")];
        keys.extend(permissions.iter().map(|(key, _)| t(key)));
        let mut folders = access.roots.clone();
        folders.extend([t("folders"), access.desktop_path.clone(), t("desktop")]);
        view!{
            {connection}
            <section class="affinity-status-card" hidden=!matches(keys)>
              <h2>{t("permissions")}</h2>
              {permissions.into_iter().map(|(key,allowed)|row(t(key),match allowed{Some(true)=>t("allowed"),Some(false)=>t("denied"),None=>"—".into()},allowed)).collect_view()}
              {(!access.desktop_allowed).then(||view!{<p class="affinity-status-help">{t("desktopHelp")}</p>})}
            </section>
            <section class="affinity-status-card" hidden=!matches(folders)>
              <h2>{t("folders")}</h2>
              <p>{t("desktopPath").replace("{path}",&access.desktop_path)}</p>
              {access.roots.is_empty().then(||view!{<p>{t("noFolders")}</p>})}
              <ul class="affinity-status-roots">{access.roots.into_iter().map(|path|view!{<li>{path}</li>}).collect_view()}</ul>
            </section>
            <p class="affinity-status-note">{t("scopeNote")}</p>
        }.into_any()
    };
    view! {
        <main class="main" id="main">
         <div class="screen affinity-status-screen">
          <div class="affinity-status-header">
            <div><p class="subhead">{move ||t("subtitle")}</p></div>
            <button class="gh-btn" id="affinity-status-refresh" disabled=move ||pending.get() on:click=move |_|check()>{move ||t("refresh")}</button>
          </div>
          <div id="affinity-status-content" aria-live="polite">{render}</div>
          <details class="event-stream affinity-status-events" hidden=move ||!matches(vec![t("eventStream")])>
            <summary>{move ||t("eventStream")}</summary>
            <div class="event-log" id="affinity-status-log">
             {move ||entries.get().into_iter().map(|e|view!{<div class="event-line"><span class="t">{e.time}</span><span class=format!("tag-{}",e.tag)>{e.tag.to_uppercase()}</span><span class="msg">{e.message}</span></div>}).collect_view()}
            </div>
          </details>
         </div>
        </main>
    }
}
