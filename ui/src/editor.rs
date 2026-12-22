use leptos::{html, prelude::*};

#[component]
pub fn Editor(
    prefs: RwSignal<asm_core::preferences::Preferences>,
    code: RwSignal<String>,
    dirty: RwSignal<bool>,
    busy: RwSignal<bool>,
) -> impl IntoView {
    let backdrop = NodeRef::<html::Pre>::new();
    let input = NodeRef::<html::Textarea>::new();
    let sync = move || {
        if let (Some(a), Some(b)) = (input.get_untracked(), backdrop.get_untracked()) {
            b.set_scroll_top(a.scroll_top());
            b.set_scroll_left(a.scroll_left());
        }
    };
    let paint = move || {
        code.with(|source| {
            let mut last = 0;
            let mut pieces = Vec::new();
            for (a, b, style) in asm_core::highlight::spans(source) {
                if last < a {
                    pieces.push(source[last..a].to_string().into_any());
                }
                pieces.push(view! {<span class=style>{source[a..b].to_string()}</span>}.into_any());
                last = b;
            }
            pieces.push(format!("{}\n", &source[last..]).into_any());
            request_animation_frame(sync);
            pieces
        })
    };
    let update = move || {
        if let Some(area) = input.get_untracked() {
            code.set(area.value());
            dirty.set(true);
        }
    };
    let key = move |ev: leptos::ev::KeyboardEvent| {
        if ev.key() == "Tab"
            && !ev.shift_key()
            && !ev.is_composing()
            && !ev.meta_key()
            && !ev.ctrl_key()
            && !ev.alt_key()
            && let Some(area) = input.get_untracked()
        {
            ev.prevent_default();
            let indent = prefs.with_untracked(|p| {
                if p.tabs {
                    "\t".to_owned()
                } else {
                    " ".repeat(p.tab_size.into())
                }
            });
            if let (Ok(Some(a)), Ok(Some(b))) = (area.selection_start(), area.selection_end())
                && area
                    .set_range_text_with_start_and_end_and_mode(&indent, a, b, "end")
                    .is_ok()
            {
                update();
            }
        }
    };
    view! {
        <div class="rust-editor" class:no-wrap=move ||prefs.with(|p|!p.wrap)
            style=move ||prefs.with(|p|format!("--code-size:{}px;--tab-size:{}",p.size,p.tab_size))>
            <pre node_ref=backdrop aria-hidden="true">{paint}</pre>
            <textarea node_ref=input aria-label="JavaScript" spellcheck="false" autocomplete="off"
                disabled=move ||busy.get() prop:value=move ||code.get()
                on:input=move |_|update() on:keydown=key on:scroll=move |_|sync()></textarea>
        </div>
    }
}
