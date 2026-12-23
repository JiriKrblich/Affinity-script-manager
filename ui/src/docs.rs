use crate::{call, settings::Workspace};
use asm_core::docs::Hit;
use leptos::{leptos_dom::helpers::set_interval_with_handle, prelude::*};
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

fn cancel(scope: &'static str, ticket: u32) {
    spawn_local(async move {
        let _ = call::<()>("docs_cancel", json!({"scope":scope,"ticket":ticket})).await;
    });
}

#[derive(Default, Clone, Copy)]
pub struct Docs {
    request: RwSignal<String>,
    reader: RwSignal<Option<String>>,
    html: RwSignal<String>,
    message: RwSignal<String>,
    offline: RwSignal<Option<String>>,
    reader_version: RwSignal<Option<String>>,
    working: RwSignal<bool>,
    generation: RwSignal<u32>,
    ticket: RwSignal<Option<u32>>,
}
impl Docs {
    fn invalidate(self) -> u32 {
        let generation = self.generation.get_untracked().wrapping_add(1);
        self.generation.set(generation);
        if let Some(ticket) = self.ticket.get_untracked() {
            self.ticket.set(None);
            cancel("content", ticket);
        }
        self.working.set(false);
        generation
    }
    async fn begin(self, generation: u32) -> Option<u32> {
        if self.generation.try_get_untracked() != Some(generation) {
            return None;
        }
        let result = call::<u32>("docs_begin", json!({"scope":"content"})).await;
        if self.generation.try_get_untracked() != Some(generation) {
            return None;
        }
        match result {
            Ok(ticket) => {
                self.ticket.set(Some(ticket));
                Some(ticket)
            }
            Err(error) => {
                self.working.set(false);
                self.message.set(error);
                None
            }
        }
    }
    fn finish(self, generation: u32) -> bool {
        if self.generation.try_get_untracked() != Some(generation) {
            return false;
        }
        self.ticket.set(None);
        self.working.set(false);
        true
    }
    fn back(self) {
        self.invalidate();
        self.reader.set(None);
        self.reader_version.set(None);
        self.html.set(String::new());
        self.message.set(String::new());
    }

    fn cached_version(self, index: RwSignal<Option<String>>) -> Option<String> {
        if self.reader.with(Option::is_some) {
            self.reader_version.get()
        } else if self.request.with(String::is_empty) && self.message.with(String::is_empty) {
            index.get()
        } else {
            self.offline.get()
        }
    }

    pub fn submit(self, query: String) {
        if self.working.get_untracked() {
            return;
        }
        self.back();
        self.offline.set(None);
        self.request.set(query.trim().to_owned());
    }
    pub fn reset(self) {
        self.back();
        self.request.set(String::new());
        self.offline.set(None);
    }
    fn read(self, title: String, w: Workspace) {
        let generation = self.invalidate();
        self.reader_version.set(None);
        self.reader.set(Some(title.clone()));
        self.html.set(String::new());
        self.message.set(untrack(|| w.t("docs.loadingTopic")));
        spawn_local(async move {
            let Some(ticket) = self.begin(generation).await else {
                return;
            };
            let answer = call::<(String, Option<String>)>(
                "docs_read",
                json!({"title":title,"ticket":ticket}),
            )
            .await;
            if !self.finish(generation) || self.reader.get_untracked().as_ref() != Some(&title) {
                return;
            }
            match answer {
                Ok((html, cache)) => {
                    self.html.set(html);
                    self.reader_version.set(cache);
                    self.message.set(String::new())
                }
                Err(err) => self.message.set(err),
            }
        });
    }
    fn export(self, w: Workspace) {
        if self.working.get_untracked() {
            return;
        }
        let generation = self.invalidate();
        self.working.set(true);
        self.message.set(untrack(|| w.t("docs.exporting")));
        spawn_local(async move {
            let Some(ticket) = self.begin(generation).await else {
                return;
            };
            let reply =
                call::<Option<(String, bool)>>("docs_export", json!({"ticket":ticket})).await;
            if !self.finish(generation) {
                return;
            }
            match reply {
                Ok(Some((version, cached))) => {
                    self.message.set(untrack(|| {
                        w.t("docs.exported").replace("{version}", &version)
                    }));
                    self.offline.set(cached.then_some(version));
                }
                Ok(None) => self.message.set(String::new()),
                Err(err) => self.message.set(err),
            }
        });
    }
}

