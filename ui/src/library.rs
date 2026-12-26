use crate::{icons::icon, settings::Workspace};
use asm_core::metadata::{Script, stem};
use leptos::prelude::*;

use asm_core::community::artwork::Card;

#[component]
pub fn Preview(image: String, size: u16) -> impl IntoView {
    let failed = RwSignal::new(image.is_empty());
    view! {
        <div class="script-art">
          <Show when=move||!failed.get() fallback=move||icon("code",size)>
            <img src=image.clone() loading="lazy" alt="" on:error=move |_|failed.set(true)/>
          </Show>
        </div>
    }
}

#[component]
fn FileDetails(w: Workspace, script: Script, category: String, status: String) -> impl IntoView {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(script.modified as f64))
        .to_locale_date_string(
            &w.prefs.with(|p| p.language.clone()),
            &wasm_bindgen::JsValue::UNDEFINED,
        );
    let version = script.info.version;
    let size = if script.size < 1024 {
        format!("{} B", script.size)
    } else {
        format!("{:.1} KiB", script.size as f64 / 1024.)
    };
    view! {
        <dl class="file-details">
            <dt>{move||w.t("local.status")}</dt><dd>{status}</dd>
            <dt>{move||w.t("local.name")}</dt><dd>{script.file}</dd>
            <dt>{move||w.t("local.modified")}</dt><dd>{String::from(date)}</dd>
            <dt>{move||w.t("local.size")}</dt><dd>{size}</dd>
            {(!version.is_empty()).then(||view!{<dt>{move||w.t("ui.version")}</dt><dd>"v"{version}</dd>})}
            {(!category.is_empty()).then(||view!{<dt>{move||w.t("community.category")}</dt><dd>{category}</dd>})}
        </dl>
    }
}

pub async fn confirm_install(w: Workspace, title: &str) -> bool {
    let warning = untrack(|| w.t("update.otherNote"));
    crate::message(format!("{title}\n\n{warning}"), true).await
}
pub async fn install_file(
    file: &str,
    folder: Option<&str>,
    title: &str,
    revision: &str,
) -> Result<bool, String> {
    crate::call(
        "install_script",
        serde_json::json!({"file":file,"folder":folder,"title":title,"revision":revision}),
    )
    .await
}

// Keep each inspector alive across page unmounts without holding on to
// script metadata. The visible row is always resolved from the latest list.
#[derive(Clone, Copy)]
pub struct Inspectors {
    selected: RwSignal<[Option<String>; 4]>,
    open: RwSignal<[bool; 4]>,
    current: Memo<usize>,
}

impl Inspectors {
    const REMOTE: usize = 3;

    pub fn new(w: Workspace, local: RwSignal<bool>, filter_index: Memo<usize>) -> Self {
        let default_open = Memo::new(move |_| w.prefs.with(|p| p.details));
        let open = RwSignal::new([default_open.get_untracked(); 4]);
        Effect::new(move |_| open.set([default_open.get(); 4]));
        Self {
            selected: RwSignal::default(),
            open,
            current: Memo::new(move |_| {
                if local.get() {
                    filter_index.get()
                } else {
                    Self::REMOTE
                }
            }),
        }
    }

    fn choose(self, file: String) {
        let index = self.current.get_untracked();
        self.selected.update(|rows| rows[index] = Some(file));
        self.open.update(|open| open[index] = true);
    }

    fn changed(self, old: &str, new: Option<&str>) {
        self.selected.update(|rows| {
            for row in &mut rows[..Self::REMOTE] {
                if row.as_deref() == Some(old) {
                    *row = new.map(str::to_owned);
                }
            }
        });
    }

    fn close(self) {
        use wasm_bindgen::JsCast;
        if let Ok(Some(row)) = document().query_selector(".library-row.selected")
            && let Some(element) = row.dyn_ref::<web_sys::HtmlElement>()
        {
            let _ = element.focus();
        }
        let index = self.current.get_untracked();
        self.open.update(|open| open[index] = false);
    }
}

