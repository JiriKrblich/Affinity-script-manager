use crate::{icons::icon, settings::Workspace};
use leptos::prelude::*;

pub fn pill() -> impl IntoView {
    view! {
        <span class="tab-pill" aria-hidden="true" on:animationend=move |ev| {
            let _ = event_target::<web_sys::Element>(&ev).remove_attribute("style");
        }></span>
    }
}

// Read the moving indicator before changing selection so rapid clicks
// continue from the current frame. The destination stays in normal layout.
pub fn slide(event: &web_sys::MouseEvent) {
    use wasm_bindgen::JsCast;
    if window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
    {
        return;
    }
    let Some(button) = event
        .target()
        .and_then(|event| event.dyn_into::<web_sys::Element>().ok())
        .and_then(|target| target.closest("button").ok().flatten())
    else {
        return;
    };
    let Ok(Some(group)) =
        button.closest("#nav, .library-tabs, .settings-categories, .view-buttons")
    else {
        return;
    };
    let Ok(Some(next)) = button.query_selector(".tab-pill") else {
        return;
    };
    let Ok(Some(current)) = group.query_selector(":is(.active, [aria-pressed=true]) > .tab-pill")
    else {
        return;
    };
    if current == next {
        return;
    }
    let from = current.get_bounding_client_rect();
    let to = button.get_bounding_client_rect();
    // Interrupted animations do not emit animationend.
    let _ = current.remove_attribute("style");
    if from.width() > 0.0 && to.width() > 0.0 {
        let _ = next.set_attribute(
            "style",
            &format!(
                "--from-x:{}px;--from-y:{}px;--from-w:{}px;--from-h:{}px",
                from.x() - to.x(),
                from.y() - to.y(),
                from.width(),
                from.height()
            ),
        );
    }
}

type Item = (&'static str, &'static str, &'static str);
const LIBRARY: &str = "nav.library";
const SECTIONS: &[(&str, &[Item])] = &[
    (
        LIBRARY,
        &[
            ("local", "nav.myScripts", "folder"),
            ("favorites", "community.favorites", "star"),
            ("updates", "ui.updates", "update"),
        ],
    ),
    ("nav.discover", &[("community", "nav.community", "compass")]),
    ("nav.development", &[("develop", "nav.codeEditor", "code")]),
    (
        "nav.support",
        &[
            ("affinity-status", "nav.affinityStatus", "plug"),
            ("docs", "nav.documentation", "book"),
            ("resources", "nav.resources", "link"),
            ("issues", "nav.issues", "issues"),
        ],
    ),
    (
        "nav.preferences",
        &[("app-settings", "nav.appSettings", "gear")],
    ),
];

pub fn title(page: &str) -> &'static str {
    SECTIONS
        .iter()
        .flat_map(|(_, items)| items.iter())
        .find(|i| i.0 == page)
        .map_or("nav.myScripts", |item| item.1)
}

#[component]
pub fn Sidebar(
    w: Workspace,
    is_mac: bool,
    page: RwSignal<&'static str>,
    navigate: Callback<&'static str>,
    count: Memo<usize>,
    favorite_count: Memo<usize>,
    updates: crate::updates::Updates,
) -> impl IntoView {
    let collapsed = move || w.prefs.with(|v| v.collapsed);
    view! {
        <aside class="sidebar" class:collapsed=collapsed>
          <div class="brand-lockup" class:library-header=!is_mac data-tauri-drag-region=is_mac.then_some("")>
             {(!is_mac).then(||view!{<div class="eyebrow nav-section-label">{move ||w.t(LIBRARY)}</div>})}
             <button class="icon-btn btn-sidebar-toggle" id="btn-sidebar-toggle" aria-label=move||w.t("ui.toggleSidebar") aria-controls="nav" aria-expanded=move||(!collapsed()).to_string()
                on:click=move |_|w.persist(|p|p.collapsed = !p.collapsed)>{icon("chevronL",14)}</button>
          </div>
          <nav class="nav" id="nav">
            {SECTIONS.iter().map(|&(label,items)|view!{
              <div class="nav-section">
                {(is_mac || label != LIBRARY).then(||view!{<div class="eyebrow nav-section-label">{move ||w.t(label)}</div>})}
                {items.iter().map(|&(id,name,glyph)|{
                    let active=move ||page.get()==id;
                    let supported=matches!(id,"docs"|"updates"|"community"|"favorites"|"local"|"develop"|"affinity-status"|"resources"|"issues"|"app-settings");
                    view!{
                      <button class="nav-item" class:active=active data-nav=id data-label=move ||w.t(name) aria-label=move ||collapsed().then(||w.t(name))
                        disabled=!supported aria-current=move ||active().then_some("page") on:click=move |ev|{if id!="issues"{slide(&ev);}navigate.run(id)}>
                        {crate::nav::pill()}
                        {icon(glyph,14)}
                        <span class="label">{move ||w.t(name)}</span>
                        {move ||(id=="updates"&&!updates.unavailable()&&updates.plan.with(|p|p.count()>0)).then(||view!{<span class="count">{move||updates.plan.with(|p|p.count())}</span>})}
                        {move ||(id=="favorites" && favorite_count.get()>0).then(||view!{<span class="count">{favorite_count}</span>})}
                        {move ||(id=="local" && count.get()>0).then(||view!{<span class="count">{count}</span>})}
                        {(id=="issues").then(||view!{<span class="nav-ext-ico">{icon("external",11)}</span>})}
                      </button>
                    }
                }).collect_view()}
              </div>
            }).collect_view()}
          </nav>
        </aside>
    }
}