#[component]
pub fn Panel(w: Workspace, docs: Docs, query: RwSignal<String>) -> impl IntoView {
    on_cleanup(move || docs.reset());
    let topics = RwSignal::new(Vec::<String>::new());
    let hits = RwSignal::new(Vec::<Hit>::new());
    let loading = RwSignal::new(true);
    let error = RwSignal::new(String::new());
    let progress = RwSignal::new((0usize, 0usize));
    let main = NodeRef::<leptos::html::Main>::new();
    // A version refresh can overtake the initial topic list.
    let latest = RwSignal::new(0u64);
    let active = RwSignal::new(None::<u32>);
    let index_version = RwSignal::new(None::<String>);
    on_cleanup(move || {
        if let Some(ticket) = active.try_get_untracked().flatten() {
            cancel("index", ticket);
        }
    });
    let reload = Callback::new(move |()| {
        let request = latest.get_untracked().wrapping_add(1);
        latest.set(request);
        loading.set(true);
        error.set(String::new());
        spawn_local(async move {
            if latest.try_get_untracked() != Some(request) {
                return;
            }
            let ticket = call::<u32>("docs_begin", json!({"scope":"index"})).await;
            if latest.try_get_untracked() != Some(request) {
                return;
            }
            let answer = match ticket {
                Ok(ticket) => {
                    active.set(Some(ticket));
                    call::<(Vec<String>, Option<String>)>("docs_list", json!({"ticket":ticket}))
                        .await
                }
                Err(e) => Err(e),
            };
            if latest.try_get_untracked() != Some(request) {
                return;
            }
            active.set(None);
            match answer {
                Ok((list, version)) => {
                    topics.set(list);
                    index_version.set(version);
                }
                Err(e) => error.set(e),
            }
            loading.set(false);
        });
    });
    reload.run(());
    Effect::new(move |_| {
        let _ = docs.reader.get();
        if let Some(el) = main.get() {
            el.set_scroll_top(0);
        }
    });
    Effect::new(move |_| {
        if !docs.working.get() {
            progress.set((0, 0));
            return;
        }
        // This signal is owned by the current effect run. A response from a
        // previous search must not restore its progress after cleanup.
        let pending = RwSignal::new(false);
        if let Ok(timer) = set_interval_with_handle(
            move || {
                if pending.try_get_untracked() != Some(false) {
                    return;
                }
                pending.set(true);
                spawn_local(async move {
                    let result = call("docs_progress", json!({})).await;
                    if pending.is_disposed() {
                        return;
                    }
                    pending.set(false);
                    if let Ok(value) = result {
                        progress.try_set(value);
                    }
                });
            },
            std::time::Duration::from_millis(300),
        ) {
            on_cleanup(move || timer.clear())
        }
    });
    Effect::new(move |_| {
        let q = docs.request.get();
        hits.set(vec![]);
        if q.is_empty() {
            return;
        }
        let generation = docs.invalidate();
        docs.working.set(true);
        docs.message.set(untrack(|| w.t("docs.searching")));
        spawn_local(async move {
            let Some(ticket) = docs.begin(generation).await else {
                return;
            };
            let result = call::<(Vec<Hit>, Option<String>)>(
                "docs_search",
                json!({"query":q,"ticket":ticket}),
            )
            .await;
            if !docs.finish(generation) || hits.is_disposed() {
                return;
            }
            if docs.request.get_untracked() != q {
                docs.message.set(String::new());
                return;
            }
            match result {
                Ok((rows, version)) => {
                    docs.offline.set(version);
                    docs.message.set(if rows.is_empty() {
                        untrack(|| w.t("docs.noResults").replace("{query}", &q))
                    } else {
                        String::new()
                    });
                    hits.set(rows);
                }
                Err(e) => docs.message.set(e),
            }
        });
    });
    view! {
       <main class="main" id="main" node_ref=main>
       <div class="screen">
       <Show when=move||docs.reader.with(Option::is_none)>
       <div class="docs-header">
       <p class="subhead" id="docs-sub">{move||if loading.get(){w.t("docs.subtitleLoading")}else{w.t("docs.topicCount").replace("{count}",&topics.with(Vec::len).to_string())}}</p>
       <div class="docs-header-actions">
       <button class="gh-btn compact" disabled=docs.working on:click=move|_|docs.export(w)>{move||w.t("docs.exportMarkdown")}</button>
       <Show when=move||docs.working.get()&&progress.get().1!=0>
       <div class="docs-export-progress"><progress class="docs-progress" max=move||progress.get().1 value=move||progress.get().0></progress>
       {move||w.t("docs.exportProgress").replace("{done}",&progress.get().0.to_string()).replace("{total}",&progress.get().1.to_string())}
       </div></Show></div></div>
       </Show>
       <div hidden=move||docs.reader.with(Option::is_some)><crate::api::Monitor w reload/></div>
       <div class="subhead" role="status">{docs.message}</div>
       {move||docs.cached_version(index_version).map(|version|view!{<p class="subhead">{w.t("docs.cachedVersion").replace("{version}",&version)}</p>})}
       <Show when=move||docs.reader.with(Option::is_some) fallback=move||view!{
       <Show when=move||!docs.request.with(String::is_empty)>
       <div class="doc-reader" id="docs-search-result">
       <button class="gh-btn compact" on:click=move|_|{query.set(String::new());docs.reset()}>{move||w.t("docs.clearSearch")}</button>
       {move||hits.get().into_iter().map(|hit|{
       let label=format!("{}:{}",hit.title,hit.line);
       view!{<button class="doc-search-hit" disabled=docs.working on:click=move|_|docs.read(hit.title.clone(),w)><strong>{label}</strong><span>{hit.snippet}</span></button>}
       }).collect_view()}</div></Show>
       <div id="docs-body">{error}
       <Show when=move||loading.get()><div class="ghost-list">{(0..5).map(|_|view!{<div class="ghost-row"><i class="sk"></i><div><i class="sk"></i><i class="sk"></i></div><i class="sk"></i></div>}).collect_view()}</div></Show>
       <div class="docs-grid">{move||topics.get().into_iter().enumerate().map(|(i,title)|{
       let label=title.clone();
    let heading=title.clone();
       view!{<div class="doc-card" role="button" tabindex="0" on:click=move|_|docs.read(title.clone(),w) on:keydown=move|ev|if ev.key()=="Enter"&&!crate::ime_key(&ev){docs.read(label.clone(),w)}>
       <div class="meta"><span>{format!("{:02}",i+1)}</span><span>"SDK"</span></div>
       <h3>{heading}</h3><div class="read">{move||w.t("docs.read")}</div></div>}
       }).collect_view()}</div></div>
       }>
       <div class="doc-reader">
       <button class="gh-btn compact" on:click=move|_|docs.back()>{move||w.t("docs.back")}</button>
       <h1>{move||docs.reader.get().unwrap_or_default()}</h1>
       // Only HTML rendered from filtered Markdown events by asm_core::docs::render.
       <div inner_html=docs.html></div>
       </div>
       </Show>
       </div></main>
       }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_restores_search_or_index_version_and_rejects_late_article() {
        let owner = Owner::new();
        owner.with(|| {
            untrack(|| {
                let docs = Docs::default();
                let index = RwSignal::new(Some("3.1".to_owned()));
                docs.request.set("nodes".into());
                docs.offline.set(Some("3.2".into()));
                docs.reader.set(Some("nodes.js".into()));
                docs.reader_version.set(Some("3.3".into()));
                let generation = docs.generation.get_untracked();
                assert_eq!(docs.cached_version(index).as_deref(), Some("3.3"));
                docs.back();
                assert!(!docs.finish(generation));
                assert_eq!(docs.cached_version(index).as_deref(), Some("3.2"));
                docs.reset();
                assert_eq!(docs.cached_version(index).as_deref(), Some("3.1"));
            })
        });
    }
}