#[component]
pub fn Library(
    verify: Callback<(String, String)>,
    inspectors: Inspectors,
    navigate: Callback<&'static str>,
    differences: crate::reconcile::Differences,
    share: crate::share::Share,
    updates: crate::updates::Updates,
    request_run: Callback<crate::run::Target>,
    edited_file: Memo<Option<String>>,
    dirty: Memo<bool>,
    file_changed: Callback<(String, Option<String>)>,
    watched: crate::watched::Watched,
    query: RwSignal<String>,
    w: Workspace,
    local: RwSignal<bool>,
    files: Memo<Vec<Script>>,
    saved: Memo<bool>,
    starred: Memo<std::collections::HashSet<String>>,
    pending: RwSignal<bool>,
    update_favorites: Callback<Option<String>>,
    local_files: RwSignal<Vec<Script>>,
    inventory: Memo<Inventory>,
    connected: RwSignal<bool>,
    scanning: RwSignal<bool>,
    connecting: RwSignal<bool>,
    local_error: RwSignal<Option<String>>,
    favorite_count: Memo<usize>,
    community_favorites: Callback<String>,
    load: Callback<String>,
    open: Callback<&'static str>,
    refresh: Callback<bool>,
    busy: RwSignal<bool>,
) -> impl IntoView {
    let status = move |installed: bool| {
        w.t(if connecting.get() {
            "common.loading"
        } else if !connected.get() {
            "affinityStatus.disconnected"
        } else if installed {
            "ui.installed"
        } else {
            "ui.unverified"
        })
    };
    let remote = Memo::new(move |_| {
        if !saved.get() || favorite_count.get() == 0 {
            return Vec::new();
        }
        updates.browser.catalog.with(|catalog| {
            local_files.with(|local| {
                starred.with(|keys| {
                    asm_core::community::filter::Filters::remote_favorites(
                        &catalog.entries,
                        &query.get(),
                        keys,
                        local,
                    )
                    .into_iter()
                    .map(|idx| {
                        let entry = &catalog.entries[idx];
                        (entry.name.clone(), entry.image.clone())
                    })
                    .collect::<Vec<_>>()
                })
            })
        })
    });

    let run_script = Callback::new(move |script: Script| {
        request_run.run(if local.get_untracked() {
            crate::run::Target::Disk(script)
        } else {
            crate::run::Target::Affinity(script.file)
        });
    });
    let refresh_source = move |script: &Script| {
        if script.folder.is_some() {
            watched.refresh();
        } else {
            refresh.run(true);
        }
    };
    let install = Callback::new(move |script: Script| {
        if busy.get_untracked() {
            return;
        }
        let changed = differences.with_untracked(|set| set.contains(&script));
        busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            let revision =
                match crate::call::<String>("install_revision", serde_json::json!({"item":script}))
                    .await
                {
                    Ok(revision) => revision,
                    Err(error) => {
                        busy.set(false);
                        refresh_source(&script);
                        crate::message(error, false).await;
                        return;
                    }
                };
            let warning = untrack(|| {
                w.t(if changed {
                    "update.activeNote"
                } else {
                    "update.otherNote"
                })
            });
            if !crate::message(format!("{}\n\n{}", script.info.name, warning), true).await {
                busy.set(false);
                return;
            }
            let answer = install_file(
                &script.file,
                script.folder.as_deref(),
                &script.info.name,
                &revision,
            )
            .await;
            let message = match answer {
                Ok(true) => {
                    differences.update(|set| {
                        set.remove(&script);
                    });
                    None
                }
                Ok(false) => Some(untrack(|| w.t("ui.installed"))),
                Err(e) => {
                    refresh_source(&script);
                    Some(e)
                }
            };
            busy.set(false);
            refresh.run(false);
            if let Some(msg) = message {
                crate::message(format!("{} — {msg}", script.info.name), false).await;
            }
        });
    });

    let mutation = RwSignal::new(None::<(Script, bool)>);
    let cancel_mutation = Callback::new(move |()| mutation.set(None));
    let changed = Callback::new(move |(old, new): (String, Option<String>)| {
        mutation.set(None);
        inspectors.changed(&old, new.as_deref());
        file_changed.run((old, new));
        update_favorites.run(None);
        refresh.run(true);
    });
    let download = RwSignal::new(None::<String>);
    let close_download = Callback::new(move |()| download.set(None));
    let downloaded = Callback::new(move |file: String| {
        download.set(None);
        query.set(String::new());
        inspectors.selected.update(|rows| rows[0] = Some(file));
        local.set(true);
        refresh.run(true);
    });
    let tab = move |on_disk| {
        watched.active.set(false);
        local.set(on_disk);
        refresh.run(on_disk);
    };
    let choice = Memo::new(move |_| {
        let selected = inspectors
            .selected
            .with(|rows| rows[inspectors.current.get()].clone());
        files.with(|items| {
            selected
                .and_then(|name| items.iter().find(|s| s.file == name).cloned())
                .or_else(|| items.first().cloned())
        })
    });
    let headers = crate::transfer::Headers::default();
    Effect::new(move |_| {
        headers.refresh(!local.get() && !watched.active.get() && !connecting.get());
    });
    let artwork = updates.artwork;
    let selected_card = Memo::new(move |_| {
        choice.with(|script| {
            script
                .as_ref()
                .and_then(|s| artwork.with(|index| index.get(s).cloned()))
                .unwrap_or_default()
        })
    });
    let selected_update = Memo::new(move |_| {
        if !local.get() {
            return None;
        }
        choice.with(|s| {
            updates.plan.with(|plan| {
                plan.lookup(&s.as_ref()?.file)
                    .map(|update| update.next.version.clone())
            })
        })
    });
    let details = Memo::new(move |_| inspectors.open.with(|open| open[inspectors.current.get()]));
    view! {
        {move ||mutation.get().map(|(item,remove)|view!{<crate::mutation::Dialog w item remove busy close=cancel_mutation changed/>})}
        {move ||download.get().map(|title|view!{<crate::transfer::Download w title busy close=close_download saved=downloaded/>})}
        <main class="main" id="main">
          <div class="screen">
            <Show when=move||local.get()&&!saved.get()&&!updates.page.get()&&!watched.active.get()&&!connecting.get()&&!connected.get()>
              <button id="local-status" class="settings-error" on:click=move|_|navigate.run("affinity-status")>{move||w.t("affinityStatus.offlineMyScripts")}</button>
            </Show>
            <Show when=move || !saved.get()&&!updates.page.get()><div class="cat-tabs" id="local-tabs">
              <div class="library-tabs">
                <button class="cat-tab" class:active=move ||local.get()&&!watched.active.get() on:click=move |ev|{crate::nav::slide(&ev);tab(true)}>{crate::nav::pill()}{move ||w.t("local.tabLocal")}<span class="count">{move ||local_files.with(Vec::len)}</span></button>
                <button class="cat-tab" class:active=move ||watched.active.get() on:click=move |ev|{crate::nav::slide(&ev);watched.active.set(true);watched.refresh();}>{crate::nav::pill()}{move ||w.t("local.tabWatched")}<span class="count">{move ||watched.count()}</span></button>
                <button class="cat-tab" class:active=move ||!local.get()&&!watched.active.get() on:click=move |ev|{crate::nav::slide(&ev);tab(false)}>{crate::nav::pill()}{move ||w.t("local.tabAffinity")}<span class="count">{move ||inventory.with(|i|i.remote_only.len())}</span></button>
              </div>
              <button class="gh-btn compact" style="margin-left:auto" on:click=move |_|open.run("folder")>{move ||w.t("settings.openFolder")}</button>
            </div>
            </Show>
            <Show when=move||updates.page.get()&&updates.unavailable()&&!files.with(Vec::is_empty)><div class="community-error" role="status">{move||w.t("ui.unavailable")}</div></Show>
            <div id="local-content">
              <Show when=move ||watched.active.get()&&!saved.get() fallback=move ||view!{
              <div>
              <Show when=move ||(files.with(Vec::is_empty)&&remote.with(Vec::is_empty))||local_error.with(Option::is_some)>
                <div class="empty" role="status">{move ||{
                  if let Some(error)=local_error.get(){return error;}
                  w.t(if scanning.get()||((updates.page.get()||saved.get())&&updates.browser.loading.get())||(!local.get()&&connecting.get())||(saved.get()&&pending.get()){"common.loading"}
                      else if !local.get()&&!connected.get(){"affinityStatus.offlineMyScripts"}
                      else if updates.page.get()&&updates.unavailable(){"ui.unavailable"}
                      else if updates.page.get()&&updates.plan.with(|plan|plan.count()==0){"community.emptyNoUpdates"}
                      else if saved.get()&&favorite_count.get()==0{"community.emptyNoFavorites"}
                      else if !local.get()&&inventory.with(|i|i.remote_only.is_empty()){"local.noRemote"}
                      else if saved.get()&&updates.unavailable(){"ui.unavailable"}
                      else if !saved.get()&&local.get()&&local_files.with(Vec::is_empty){"local.empty"}
                      else{"local.noMatches"})
                }}</div>
              </Show>
              <div class="library-table">
               <For each=move ||files.get() key=|s|s.clone() children=move |script|{
                  let key=StoredValue::new(stem(&script.file));

                  let item=StoredValue::new(script.clone());
                  let file=StoredValue::new(script.file);
                  let installed=move ||!local.get()||inventory.with(|i|file.with_value(|name|i.installed.contains(name)));
                  let label=script.info.name;
                  let choose=move || inspectors.choose(file.get_value());
                  view!{
                    <div class="table-row library-row" tabindex="0"
                     class:selected=move ||details.get()&&choice.with(|s|s.as_ref().is_some_and(|s|s.file==file.get_value()))
                     on:click=move |_|choose() on:keydown=move |e|if e.key()=="Enter"&&!crate::ime_key(&e){choose();}>
                      {move||{
                          let image = item.with_value(|s|artwork.with(|index|index.get(s).map(|card|card.image.clone()).unwrap_or_default()));
                          view!{<Preview image size=22/>}
                      }}
                      <div><div class="row-name-head"><Show when=move ||local.get()><button class="row-fav" disabled=move ||pending.get()
                        title=move ||w.t("community.favorites")
                        class:active=move ||starred.with(|keys|keys.contains(&key.get_value()))
                        aria-pressed=move ||starred.with(|keys|keys.contains(&key.get_value())).to_string()
                        on:keydown=move |e|e.stop_propagation()
                        on:click=move |e|{e.stop_propagation();update_favorites.run(Some(file.get_value()));}>{icon("star",13)}</button></Show>
                        <div class="row-name">{label}</div></div><Show when=move||local.get() fallback=move||view!{<crate::transfer::RemoteDescription headers title=file.get_value()/>}>
                            <div class="row-desc">{script.info.description.clone()}</div>
                        </Show></div>
                      <div class="script-meta">
                        {(!script.info.version.is_empty()).then(||view!{<span>"v"{script.info.version}</span>})}
                        <span hidden=move ||!connected.get()&&!connecting.get()
                              title=move ||(connected.get()&&!connecting.get()&&!installed()).then(||w.t("update.otherNote"))
                              class:installed=move||connected.get()&&!connecting.get()&&installed()>{move||status(installed())}</span>
                      </div>
                      <div class="library-actions" on:keydown=move |e|e.stop_propagation()>
                        <Show when=move ||!local.get()>
                          <button class="icon-btn" disabled=move ||busy.get() title=move ||w.t("download.toLibrary")
                            on:click=move |e|{e.stop_propagation();download.set(Some(file.get_value()));}>{icon("download",15)}</button>
                          <button class="icon-btn" disabled=move ||busy.get() title=move ||w.t("download.saveAs")
                            on:click=move |e|{e.stop_propagation();crate::transfer::export(file.get_value(),true,busy);}>{icon("folderDown",15)}</button>
                        </Show>
                        <button class="icon-btn" title=move||w.t("share.heading") disabled=busy on:click=move|ev|{
                            ev.stop_propagation();
                            use asm_core::community::share::Source;
                            share.set(Some(if local.get_untracked(){Source::Local(file.get_value())}else{Source::Affinity(file.get_value())}));
                        }>{icon("github",14)}</button>
                        <Show when=move ||local.get()&&!installed()>
                          <button class="icon-btn" title=move ||w.t("community.install") disabled=move ||busy.get()||!connected.get()
                            on:click=move |e|{e.stop_propagation();install.run(item.get_value());}>{icon("install",15)}</button>
                        </Show>
                        <button class="icon-btn" disabled=move ||busy.get()||!connected.get() title=move ||w.t("community.runWithoutInstall")
                          on:click=move |ev|{ev.stop_propagation();run_script.run(item.get_value());}>{icon("play",15)}</button>
                        <button class="icon-btn" disabled=move ||busy.get() title=move ||w.t("action.edit")
                          on:click=move |ev|{ev.stop_propagation();load.run(file.get_value());}>{icon("edit",15)}</button>
                        <Show when=move||local.get()&&item.with_value(|s|differences.with(|set|set.contains(s)))>
                          <button class="accent-btn compact update row-update" title=move||w.t("sync.changed") disabled=move||busy.get()||!connected.get() on:click=move|ev|{ev.stop_propagation();install.run(item.get_value());}>{icon("update",14)}<span>"Affinity"</span></button>
                        </Show>
                        <Show when=move||local.get()&&updates.plan.with(|p|file.with_value(|name|p.lookup(name).is_some()))>
                        <button class="accent-btn compact update row-update" disabled=move||busy.get()||scanning.get()||local_error.with(Option::is_some)||updates.browser.loading.get()
                        title=move||w.t("local.updateAvailable") on:click=move|ev|{ev.stop_propagation();updates.show(&[item.get_value()]);}>{icon("update",14)}<span>{move||w.t("community.update")}</span></button>
                        </Show>
                      </div>
                    </div>
                  }
               }/>
              </div>
              <Show when=move||!remote.with(Vec::is_empty)>
                 <h3>{move||w.t("nav.community")}</h3>
                 {move||remote.get().into_iter().map(|(name,image)|{
                     let target=name.clone();
                     view!{<button class="remote-favorite" on:click=move|_|community_favorites.run(target.clone())>
                        <Preview image size=16/>{name}{icon("chevronR",14)}
                     </button>}
                 }).collect_view()}
              </Show>
              </div>}>
                <crate::watched::Table differences w watched query inventory connected busy install request_run/>
              </Show>
            </div>
          </div>
        </main>
        <Show when=move ||!watched.active.get()&&details.get()&&choice.get().is_some()>
          <aside id="inspector">
            <div class="panel-title">{move ||w.t("community.details")}<button class="icon-btn" title=move||w.t("action.done") on:click=move |_|inspectors.close()>{icon("close",14)}</button></div>
            {move||view!{<Preview image=selected_card.with(|card|card.image.clone()) size=40/>}}
            <h2>{move ||choice.get().unwrap_or_default().info.name}</h2>
            {move ||choice.get().filter(|_|local.get()).map(|s|{
                let Card {author,description,..} = selected_card.get();
                let author=if s.info.author.is_empty(){author}else{s.info.author};
                let description=if s.info.description.is_empty(){description}else{s.info.description};
                view!{
                    {(!author.is_empty()).then(||view!{<small>{move||w.t("community.by").replace("{author}",&author)}</small>})}
                    <p>{description}</p>
                }
            })}
            {move ||choice.get().filter(|_|!local.get()).map(|s|view!{<crate::transfer::RemoteDetails w headers title=s.file/>})}
            <div class="detail-controls">
             <Show when=move ||!local.get()>
                <button class="gh-btn compact" disabled=move ||busy.get() on:click=move |_|if let Some(s)=choice.get_untracked(){download.set(Some(s.file))}>{icon("download",15)}{move ||w.t("download.toLibrary")}</button>
             </Show>
             <Show when=move ||local.get()&&choice.with(|s|s.as_ref().is_some_and(|s|inventory.with(|inv|!inv.includes(s))))>
                <button class="gh-btn compact" disabled=move ||busy.get()||connecting.get()||!connected.get()
                    title=move||w.t("update.otherNote")
                    on:click=move |_|if let Some(s)=choice.get_untracked(){verify.run((s.info.name, s.file))}>{move ||w.t("sync.verify")}</button>
                <button class="gh-btn compact" disabled=move ||busy.get()||!connected.get() on:click=move |_|if let Some(s)=choice.get_untracked(){install.run(s)}>{move ||w.t("community.install")}</button>
             </Show>
             <button class="accent-btn compact" disabled=move ||busy.get()||!connected.get() on:click=move |_|if let Some(file)=choice.get_untracked(){run_script.run(file)}>{icon("play",15)}{move ||w.t("action.run")}</button>
             <button class="gh-btn compact edit-script" disabled=move ||busy.get() on:click=move |_|if let Some(file)=choice.get_untracked(){load.run(file.file)}>{icon("edit",15)}{move ||w.t("action.edit")}</button>
            </div>
            <Show when=move ||local.get()>
              {move||selected_update.get().map(|version|view!{
                <button class="accent-btn compact update script-update" disabled=move||busy.get()||scanning.get()||local_error.with(Option::is_some)||updates.browser.loading.get()
                    on:click=move |_|if let Some(script)=choice.get_untracked(){updates.show(&[script])}>
                    {icon("update",14)}{move||w.t("community.update")}" · v"{version}
                </button>
              })}
              {move||choice.get().map(|script|{
                let label=status(inventory.with(|inv|inv.includes(&script)));
                view!{<FileDetails w script category=selected_card.with(|c|c.category.clone()) status=label/>}
              })}
              <div class="detail-more">
                <button class="icon-btn" title=move ||w.t("action.rename") disabled=move ||busy.get()||pending.get()
                  on:click=move |_|if let Some(s)=choice.get_untracked(){mutation.set(Some((s,false)))}>{icon("rename",15)}</button>
                <button class="icon-btn" title=move ||w.t("download.saveAs") disabled=move ||busy.get()
                  on:click=move |_|if let Some(s)=choice.get_untracked(){crate::transfer::export(s.file,false,busy)}>{icon("download",15)}</button>
                <button class="icon-btn danger" title=move ||w.t("local.trash") disabled=move ||busy.get()||pending.get()||(dirty.get()&&choice.with(|s|s.as_ref().is_some_and(|s|edited_file.get().as_ref()==Some(&s.file))))
                  on:click=move |_|if let Some(s)=choice.get_untracked(){mutation.set(Some((s,true)))}>{icon("trash",15)}</button>
              </div>
            </Show>
          </aside>
        </Show>
    }
}

