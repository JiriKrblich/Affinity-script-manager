use super::*;
use leptos::leptos_dom::helpers::set_interval_with_handle;

#[component]
pub fn Featured(
    w: Workspace,
    b: Browser,
    actions: Actions,
    query: RwSignal<String>,
) -> impl IntoView {
    let picks = Memo::new(move |_| {
        if !w.prefs.with(|p| p.featured)
            || !query.with(|q| q.trim().is_empty())
            || !b
                .filters
                .with(|f| f.category.is_empty() && f.state.is_empty() && !f.ranks_downloads())
        {
            return vec![];
        }
        b.catalog.with(|c| {
            c.entries
                .iter()
                .filter(|e| e.featured)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    view! {{move||{
    let entries=picks.get();
    (!entries.is_empty()).then(||view!{<Rail w b actions entries/>})
    }}}
}

#[component]
fn Rail(w: Workspace, b: Browser, actions: Actions, entries: Vec<Entry>) -> impl IntoView {
    let n = entries.len();
    let position = RwSignal::new(0usize);
    let track = NodeRef::<leptos::html::Div>::new();
    let rail = NodeRef::<leptos::html::Section>::new();
    let go = move |i: usize| {
        if let Some(node) = track.get_untracked() {
            node.set_scroll_left((i % n) as i32 * node.client_width());
            position.set(i % n);
        }
    };
    let reduced_motion = window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten();
    if n > 1
        && let Ok(timer) = set_interval_with_handle(
            move || {
                // Leaving with the pointer must not override a keyboard pause, or vice versa.
                if !document().hidden()
                    && document().has_focus().unwrap_or(false)
                    && !reduced_motion.as_ref().is_some_and(|media| media.matches())
                    && rail
                        .get_untracked()
                        .is_some_and(|node| !node.matches(":hover, :focus-within").unwrap_or(true))
                    && !actions.busy.get_untracked()
                    && b.detail.with_untracked(Option::is_none)
                    && actions.updates.selection.with_untracked(Vec::is_empty)
                {
                    go(position.get_untracked() + 1);
                }
            },
            std::time::Duration::from_secs(6),
        )
    {
        on_cleanup(move || timer.clear())
    }
    view! {
    <section class="community-carousel" id="c-featured" node_ref=rail>
    <div class="cc-viewport">
    <div class="cc-track" id="c-featured-track" node_ref=track on:scroll=move|_|{
    if let Some(node)=track.get_untracked(){
    let width=node.client_width();
    if width>0{position.set(((node.scroll_left()+width/2)/width).clamp(0,n as i32-1) as usize);}
    }
    }>
    {entries.into_iter().map(|e|{
    let item=StoredValue::new(e.clone());
    let broken=RwSignal::new(false);
    let has_image=e.image.starts_with("https://raw.githubusercontent.com/");

    let state=actions.availability(item);
    view!{
    <div class="cc-slide" on:click=move|_|b.detail.set(Some(item.get_value()))>
    <div class="cc-media">
    <Show when=move||has_image&&!broken.get() fallback=move||view!{<div class="cc-media-ph">{move||w.t(if has_image{"community.previewUnavailable"}else{"community.noPreview"})}</div>}>
    <img src=e.image.clone() referrerpolicy="no-referrer" alt="" on:error=move|_|broken.set(true)/>
    </Show>
    </div>
    <div class="cc-body">
    <div class="cc-eyebrow">{move||w.t("community.featured")}</div>
    <h3>{e.name}</h3>
    <div class="cc-author">{move||w.t("community.by").replace("{author}",&e.author)}</div>
    <p class="cc-desc">{e.description}</p>
    <div class="cc-actions">
    <InstallControls w state busy=actions.busy class="accent-btn compact cc-install" start=Callback::new(move|action|item.with_value(|entry|actions.start(w,b,entry,action)))/>
    <button class="gh-btn compact cc-details">{move||w.t("community.details")}</button>
    </div></div></div>
    }
    }).collect_view()}
    </div>
    <button class="cc-arrow cc-prev" hidden={n<2} title=move||w.t("community.previous") on:click=move|_|go(position.get_untracked()+n-1)>{icon("chevronL",18)}</button>
    <button class="cc-arrow cc-next" hidden={n<2} title=move||w.t("community.next") on:click=move|_|go(position.get_untracked()+1)>{icon("chevronR",18)}</button>
    </div>
    <div class="cc-dots" hidden={n<2}>{(0..n).map(|i|view!{<button class="cc-dot" class:active=move||position.get()==i aria-current=move||(position.get()==i).to_string() title=move||format!("{} {}",w.t("community.featured"),i+1) on:click=move|_|go(i)></button>}).collect_view()}</div>
    </section>
    }
}
