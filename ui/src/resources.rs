use crate::{icons::icon, settings::Workspace};
use leptos::prelude::*;

struct Link {
    title: &'static str,
    description: &'static str,
    domain: &'static str,
    theme: &'static str,
    image: Option<&'static str>,
}
const LINKS: [Link; 4] = [
    Link {
        title: "nav.officialAffinitySdk",
        description: "resources.officialDescription",
        domain: "sdk.affinity.studio",
        theme: "official",
        image: None,
    },
    Link {
        title: "nav.codexAffinityMcp",
        description: "resources.mcpDescription",
        domain: "github.com/Stolgeth/mcp.af",
        theme: "mcp",
        image: Some("assets/resource-mcp-wordmark.svg"),
    },
    Link {
        title: "resources.setupGuideTitle",
        description: "resources.setupGuideDescription",
        domain: "bolloplayer.github.io",
        theme: "guide",
        image: Some("assets/resource-affinity-mcp-guide.jpg"),
    },
    Link {
        title: "app.title",
        description: "ui.project",
        domain: "github.com",
        theme: "manager",
        image: Some("assets/icon.png"),
    },
];

#[component]
pub fn Resources(
    w: Workspace,
    query: RwSignal<String>,
    open: Callback<&'static str>,
) -> impl IntoView {
    view! {
        <main class="main" id="main">
        <div class="screen">
            <p class="subhead">{move ||w.t("resources.subtitle")}</p>
            <div class="resource-sections">
             {[("official","resources.officialSection"),("community","resources.communitySection")].into_iter().map(|(section,key)|{
                 let group=move || LINKS.iter().filter(|item|{
                     let q=query.get().trim().to_lowercase();
                     (section=="official")== (item.theme=="official") &&
                     [w.t(item.title),w.t(item.description),item.domain.to_owned()].iter().any(|text|text.to_lowercase().contains(&q))
                 }).collect::<Vec<_>>();
                 view!{
                     <section class="resource-section" hidden=move ||group().is_empty()>
                     <h2>{move ||w.t(key)}</h2>
                     <div class="resource-grid">
                      {move ||group().into_iter().map(|link|view!{
                        <button class="resource-card" on:click=move |_|open.run(link.theme)>
                         <span class=format!("resource-preview resource-preview-{}{}",link.theme,if link.image.is_some(){" resource-preview-image"}else{""})>
                          {match link.image {
                              Some(image)=>view!{<img class="resource-preview-photo" src=image alt="" loading="lazy"/>}.into_any(),
                              None=>view!{<span class="resource-preview-icon">{icon("book",32)}</span><span class="resource-preview-mark">"SDK"</span>}.into_any()
                          }}
                         </span>
                         <span class="resource-card-content">
                          <strong class="resource-card-title">{w.t(link.title)}</strong>
                          <span class="resource-card-description">{w.t(link.description)}</span>
                          <span class="resource-card-footer">
                           <span class="resource-card-domain">{link.domain}</span>
                           <span class="resource-card-action">{w.t("resources.openLink")}<span class="resource-card-external">{icon("external",12)}</span></span>
                          </span>
                         </span>
                        </button>
                      }).collect_view()}
                     </div>
                     </section>
                 }
             }).collect_view()}
            </div>
        </div></main>
    }
}
