use crate::{
    panel::{Panel, Request},
    settings::Workspace,
};
use asm_core::health::Health;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, PartialEq)]
pub struct Entry {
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
    health_result: Callback<Result<(), String>>,
    entries: RwSignal<Vec<Entry>>,
) -> impl IntoView {
    let result = RwSignal::new(None::<Result<Health, String>>);
    let pending = RwSignal::new(false);
    let matches = move |values: Vec<String>| {
        let q = query.get().trim().to_lowercase();
        q.is_empty() || values.iter().any(|s| s.to_lowercase().contains(&q))
    };
    let filtered = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        let all = q.is_empty()
            || w.t("affinityStatus.eventStream")
                .to_lowercase()
                .contains(&q);
        entries.with(|items| {
            items
                .iter()
                .filter(|e| {
                    all || e.time.contains(&q)
                        || e.tag.contains(&q)
                        || e.message.to_lowercase().contains(&q)
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let request = Request::new(Panel::Health);
    let check = move || {
        if pending.get_untracked() {
            return;
        }
        pending.set(true);
        result.set(None);
        log(entries, "info", w.t("affinityStatus.checking"));
        spawn_local(async move {
            let reply = request.run::<Health>("affinity_health", json!({})).await;
            // Navigation is not a connection failure in the window's log.
            if result.is_disposed() {
                return;
            }
            match &reply {
                Ok(health) => {
                    log(
                        entries,
                        "ok",
                        w.t("affinityStatus.connectedIn")
                            .replace("{ms}", &health.latency_ms.to_string()),
                    );
                    if let Err(e) = &health.access {
                        log(entries, "warn", e.clone());
                    }
                }
                Err(e) => log(entries, "warn", e.clone()),
            }
            health_result.run(reply.as_ref().map(|_| ()).map_err(Clone::clone));
            result.set(Some(reply));
            pending.set(false);
        });
    };
    check();
    let render = move || {
        let Some(reply) = result.get() else {
            return view!{
                <div class="affinity-status-loading loading-indicator">{w.t("affinityStatus.checking")}</div>
                <div class="ghost-list" role="status">{(0..3).map(|_|view!{
                    <div class="ghost-row"><i class="sk"></i><div><i class="sk"></i><i class="sk"></i></div><i class="sk"></i></div>
                }).collect_view()}</div>
            }.into_any();
        };
        let online = reply.is_ok();
        let state = w.t(if online {
            "affinityStatus.connected"
        } else {
            "affinityStatus.disconnected"
        });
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
            w.t("affinityStatus.connection"),
            w.t("affinityStatus.address"),
            "localhost:6767".into(),
            w.t("affinityStatus.serverVersion"),
            version.clone(),
            w.t("affinityStatus.latency"),
            latency.clone(),
            state.clone(),
            w.t("affinityStatus.status"),
            reply.as_ref().err().cloned().unwrap_or_default(),
        ]);
        let connection = view! {
            <div class="affinity-status-card" hidden=!show_connection>
             <h2>{w.t("affinityStatus.connection")}</h2>
             {row(w.t("affinityStatus.address"),"localhost:6767".into(),None)}
             {online.then(||row(w.t("affinityStatus.serverVersion"),version,None))}
             {online.then(||row(w.t("affinityStatus.latency"),latency,None))}
             {row(w.t("affinityStatus.status"),state,Some(online))}
             {reply.as_ref().err().map(|e|view!{<p>{w.t("affinityStatus.offlineHelp")}</p><p class="affinity-status-error">{e.clone()}</p>})}
            </div>
        };
        let Ok(health) = reply else {
            return connection.into_any();
        };
        let access = match health.access {
            Ok(data) => data,
            Err(e) => {
                let show = matches(vec![w.t("affinityStatus.permissions"), e.clone()]);
                return view! {
                    {connection}
                    <section class="affinity-status-card" hidden=!show>
                        <h2>{w.t("affinityStatus.permissions")}</h2>
                        <p class="affinity-status-error">{e}</p>
                    </section>
                    <p class="affinity-status-note">{w.t("affinityStatus.scopeNote")}</p>
                }
                .into_any();
            }
        };
        let permissions = [
            (
                "affinityStatus.fileSystem",
                Some(access.permissions.file_system),
            ),
            ("affinityStatus.desktop", Some(access.desktop_allowed)),
            ("affinityStatus.network", access.permissions.network),
            ("affinityStatus.ai", access.permissions.ai),
        ];
        let mut keys = vec![
            w.t("affinityStatus.permissions"),
            w.t("affinityStatus.allowed"),
            w.t("affinityStatus.denied"),
        ];
        keys.extend(permissions.iter().map(|(key, _)| w.t(key)));
        let mut folders = access.roots.clone();
        folders.extend([
            w.t("affinityStatus.folders"),
            access.desktop_path.clone(),
            w.t("affinityStatus.desktop"),
        ]);
        view!{
            {connection}
            <section class="affinity-status-card" hidden=!matches(keys)>
              <h2>{w.t("affinityStatus.permissions")}</h2>
              {permissions.into_iter().map(|(key,allowed)|row(w.t(key),match allowed{Some(true)=>w.t("affinityStatus.allowed"),Some(false)=>w.t("affinityStatus.denied"),None=>"—".into()},allowed)).collect_view()}
              {(!access.desktop_allowed).then(||view!{<p class="affinity-status-help">{w.t("affinityStatus.desktopHelp")}</p>})}
            </section>
            <section class="affinity-status-card" hidden=!matches(folders)>
              <h2>{w.t("affinityStatus.folders")}</h2>
              <p>{w.t("affinityStatus.desktopPath").replace("{path}",&access.desktop_path)}</p>
              {access.roots.is_empty().then(||view!{<p>{w.t("affinityStatus.noFolders")}</p>})}
              <ul class="affinity-status-roots">{access.roots.into_iter().map(|path|view!{<li>{path}</li>}).collect_view()}</ul>
            </section>
            <p class="affinity-status-note">{w.t("affinityStatus.scopeNote")}</p>
        }.into_any()
    };
    view! {
        <main class="main" id="main">
         <div class="screen affinity-status-screen">
          <div class="affinity-status-header">
            <div><p class="subhead">{move ||w.t("affinityStatus.subtitle")}</p></div>
            <button class="gh-btn" id="affinity-status-refresh" disabled=move ||pending.get() on:click=move |_|check()>{move ||w.t("affinityStatus.refresh")}</button>
          </div>
          <div id="affinity-status-content" aria-live="polite">{render}</div>
          <details class="event-stream affinity-status-events" hidden=move ||filtered.with(Vec::is_empty)
            open=move ||query.with(|q|!q.trim().is_empty())>
            <summary>{move ||w.t("affinityStatus.eventStream")}</summary>
            <div class="event-log" id="affinity-status-log">
             {move ||filtered.get().into_iter().map(|e|view!{<div class="event-line"><span class="t">{e.time}</span><span class=format!("tag-{}",e.tag)>{e.tag.to_uppercase()}</span><span class="msg">{e.message}</span></div>}).collect_view()}
            </div>
          </details>
         </div>
        </main>
    }
}
