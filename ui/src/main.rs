mod api;
mod community;
mod docs;
mod folders;
mod share;
mod transfer;
mod updates;
mod watched;
use asm_core::listing::{Filters, Inventory};
use asm_core::metadata::{Metadata, Script, stem};
mod health;
mod icons;
mod library;
mod mutation;
mod nav;
mod panel;
mod reads;
mod reconcile;
mod resources;
mod run;
use icons::icon;
mod editor;
mod import;
mod settings;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window","__TAURI__","core"])]
    async fn invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

async fn call<T: serde::de::DeserializeOwned>(
    name: &str,
    args: serde_json::Value,
) -> Result<T, String> {
    let value = args
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    let answer = invoke(name, value).await.map_err(|e| {
        // Tauri itself can reject an invocation with a plain string.
        if let Some(message) = e.as_string() {
            return message;
        }
        serde_wasm_bindgen::from_value::<asm_core::ipc::CommandError>(e.clone())
            .map(asm_core::ipc::CommandError::message)
            .unwrap_or_else(|_| format!("{e:?}"))
    })?;
    serde_wasm_bindgen::from_value(answer).map_err(|e| e.to_string())
}

async fn message(text: String, confirm: bool) -> bool {
    call::<bool>("message", json!({"text":text,"confirm":confirm}))
        .await
        .unwrap_or(false)
}

#[derive(Default)]
pub(crate) enum EditorOutput {
    #[default]
    Empty,
    Saved,
    MissingName,
    NoDocument,
    Text(String),
}

enum BridgeStatus {
    Checking,
    Library(usize),
    Disconnected(String),
}

impl BridgeStatus {
    fn label(&self, w: settings::Workspace) -> String {
        let detail = match self {
            Self::Checking => return w.t("affinityStatus.checking"),
            Self::Library(count) => w.t("ui.scriptCount").replace("{count}", &count.to_string()),
            Self::Disconnected(_) => w.t("affinityStatus.disconnected"),
        };
        format!("Affinity · {detail}")
    }
}

async fn discard(w: settings::Workspace, dirty: Memo<bool>) -> bool {
    !dirty.get_untracked() || message(untrack(|| w.t("editor.discard")), true).await
}

use serde::Serialize;

