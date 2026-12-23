use super::*;
use asm_core::community::history::{Revision, RevisionAction, Saved};

fn key(e: &Entry) -> serde_json::Value {
    json!({"source":e.source,"id":e.id,"version":e.version})
}

#[component]
pub fn Detail(
    w: Workspace,
    b: Browser,
    actions: Actions,
    entry: Entry,
    starred: Memo<HashSet<String>>,
    toggle: Callback<Option<String>>,
) -> impl IntoView {
    let item = StoredValue::new(entry.clone());
    let history = RwSignal::new(false);
    let dialog = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        // Both navigation buttons disappear when switching history views.
        history.track();
        if let Some(node) = dialog.get() {
            let _ = node.focus();
        }
    });
    let failure = RwSignal::new(String::new());
    let failed_image = RwSignal::new(false);
    let name = stem(&entry.name);
    let target = name.clone();
    let favorite = Memo::new(move |_| starred.with(|s| s.contains(&name)));
    let close = move || {
        if !actions.busy.get_untracked() {
            b.detail.set(None)
        }
    };
    let show_image = entry
        .image
        .starts_with("https://raw.githubusercontent.com/");
    let disabled = entry.problem.is_some();
    let blocked = move || disabled || actions.busy.get();
    let state = actions.availability(item);
    let start = move |action| {
        let e = item.get_value();
        close();
        actions.start(w, b, &e, action);
    };
    let link = move |email: bool| {
        let args = json!({"email":email,"key":item.with_value(key)});
        spawn_local(async move {
            if let Err(err) = call::<()>("author_link", args).await {
                failure.try_set(err);
            }
        });
    };
    view! {
    <div class="modal-backdrop" on:click=move|_|close() on:keydown=move|ev|if ev.key()=="Escape"&&!crate::ime_key(&ev){close()}>
    <div class="modal community-detail-modal" node_ref=dialog tabindex="-1" role="dialog" aria-modal="true" aria-label=entry.name.clone() on:click=move|ev|ev.stop_propagation()>
    <button class="icon-btn community-detail-close" title=move||w.t("action.cancel") on:click=move|_|close() disabled=actions.busy>{icon("close",14)}</button>
    <div class="community-detail-scroll" hidden=history>
    <div class="community-detail-preview">
    <Show when=move||show_image&&!failed_image.get() fallback=move||view!{<div class="community-detail-placeholder">{move||w.t(if show_image{"community.previewUnavailable"}else{"community.noPreview"})}</div>}>
    <img src=entry.image.clone() referrerpolicy="no-referrer" alt="" on:error=move|_|failed_image.set(true)/>
    </Show>
    </div>
    <div class="community-detail-content">
    <div class="community-detail-meta">
    <Show when=move||entry.featured&&w.prefs.with(|p|p.featured)><span class="c-featured-badge">{move||w.t("community.featured")}</span></Show>
    <span class="tag">"v"{entry.version}</span><span class="tag">{entry.category}</span>
    </div>
    <h2>{entry.name.clone()}</h2>
    <div class="community-detail-author">
    {move ||b.catalog.with(|catalog| item.with_value(|selected| {
        catalog.entries.iter().find(|row| row.source == selected.source && row.id == selected.id
            && row.version == selected.version && row.download_url == selected.download_url)
            .and_then(|row|row.stats.clone())
    })).map(|stats|view!{<span class="download-summary">{move||summary(w,&stats)}</span>})}
    <span>{move||w.t("community.by").replace("{author}",&entry.author)}</span>
    {(!entry.contributors.is_empty()).then(||view!{<span class="community-detail-separator">"|"</span><span>{move||w.t("community.contributors")}" · "{entry.contributors}</span>})}
    </div>
    <div class="community-detail-links">
    {entry.homepage.starts_with("https://").then(||view!{<button class="detail-link" on:click=move|_|link(false)>{icon("external",14)}{entry.homepage}</button>})}
    {(!entry.email.is_empty()).then(||view!{<button class="detail-link" on:click=move|_|link(true)>{icon("mail",14)}{entry.email}</button>})}
    </div>
    <div role="status">{failure}</div>
    <div class="community-detail-desc">{move||if entry.description.is_empty(){w.t("community.noDescription")}else{entry.description.clone()}}</div>
    {disabled.then(||view!{<div class="community-unavailable-note">{move||w.t("community.scriptUnavailableHelp")}</div>})}
    <div class="community-history"><button class="gh-btn" disabled=blocked on:click=move|_|history.set(true)>{move||w.t("community.versionHistory")}</button></div>
    </div></div>
    <Show when=move||history.get()><History w actions item history/></Show>
    <div class="modal-foot community-detail-actions" hidden=history>
    <button class="gh-btn" class:active=favorite aria-pressed=move||favorite.get().to_string() title=move||w.t("community.favorites") on:click=move|_|toggle.run(Some(target.clone()))>{icon("star",15)}</button>
    <button class="gh-btn" disabled=blocked on:click=move|_|start(Action::Run)>{icon("play",14)}{move||w.t("community.runWithoutInstall")}</button>
    <InstallControls w state busy=actions.busy start=Callback::new(start) class="accent-btn" save_class="gh-btn"/>
    </div></div></div>
    }
}

