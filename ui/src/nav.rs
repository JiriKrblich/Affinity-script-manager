use crate::{icons::icon, settings::Workspace};
use leptos::prelude::*;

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
                        disabled=!supported aria-current=move ||active().then_some("page") on:click=move |_|navigate.run(id)>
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