#[component]
fn App() -> impl IntoView {
    let page = RwSignal::new(match window().location().hash().as_deref() {
        Ok("#affinity-status") => "affinity-status",
        Ok("#docs") => "docs",
        Ok("#updates") => "updates",
        Ok("#community") => "community",
        Ok("#favorites") => "favorites",
        Ok("#resources") => "resources",
        Ok("#develop") => "develop",
        _ => "local",
    });
    let busy = RwSignal::new(false);
    let reads = reads::Reads::new(busy);
    let w = settings::Workspace::init(page);
    Effect::new(move |_| {
        if w.open.get() {
            reads.cancel();
            page.set("app-settings");
            w.open.set(false);
        }
    });
    let open = Callback::new(move |target: &'static str| {
        spawn_local(async move {
            if let Err(e) = call::<()>("open_target", json!({"target":target})).await {
                message(e, false).await;
            }
        })
    });
    let upgrade = RwSignal::new(None::<String>);
    let checking = RwSignal::new(false);
    let feedback = RwSignal::new("");
    let check_release = move |manual: bool| {
        if checking.get_untracked() {
            return;
        }
        checking.set(true);
        feedback.set("");
        spawn_local(async move {
            match call::<Option<String>>("check_updates", json!({})).await {
                Ok(version) => {
                    if manual && version.is_none() {
                        feedback.set("release.current");
                    }
                    upgrade.set(version.clone());
                    if let Some(version) = version {
                        let question =
                            untrack(|| w.t("release.prompt")).replace("{version}", &version);
                        if message(question, true).await {
                            open.run("release");
                        }
                    }
                }
                Err(_) if manual => feedback.set("ui.unavailable"),
                Err(_) => {}
            }
            checking.set(false);
        });
    };
    check_release(false);
    let search = NodeRef::<leptos::html::Input>::new();
    let import = import::Import::default();
    let connected = RwSignal::new(false);
    let scripts = RwSignal::new(Vec::<String>::new());
    let docs = docs::Docs::default();
    let browser = community::Browser::default();
    let query = RwSignal::new(String::new());
    let status = RwSignal::new(BridgeStatus::Checking);
    let code = RwSignal::new(String::new());
    let document_loaded = Trigger::new();
    let name_input = NodeRef::<leptos::html::Input>::new();
    let selected = RwSignal::new(String::new());

    let share = share::Share::new(None);
    let target = RwSignal::new(None::<run::Target>);
    let confirm = Memo::new(move |_| {
        share.with(Option::is_some)
            || target.with(Option::is_some)
            || browser.detail.with(Option::is_some)
    });
    let request_run = Callback::new(move |script: run::Target| {
        if !busy.get_untracked() && !confirm.get_untracked() {
            target.set(Some(script));
        }
    });
    let close_run = Callback::new(move |()| target.set(None));
    let output = RwSignal::new(EditorOutput::Empty);
    let preview = RwSignal::new(None::<String>);
    let render = move |_| {
        let Some(read) = reads.start() else { return };
        spawn_local(async move {
            let result = read.remote::<Option<String>>("preview", json!({})).await;
            if !read.finish() {
                return;
            }
            preview.set(None);
            match result {
                Ok(Some(image)) => {
                    if output.with_untracked(|o| matches!(o, EditorOutput::NoDocument)) {
                        output.set(EditorOutput::Empty);
                    }
                    preview.set(Some(image));
                }
                Ok(None) => output.set(EditorOutput::NoDocument),
                Err(e) => output.set(EditorOutput::Text(e)),
            }
        });
    };
    let local = RwSignal::new(true);
    let local_files = RwSignal::new(Vec::<Script>::new());
    let favorites = RwSignal::new(Vec::<String>::new());
    let pending = RwSignal::new(false);
    let update_favorites = Callback::new(move |name: Option<String>| {
        if pending.get_untracked() {
            return;
        }
        pending.set(true);
        spawn_local(async move {
            let command = if name.is_some() {
                "toggle_favorite"
            } else {
                "favorites"
            };
            match call(command, json!({"name":name})).await {
                Ok(keys) => favorites.set(keys),
                Err(e) => {
                    message(e, false).await;
                }
            }
            pending.set(false);
        });
    });
    // Profile recovery already shows the startup error. Avoid a second,
    // blocking favorites alert before the user can choose a valid profile.
    let ready = Memo::new(move |_| w.profile_ready());
    Effect::new(move |_| {
        if ready.get() {
            update_favorites.run(None);
        }
    });
    let starred = Memo::new(move |_| {
        favorites
            .get()
            .into_iter()
            .collect::<std::collections::HashSet<_>>()
    });
    let saved = Memo::new(move |_| page.get() == "favorites");
    let favorite_count = Memo::new(move |_| starred.with(|keys| keys.len()));
    use asm_core::editor::{Saved, script_filename};
    let saved_source = RwSignal::new(Some(Saved::default()));
    let filename = RwSignal::new(String::new());
    let dirty = Memo::new(move |_| {
        saved_source.with(|saved| {
            saved
                .as_ref()
                .is_none_or(|s| filename.with(|name| code.with(|text| s.differs(name, text))))
        })
    });
    Effect::new(move |_| {
        let question = dirty.get().then(|| w.t("editor.discard"));
        spawn_local(async move {
            if let Err(e) = call::<()>("protect_editor", json!({"question":question})).await {
                message(e, false).await;
            }
        });
    });
    let edited_file = Memo::new(move |_| {
        saved_source.with(|saved| {
            saved
                .as_ref()
                .filter(|s| s.disk)
                .map(|s| s.filename.clone())
        })
    });
    let editor_selection = Memo::new(move |_| {
        saved_source.with(|saved| {
            saved
                .as_ref()
                .filter(|s| s.disk == local.get())
                .map(|_| selected.get())
        })
    });
    let file_changed = Callback::new(move |(old, new): (String, Option<String>)| {
        if edited_file.get_untracked().as_ref() != Some(&old) {
            return;
        }
        if let Some(new) = new {
            saved_source.update(|saved| {
                if let Some(s) = saved {
                    s.filename = new.clone()
                }
            });
            selected.set(new.clone());
            if filename.get_untracked() == old {
                filename.set(new);
            }
        } else {
            let keep = dirty.get_untracked();
            saved_source.set((!keep).then(Saved::default));
            selected.set(String::new());
            if !keep {
                filename.set(String::new());
                code.set(String::new());
                output.set(EditorOutput::Empty);
                preview.set(None);
            }
        }
    });
    let scanning = RwSignal::new(false);
    let connecting = RwSignal::new(false);
    let local_error = RwSignal::new(None::<String>);
    let scan_id = RwSignal::new(0u64);
    let scan_files = move |background: bool| {
        let id = scan_id.get_untracked().wrapping_add(1);
        scan_id.set(id);
        if !background {
            scanning.set(true);
            local_error.set(None);
        }
        spawn_local(async move {
            let result = call("local_files", json!({})).await;
            if scan_id.get_untracked() != id {
                return;
            }
            match result {
                Ok(files) => {
                    if local_error.with_untracked(Option::is_some) {
                        local_error.set(None);
                    }
                    if local_files.with_untracked(|current| current != &files) {
                        local_files.set(files);
                    }
                }
                Err(e) => local_error.set(Some(e)),
            }
            // The latest scan may be a watcher refresh that superseded
            // the initial foreground scan.
            if scanning.get_untracked() {
                scanning.set(false);
            }
        })
    };
    let refresh_local = move || scan_files(false);
    refresh_local();
    // A health check can finish while an earlier library request is in flight.
    // Only the newest request may publish titles or change the footer.
    let generation = RwSignal::new(0_u64);
    let disconnect = move |error: String| {
        scripts.set(Vec::new());
        connected.set(false);
        connecting.set(false);
        status.set(BridgeStatus::Disconnected(error));
    };
    let refresh = move || {
        let request = generation.get_untracked().wrapping_add(1);
        generation.set(request);
        connecting.set(true);
        status.set(BridgeStatus::Checking);
        spawn_local(async move {
            let reply = call::<Vec<String>>("library", json!({})).await;
            if generation.get_untracked() != request {
                return;
            }
            match reply {
                Ok(list) => {
                    connected.set(true);
                    status.set(BridgeStatus::Library(list.len()));
                    scripts.set(list);
                    connecting.set(false);
                }
                Err(error) => disconnect(error),
            }
        });
    };
    // A direct read may find a title missing from the category listing.
    // Keep that evidence only until the next refresh or disconnection.
    let verify = Callback::new(move |(title, file): (String, String)| {
        if busy.get_untracked() || connecting.get_untracked() || !connected.get_untracked() {
            return;
        }
        let request = generation.get_untracked();
        busy.set(true);
        spawn_local(async move {
            let reply =
                call::<Option<String>>("verify_installation", json!({"title":title,"file":file}))
                    .await;
            busy.set(false);
            if generation.get_untracked() != request {
                return;
            }
            match reply {
                Ok(Some(found)) => {
                    scripts.update(|list| {
                        if !list.contains(&found) {
                            list.push(found);
                        }
                        status.set(BridgeStatus::Library(list.len()));
                    });
                }
                Ok(None) => {
                    message(
                        format!(
                            "{} — {}\n\n{}",
                            title,
                            untrack(|| w.t("ui.unverified")),
                            untrack(|| w.t("update.otherNote"))
                        ),
                        false,
                    )
                    .await;
                }
                Err(error) => {
                    message(error, false).await;
                }
            }
        });
    });
    let health_entries = RwSignal::new(Vec::new());
    let health_result = Callback::new(move |result: Result<(), String>| match result {
        Ok(()) => refresh(),
        Err(error) => {
            generation.update(|value| *value = value.wrapping_add(1));
            disconnect(error);
        }
    });
    refresh();
    let new_file = move |_| {
        let Some(read) = reads.start() else { return };
        spawn_local(async move {
            let proceed = discard(w, dirty).await;
            if !read.finish() || !proceed {
                return;
            }
            page.set("develop");
            code.set("/**\n * name: New Script\n * description: \n */\n\n".into());
            filename.set(String::new());
            selected.set("New Script".into());
            document_loaded.notify();
            saved_source.set(None);

            output.set(EditorOutput::Empty);
            preview.set(None);
        });
    };
    let open_source = move |title: String, from_disk: bool| {
        let Some(read) = reads.start() else { return };
        spawn_local(async move {
            if !discard(w, dirty).await {
                read.finish();
                return;
            }
            if !read.current() {
                return;
            }
            let result = if from_disk {
                call::<String>("local_read", json!({"file":title})).await
            } else {
                read.remote::<String>("read_script", json!({"title":title}))
                    .await
            };
            if !read.finish() {
                return;
            }
            match result {
                Ok(source) => {
                    filename.set(if from_disk {
                        title.clone()
                    } else {
                        script_filename(&title).unwrap_or_default()
                    });
                    page.set("develop");
                    saved_source.set(Some(Saved::new(
                        filename.get_untracked(),
                        source.clone(),
                        from_disk,
                    )));
                    code.set(source);
                    document_loaded.notify();
                    selected.set(title);
                    preview.set(None);

                    output.set(EditorOutput::Empty);
                }
                Err(e) => output.set(EditorOutput::Text(e)),
            }
        });
    };
    // Only choose an initial document once per visit. A watcher refresh,
    // a cleared buffer, or an explicit open must never trigger another read.
    Effect::new(move |handled: Option<bool>| {
        if page.get() != "develop" {
            return false;
        }
        if handled == Some(true) {
            return true;
        }
        if scanning.get() {
            return false;
        }
        if local.get_untracked()
            && !busy.get_untracked()
            && !dirty.get_untracked()
            && selected.with_untracked(String::is_empty)
            && filename.with_untracked(String::is_empty)
            && local_error.with_untracked(Option::is_none)
            && let Some(file) =
                local_files.with_untracked(|files| files.first().map(|s| s.file.clone()))
        {
            open_source(file, true);
        }
        true
    });
    let editor_message = move || {
        output.with(|value| match value {
            EditorOutput::Saved if !dirty.get() => w.t("editor.saved"),
            EditorOutput::MissingName if filename.with(|name| name.trim().is_empty()) => {
                w.t("editor.missingName")
            }
            EditorOutput::NoDocument => w.t("editor.noDocument"),
            EditorOutput::Text(text) => text.clone(),
            _ => String::new(),
        })
    };
    let save = move || {
        if busy.get_untracked() {
            return;
        }
        let Some(file) = filename.with_untracked(|name| script_filename(name)) else {
            output.set(EditorOutput::MissingName);
            return;
        };
        let source = code.get_untracked();
        let (source, base) = saved_source.with_untracked(|saved| match saved {
            Some(s) => (s.encode(source), s.original(&file)),
            None => (source, None),
        });
        busy.set(true);
        spawn_local(async move {
            match call::<()>(
                "local_save",
                json!({"file":file,"code":source,"original":base}),
            )
            .await
            {
                Ok(()) => {
                    saved_source.set(Some(Saved::new(file.clone(), source, true)));
                    filename.set(file.clone());
                    selected.set(file);

                    output.set(EditorOutput::Saved);
                    local.set(true);
                    query.set(String::new());
                    refresh_local();
                }
                Err(e) => output.set(EditorOutput::Text(e)),
            }
            busy.set(false);
        });
    };
    let updates = updates::Updates::new(page, local_files, browser);
    let keys = move |ev: leptos::ev::KeyboardEvent| {
        if crate::ime_key(&ev)
            || !updates.selection.with_untracked(Vec::is_empty)
            || confirm.get_untracked()
            || untrack(|| import.active())
        {
            return;
        }
        if (ev.meta_key() || ev.ctrl_key())
            && ev.key().eq_ignore_ascii_case("k")
            && !w.open.get_untracked()
        {
            ev.prevent_default();
            if let Some(node) = search.get_untracked() {
                let _ = node.focus();
                node.select();
            }
        }
        if page.get_untracked() == "develop"
            && (ev.meta_key() || ev.ctrl_key())
            && ev.key().eq_ignore_ascii_case("s")
            && !confirm.get_untracked()
            && !w.open.get_untracked()
        {
            ev.prevent_default();
            save();
        }
    };
    let watched = watched::Watched::default();
    watched.refresh();
    let polling = RwSignal::new(false);
    let deferred = RwSignal::new(false);
    if let Ok(timer) = leptos::leptos_dom::helpers::set_interval_with_handle(
        move || {
            if polling.get_untracked()
                || busy.get_untracked()
                || scanning.get_untracked()
                || watched.is_busy()
            {
                return;
            }
            polling.set(true);
            spawn_local(async move {
                if deferred.get_untracked()
                    || matches!(call::<bool>("scripts_changed", json!({})).await, Ok(true))
                {
                    let wait =
                        busy.get_untracked() || scanning.get_untracked() || watched.is_busy();
                    deferred.set(wait);
                    if !wait {
                        scan_files(true);
                        watched.reconcile();
                    }
                }
                polling.set(false);
            });
        },
        std::time::Duration::from_millis(500),
    ) {
        on_cleanup(move || timer.clear());
    }
    let differences = reconcile::observe(local_files, watched, scripts, local_error);
    let inventory = Memo::new(move |_| {
        local_files.with(|items| {
            scripts.with(|titles| {
                watched
                    .folders
                    .with(|dirs| Inventory::new(items, titles, dirs))
            })
        })
    });

    let filter_index = Memo::new(move |_| {
        if updates.page.get() {
            2
        } else {
            usize::from(saved.get())
        }
    });
    let inspectors = library::Inspectors::new(w, local, filter_index);
    let filters = RwSignal::new([Filters::default(); 3]);
    let filtered = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        if local.get() {
            local_files.with(|items| {
                starred.with(|keys| {
                    let mut rows = items
                        .iter()
                        .filter(|s| {
                            (!updates.page.get()
                                || updates.plan.with(|p| p.lookup(&s.file).is_some()))
                                && (!saved.get() || keys.contains(&stem(&s.file)))
                                && s.matches(&q)
                        })
                        .cloned()
                        .collect::<Vec<_>>();
                    if page.get() == "develop" {
                        Filters {
                            order: w.prefs.with(|p| p.editor_order()),
                            ..Default::default()
                        }
                        .apply(&mut rows, None, keys);
                    } else {
                        inventory.with(|inv| {
                            filters.get()[filter_index.get()].apply(
                                &mut rows,
                                connected.get().then_some(&inv.installed),
                                keys,
                            )
                        });
                    }
                    rows
                })
            })
        } else {
            let titles = if page.get() == "develop" {
                scripts.get()
            } else {
                inventory.with(|i| i.remote_only.clone())
            };
            titles
                .iter()
                .filter(|s| s.to_lowercase().contains(&q))
                .map(|title| Script {
                    file: title.clone(),
                    info: Metadata {
                        name: title.clone(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .collect()
        }
    });
    let count = Memo::new(move |_| local_files.with(Vec::len));
    let navigate = Callback::new(move |id: &'static str| match id {
        "issues" => open.run(id),

        _ => {
            query.set(String::new());
            reads.cancel();
            docs.reset();
            if matches!(id, "favorites" | "updates") {
                local.set(true);
            }
            watched.active.set(false);
            page.set(id);
        }
    });
    let community_favorites = Callback::new(move |name: String| {
        browser.show_favorites();
        navigate.run("community");
        query.set(name);
    });
    let refresh_tab =
        Callback::new(move |disk: bool| if disk { refresh_local() } else { refresh() });
    let catalog_files = Memo::new(move |_| {
        let mut files = local_files.get();
        watched.folders.with(|dirs| {
            files.extend(dirs.iter().flat_map(|dir| dir.scripts.iter().cloned()));
        });
        files
    });
    let community_actions = community::Actions {
        updates,
        files: catalog_files,
        aliases: Memo::new(move |_| {
            catalog_files.with(|files| {
                files
                    .iter()
                    .flat_map(|f| f.aliases().into_iter().map(|name| stem(&name)))
                    .collect()
            })
        }),
        edited_file,
        dirty,
        busy,
        refresh: refresh_tab,
        request_run,
    };
    let load = Callback::new(move |title| open_source(title, local.get_untracked()));
    let edit_library = Callback::new(move |file: String| {
        if !local.get_untracked() || w.editor.with_untracked(Option::is_none) {
            load.run(file);
        } else if dirty.get_untracked() && edited_file.get_untracked().as_ref() == Some(&file) {
            page.set("develop");
        } else {
            spawn_local(async move {
                if let Err(error) = call::<()>("edit_local", json!({"file":file})).await {
                    message(
                        format!("{}\n{error}", untrack(|| w.t("editor.openFailed"))),
                        false,
                    )
                    .await;
                }
            });
        }
    });
    let edit = Callback::new(move |(name, source): (String, String)| {
        reads.cancel();
        filename.set(name.clone());
        selected.set(name);
        code.set(source);
        document_loaded.notify();
        saved_source.set(None);

        page.set("develop");
        output.set(EditorOutput::Empty);
        preview.set(None);
    });
    let another_dialog =
        Memo::new(move |_| confirm.get() || !updates.selection.with(Vec::is_empty));
    let pick = import.setup(busy, another_dialog);
    let add = move |_| pick.run(None);
    Effect::new(move |_| {
        let body = document().body().unwrap();
        let _ = body.set_attribute("data-page", page.get());
        w.prefs.with(|p| {
            let _ = body.set_attribute("data-view", p.view(page.get()));
        });
    });
    let is_mac = window()
        .navigator()
        .user_agent()
        .unwrap_or_default()
        .contains("Macintosh");
    if is_mac {
        document().body().unwrap().set_class_name("platform-darwin");
    }
    let search_label = move || {
        w.t(match page.get() {
            "docs" => "docs.searchPlaceholder",
            "community" => "community.searchPlaceholder",
            "resources" | "app-settings" | "affinity-status" => "ui.search",
            _ => "local.searchPlaceholder",
        })
    };
    view! {
        <div class="app-frame" on:keydown=keys>
          <div class="app-body" inert=move ||import.active() || another_dialog.get()>
            <nav::Sidebar w is_mac page navigate count favorite_count updates/>
            <div class="workspace">
              <header class="topbar" data-tauri-drag-region="">
                <h1 id="page-title" data-tauri-drag-region="">{move ||w.t(nav::title(page.get()))}</h1>
                <div id="page-search">{icon("search",15)}<input node_ref=search type="search" autocomplete="off" on:keydown=move|ev|if page.get_untracked()=="docs"&&ev.key()=="Enter"&&!ime_key(&ev){docs.submit(query.get_untracked())} aria-label=search_label placeholder=search_label prop:value=move ||query.get() on:input=move |ev|query.set(event_target_value(&ev))/><kbd>{if is_mac{"⌘ K"}else{"Ctrl K"}}</kbd></div>
                <div class="top-actions">
                  <div id="page-tools">
                    <Show when=move ||matches!(page.get(),"local"|"favorites"|"updates"|"community")>
                    <Show when=move ||page.get()=="community"||(local.get()&&!watched.active.get())><div class="filter-group"><Show when=move||page.get()=="community" fallback=move||view!{<Show when=move||updates.page.get()><updates::Tools w updates files=filtered busy scanning local_error/></Show><library::Tools w filters filter_index connected/><Show when=move||saved.get()><button class="gh-btn compact" on:click=move|_|community_favorites.run(String::new())>{icon("star",14)}{move||w.t("nav.community")}</button></Show>}><community::Tools w b=browser/></Show><div class="view-buttons">
                     {crate::settings::VIEW_MODES.into_iter().map(|(mode,key)|view!{
                       <button class="icon-btn" data-mode=mode title=move ||w.t(key)
                        aria-pressed=move ||w.prefs.with(|p|(p.view(page.get())==mode).to_string())
                        on:click=move |ev|{crate::nav::slide(&ev);w.persist(|p|p.set_view(page.get_untracked(),mode))}>{crate::nav::pill()}{icon(mode,15)}</button>
                     }).collect_view()}
                    </div></div></Show></Show>
                    <Show when=move||page.get()=="community"><community::Menu w b=browser share open navigate busy/></Show>
                  </div>
                  {move ||upgrade.get().map(|version|{
                    let label = format!("{} v{version}", w.t("release.update"));
                    view!{
                      <button class="brand-update" id="btn-brand-update" title=label.clone() aria-label=label
                        on:click=move |_|open.run("release")>{icon("update",15)}</button>
                    }
                  })}
                  <button class="icon-btn" id="btn-brand-gh" title="GitHub" on:click=move |_|open.run("github")>{icon("github",15)}</button>
                  <button class="accent-btn compact" id="btn-open-upload" aria-label=move||w.t("app.addScript") disabled=move ||busy.get() on:click=add><span id="ico-upload">{icon("plus",14)}</span><span>{move ||w.t("app.addScript")}</span></button>
                </div>
              </header>
              <div class="work-area">
               <Show when=move||page.get()=="community"><community::Panel w b_actions=community_actions b=browser query starred toggle=update_favorites/></Show>
               <Show when=move ||page.get()=="app-settings"><settings::Panel browser watched workspace=w dirty query/></Show>
               <Show when=move ||page.get()=="affinity-status"><health::Status w query health_result entries=health_entries/></Show>
               <Show when=move||page.get()=="docs"><docs::Panel w docs query/></Show>
               <Show when=move ||page.get()=="resources"><resources::Resources w query open/></Show>
               <Show when=move ||matches!(page.get(),"local"|"favorites"|"updates")><library::Library inspectors verify navigate community_favorites differences share updates request_run edited_file dirty file_changed watched query w saved starred pending update_favorites local files=filtered local_files inventory connected scanning connecting local_error favorite_count load=edit_library open refresh=refresh_tab busy/></Show>
               <Show when=move ||page.get()=="develop">
                <main class="main" id="main">
                 <div class="editor-workspace">
                  <div class="editor-library">
                    <button class="accent-btn compact" id="btn-new-script" on:click=new_file>{icon("plus",13)}{move ||w.t("editor.newScript")}</button>
                    <div id="editor-tools">
                      <button class="gh-btn compact" on:click=move |_|{local.set(!local.get_untracked());refresh_tab.run(local.get_untracked());}>{move ||if local.get(){w.t("nav.myScripts")}else{"Affinity".to_owned()}} " " {icon("chevronD",12)}</button>
                      <span>{move ||filtered.with(Vec::len)}</span>
                      <Show when=move ||local.get()>
                       <select class="view-select" aria-label=move||w.t("ui.sort") title=move||w.t("ui.sort")
                         on:change=move|ev|w.persist(|p|p.editor_sort=event_target_value(&ev))>
                         { [("name",""),("modified","local.modified"),("size","local.size")].into_iter().map(|(value,key)|view!{
                           <option value=value prop:selected=move||w.prefs.with(|p|p.editor_sort==value)>{move||if key.is_empty(){"A – Z".to_string()}else{w.t(key)}}</option>
                         }).collect_view() }
                       </select>
                      </Show>
                    </div>
                    <div id="dev-local">
                     <Show when=move ||filtered.with(Vec::is_empty)>
                       <div class="editor-list-status" role="status">{move ||{
                           if local.get() {
                               if scanning.get() { return w.t("common.loading"); }
                               if let Some(error) = local_error.get() { return error; }
                               if local_files.with(Vec::is_empty) { return w.t("local.empty"); }
                           } else {
                               if connecting.get() { return w.t("affinityStatus.checking"); }
                               if !connected.get() { return w.t("affinityStatus.offlineMyScripts"); }
                           }
                           w.t("local.noMatches")
                       }}</div>
                     </Show>
                     <For each=move ||filtered.get() key=|s|s.clone() children=move |script| {
                        let item=StoredValue::new(script);
                        let name=move||item.with_value(|s|s.file.clone());
                        let active=move||editor_selection.with(|current|item.with_value(|s|current.as_ref()==Some(&s.file)));
                        view!{<button class="file-choice" title=name class:selected=active aria-current=move||active().then_some("true") on:click=move |_|load.run(name())>
                          {move||{
                              let image=item.with_value(|s|updates.artwork.with(|index|index.get(s).map(|card|card.image.clone()).unwrap_or_default()));
                              view!{<library::Preview image size=16/>}
                          }}
                          {item.with_value(|s|s.info.name.clone())}
                        </button>}
                     }/>
                    </div>
                  </div>
                  <div class="editor-pane">
                    <div class="editor-screen">
                      <div class="editor-header">
                        <button class="gh-btn compact" id="ed-back" title=move ||w.t("nav.myScripts") on:click=move |_|navigate.run("local")>{icon("back",15)}</button>
                        <div class="editor-filename new"><span class="ed-dirty">{move ||if dirty.get(){"•"}else{""}}</span>
                          <input node_ref=name_input type="text" placeholder=move||format!("{}.js",w.t("rename.fileName")) aria-label=move||w.t("rename.fileName") prop:value=move ||filename.get() readonly=move ||busy.get() on:input=move |ev|{filename.set(event_target_value(&ev));}/>
                        </div>
                        <div class="editor-file-actions">
                        <Show when=move||edited_file.with(Option::is_some)>
                          <button class="gh-btn compact" id="ed-reload" title=move||w.t("editor.reloadTitle") disabled=move||busy.get() on:click=move |_|open_source(selected.get_untracked(),true)>{move||w.t("editor.reload")}</button>
                        </Show>
                        <button class="gh-btn compact" disabled=move ||busy.get() on:click=render>{move ||w.t("ui.preview")}</button>
                        <button class="gh-btn compact" id="ed-run" title=move||w.t("editor.runTitle") disabled=move ||busy.get()||code.with(String::is_empty) on:click=move |_|request_run.run(run::Target::Editor(filename.get_untracked(),code.get_untracked()))>{icon("play",13)}{move ||w.t("action.run")}</button>
                        <button class="accent-btn compact" id="ed-save" disabled=move ||busy.get()||filename.get().trim().is_empty() on:click=move |_|save()>
                          {move ||if edited_file.with(Option::is_some) && filename.get()==selected.get(){w.t("action.save")}else{w.t("community.saveCopy")}}
                        </button>
                        </div>
                      </div>
                      <div class="editor-host"><editor::Editor w code busy document_loaded name_input/></div>
                      {move ||preview.get().map(|src|view!{<img src=src alt="Active spread" style="object-fit:contain;max-height:30%;max-width:100%"/>})}
                      <pre style="white-space:pre-wrap;overflow:auto;max-height:160px">{editor_message}</pre>
                    </div>
                  </div>
                 </div>
                </main>
               </Show>
              </div>
              <footer class="statusbar"><button id="bridge-status" title=move ||status.with(|state|match state {
                BridgeStatus::Disconnected(error) => error.clone(),
                _ => w.t("nav.affinityStatus"),
              }) on:click=move |_|navigate.run("affinity-status") data-connected=move ||connected.get().to_string()>{move ||status.with(|state|state.label(w))}</button><button id="brand-version" title=move||w.t("release.check") disabled=move||checking.get() on:click=move |_|check_release(true)>
                <span aria-live="polite">{move||match feedback.get(){""=>String::new(),key=>format!("{} · ",w.t(key))}}</span>
                "v" {env!("CARGO_PKG_VERSION")}{move||checking.get().then_some(" …")}
              </button></footer>
            </div>
          </div>
          {move||browser.detail.get().map(|entry|view!{<community::Detail w b=browser actions=community_actions entry starred toggle=update_favorites/>})}
          {move||share.get().map(|source|view!{<share::Dialog source w busy share/>})}
          <updates::Dialog w updates actions=community_actions inventory/>
          <import::Dialog w import busy edit refresh=refresh_tab dirty/>
          {move ||target.get().map(|target|view!{<run::Dialog w target busy close=close_run editor_output=output editor_preview=preview/>})}
        </div>
    }
}

// Dialog actions can all be disabled while a script is read or updated.
// Keep Escape routed to the dialog even when the focused action disappears.
fn dialog_focus(busy: RwSignal<bool>) -> NodeRef<leptos::html::Div> {
    let dialog = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        busy.track();
        if let Some(node) = dialog.get() {
            let _ = node.focus();
        }
    });
    dialog
}

// WebKit can deliver the first or last IME key outside composition events.
// Leave that key to the input method, including Enter and Escape.
fn ime_key(event: &leptos::ev::KeyboardEvent) -> bool {
    event.is_composing() || event.key_code() == 229
}

fn main() {
    leptos::mount::mount_to_body(App);
}