use asm_core::listing::{Filters, Inventory, Order, Status};

#[component]
pub fn Tools(
    w: Workspace,
    filters: RwSignal<[Filters; 3]>,
    filter_index: Memo<usize>,
    connected: RwSignal<bool>,
) -> impl IntoView {
    let current = move || filters.with(|f| f[filter_index.get()]);
    let status = move || {
        if connected.get() {
            current().status
        } else {
            Status::All
        }
    };
    view! {
        <button class="icon-btn" class:filtered=move || status()!=Status::All||current().order!=Order::Favorites
          title=move ||format!("{} · {}",w.t("local.status"),w.t("ui.sort"))
          popovertarget="library-filters" style="anchor-name:--filters">{icon("filters",15)}</button>
        <div class="tool-menu" id="library-filters" popover="auto" style="position-anchor:--filters">
           <label>{move ||w.t("local.status")}
              <select class="view-select" disabled=move ||!connected.get() on:change=move |e|{
                let value=match event_target_value(&e).as_str(){"installed"=>Status::Installed,"local"=>Status::Local,_=>Status::All};
                filters.update(|f|f[filter_index.get_untracked()].status=value);
              }>
                <option value="all" prop:selected=move ||status()==Status::All>{move ||w.t("community.all")}</option>
                <option value="installed" prop:selected=move ||status()==Status::Installed>{move ||w.t("ui.installed")}</option>
                <option value="local" prop:selected=move ||status()==Status::Local>{move ||w.t("ui.unverified")}</option>
              </select>
           </label>
           <label>{move ||w.t("ui.sort")}
              <select class="view-select" on:change=move |e|{
                let value=match event_target_value(&e).as_str(){"name"=>Order::Name,"modified"=>Order::Modified,"size"=>Order::Size,_=>Order::Favorites};
                filters.update(|f|f[filter_index.get_untracked()].order=value);
              }>
                <option value="fav" prop:selected=move ||current().order==Order::Favorites>{move ||w.t("community.favorites")}</option>
                <option value="name" prop:selected=move ||current().order==Order::Name>"A – Z"</option>
                <option value="modified" prop:selected=move ||current().order==Order::Modified>{move ||w.t("local.modified")}</option>
                <option value="size" prop:selected=move ||current().order==Order::Size>{move ||w.t("local.size")}</option>
              </select>
           </label>
        </div>
    }
}