#[component]
fn History(
    w: Workspace,
    actions: Actions,
    item: StoredValue<Entry>,
    history: RwSignal<bool>,
) -> impl IntoView {
    let rows = RwSignal::new(Vec::<Revision>::new());
    let notice = RwSignal::new(untrack(|| w.t("community.loadingHistory")));
    let args = json!({"key":item.with_value(key)});
    let request = Request::new(RequestPanel::History);
    spawn_local(async move {
        let reply = request.run::<Vec<Revision>>("script_history", args).await;
        if rows.is_disposed() {
            return;
        }
        match reply {
            Ok(list) => {
                let empty = list.is_empty();
                rows.try_set(list);
                notice.try_set(if empty {
                    untrack(|| w.t("community.noRevisions"))
                } else {
                    String::new()
                });
            }
            Err(e) => {
                notice.try_set(e);
            }
        }
    });
    let local = Memo::new(move |_| {
        item.with_value(|e| {
            actions.files.with(|files| {
                files
                    .iter()
                    .find(|f| f.folder.is_none() && stem(&f.file) == stem(&e.name))
                    .cloned()
            })
        })
    });
    let save = move |sha: String, copy: bool| {
        if actions.busy.get_untracked() {
            return;
        }
        let e = item.get_value();
        let previous = local.get_untracked();
        let mut prompt = None;
        let action = if copy {
            RevisionAction::Copy
        } else if let Some(file) = &previous {
            if actions.dirty.get_untracked()
                && actions.edited_file.get_untracked().as_ref() == Some(&file.file)
            {
                notice.set(untrack(|| w.t("update.unsaved")));
                return;
            }
            let question = untrack(|| {
                format!(
                    "{}\n\n{}",
                    w.t("community.restoreConfirm"),
                    w.t("update.otherNote")
                )
            });
            prompt = Some(question);
            RevisionAction::Downgrade
        } else {
            prompt = Some(format!(
                "{}\n\n{}",
                e.name,
                untrack(|| w.t("update.otherNote"))
            ));
            RevisionAction::Install
        };
        let args = json!({"key":key(&e),"sha":sha,"action":action,"previous":previous});
        actions.busy.set(true);
        spawn_local(async move {
            if let Some(question) = prompt
                && !crate::message(question, true).await
            {
                actions.busy.set(false);
                return;
            }
            notice.set(untrack(|| w.t("action.downloading")));
            let msg = match call::<Saved>("save_revision", args).await {
                Ok(saved) => {
                    actions.refresh.run(true);
                    if saved.installation.is_some() {
                        actions.refresh.run(false)
                    }
                    untrack(|| match saved.installation {
                        Some(Ok(true)) => format!("{} · {}", w.t("ui.installed"), saved.file),
                        Some(Ok(false)) => format!("{} · {}", saved.file, w.t("update.activeNote")),
                        Some(Err(e)) => format!("{} {e}", w.t("upload.offline")),
                        None => format!(
                            "{} · {}",
                            w.t("nav.myScripts"),
                            saved.backup.map_or_else(
                                || saved.file.clone(),
                                |f| format!("{} · {f}", saved.file)
                            )
                        ),
                    })
                }
                Err(e) => e,
            };
            notice.try_set(msg);
            actions.busy.set(false);
        });
    };
    view! {
    <div class="community-history-view">
    <div class="community-history-head">
    <button class="gh-btn" disabled=actions.busy on:click=move|_|history.set(false)>{icon("back",14)}{move||w.t("community.back")}</button>
    <h2>{move||w.t("community.versionHistory")}</h2><p>{item.with_value(|e|e.name.clone())}</p>
    </div>
    <div class="community-history-note">{move||w.t("update.otherNote")}</div>
    <div class="community-history-list">
    <div role="status">{notice}</div>
    {move||rows.get().into_iter().map(|row|{
     let copy=row.sha.clone();
     let short=row.sha.chars().take(7).collect::<String>();
     view!{
     <div class="community-history-row"><div>
     <strong>{row.date.chars().take(10).collect::<String>()}</strong>
     {(!row.version.is_empty()).then(||view!{<span class="tag">"v"{row.version}</span>})}
     <span class="community-history-sha">{short}</span>
     <div class="community-history-message">{row.message}</div></div>
     <div class="community-history-actions">
     <button class="gh-btn" disabled=actions.busy on:click=move|_|save(copy.clone(),true)>{move||w.t("community.saveCopy")}</button>
     <button class="accent-btn" disabled=actions.busy on:click=move|_|save(row.sha.clone(),false)>{move||w.t(if local.with(Option::is_some){"community.downgrade"}else{"community.install"})}</button>
     </div></div>
     }
    }).collect_view()}
    </div></div>
    }
}
