use crate::{icons::icon, settings::Workspace};
use asm_core::editor::{find, indent, newline, selected, selection, toggle_comment};
use leptos::{html, prelude::*};

#[component]
pub fn Editor(
    w: Workspace,
    code: RwSignal<String>,
    busy: RwSignal<bool>,
    document_loaded: Trigger,
    name_input: NodeRef<html::Input>,
) -> impl IntoView {
    let prefs = w.prefs;
    let backdrop = NodeRef::<html::Pre>::new();
    let input = NodeRef::<html::Textarea>::new();
    let search = NodeRef::<html::Input>::new();
    let composing = RwSignal::new(false);
    let visible = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let position = RwSignal::new(0usize);
    // Browsers normalize textarea line breaks even when the file uses CRLF.
    let source = Memo::new(move |_| code.with(|s| asm_core::editor::normalize(s)));
    // Setting textarea.value after a browser edit clears WebKit's undo stack.
    // Only assign a different value when the buffer was replaced externally.
    Effect::new(move |_| {
        if let Some(area) = input.get() {
            source.with(|text| {
                if area.value() != *text {
                    area.set_value(text);
                }
            });
        }
    });
    // A replacement may have identical text. Reset only on open, never on edits or save.
    Effect::new(move |_| {
        document_loaded.track();
        visible.set(false);
        position.set(0);
        query.set(String::new());
        if let (Some(area), Some(name)) = (input.get(), name_input.get()) {
            let _ = area.set_attribute("autocorrect", "off");
            let _ = area.set_attribute("autocapitalize", "off");
            request_animation_frame(move || {
                if !area.is_connected() || area.read_only() {
                    return;
                }
                let _ = area.set_selection_range(0, 0);
                area.set_scroll_top(0);
                area.set_scroll_left(0);
                if name.value().is_empty() {
                    let _ = name.focus();
                } else {
                    let _ = area.focus();
                }
            });
        }
    });
    let hits = Memo::new(move |_| {
        if visible.get() {
            query.with(|q| source.with(|s| find(s, q)))
        } else {
            vec![]
        }
    });
    let current = Memo::new(move |_| {
        hits.with(|v| {
            v.get(position.get().min(v.len().saturating_sub(1)))
                .cloned()
        })
    });
    let step = move |back: bool| {
        let n = hits.with_untracked(Vec::len);
        if n > 0 {
            position.update(|i| *i = ((*i).min(n - 1) + if back { n - 1 } else { 1 }) % n);
        }
    };
    let close = move || {
        if let Some(area) = input.get_untracked() {
            let _ = area.focus();
            if let Some(hit) = current.get_untracked() {
                let (a, b) = source.with_untracked(|s| selection(s, hit));
                let _ = area.set_selection_range(a, b);
            }
        }
        visible.set(false);
    };
    let sync = move || {
        if let (Some(a), Some(b)) = (input.get_untracked(), backdrop.get_untracked()) {
            b.set_scroll_top(a.scroll_top());
            b.set_scroll_left(a.scroll_left());
        }
    };
    // Search navigation changes the marked range, not the lexical tokens.
    let tokens = Memo::new(move |_| source.with(|text| asm_core::highlight::spans(text)));
    // Multiple edits within a frame only need one scroll adjustment. This
    // flag belongs to the mounted editor, so a queued frame also becomes
    // inert as soon as the user switches pages.
    let queued = StoredValue::new(false);
    let schedule_scroll = move || {
        if queued.get_value() {
            return;
        }
        queued.set_value(true);
        request_animation_frame(move || {
            if queued.try_get_value() != Some(true) {
                return;
            }
            queued.set_value(false);
            if current.with_untracked(Option::is_some)
                && let (Some(area), Some(pre)) = (input.get_untracked(), backdrop.get_untracked())
                && let Ok(Some(mark)) = pre.query_selector(".code-hit")
                && let Some(node) = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(&mark)
            {
                area.set_scroll_top(node.offset_top() - area.client_height() / 2);
                area.set_scroll_left(node.offset_left() - area.client_width() / 2);
            }
            sync();
        });
    };
    let paint = move || {
        // Let the native textarea display the IME's provisional text and underline.
        if composing.get() {
            return Vec::new();
        }
        let hit = current.get();
        source.with(|text| {
            let mut pieces = Vec::new();
            let mut push=|a:usize,b:usize,style:&'static str|{
                if a>=b{return;}
                if let Some(range)=&hit && a<range.end && b>range.start {
                    let start=a.max(range.start);
                    let end=b.min(range.end);
                    pieces.push(view!{<span class=style>{text[a..start].to_owned()}<span class="code-hit">{text[start..end].to_owned()}</span>{text[end..b].to_owned()}</span>}.into_any());
                }else if style.is_empty(){ pieces.push(text[a..b].to_owned().into_any()); }
                else{ pieces.push(view!{<span class=style>{text[a..b].to_owned()}</span>}.into_any()); }
            };
            let mut last = 0;
            tokens.with(|ranges| for &(a, b, style) in ranges {
                push(last,a,"");
                push(a,b,style);
                last = b;
            });
            push(last,text.len(),"");
            pieces.push("\n".into_any());
            schedule_scroll();
            pieces
        })
    };
    let update = move || {
        if let Some(area) = input.get_untracked() {
            let text = area.value();
            // Some platforms emit a final input after compositionend.
            if code.with_untracked(|current| *current != text) {
                code.set(text);
            }
        }
    };
    let key = move |ev: leptos::ev::KeyboardEvent| {
        if crate::ime_key(&ev) || composing.get_untracked() {
            ev.stop_propagation();
            return;
        }
        if (ev.meta_key() || ev.ctrl_key()) && ev.key().eq_ignore_ascii_case("f") {
            ev.prevent_default();
            if let Some(area) = input.get_untracked()
                && let (Ok(Some(a)), Ok(Some(b))) = (area.selection_start(), area.selection_end())
                && b > a
                && b - a <= 512
            {
                source.with_untracked(|s| {
                    if let Some(value) = selected(s, a, b)
                        && !value.contains('\n')
                    {
                        query.set(value.into());
                    }
                });
            }
            visible.set(true);
            position.set(0);
            request_animation_frame(move || {
                if visible.try_get_untracked() == Some(true)
                    && let Some(field) = search.get_untracked()
                {
                    let _ = field.focus();
                    field.select();
                }
            });
            return;
        }
        if visible.get_untracked() && ev.key() == "Escape" {
            ev.prevent_default();
            close();
            return;
        }
        // Native readonly prevents typing but not programmatic range edits.
        if busy.get_untracked() {
            return;
        }
        let command = ev.meta_key() || ev.ctrl_key();
        let comment = command && (ev.key() == "/" || ev.code() == "Slash");
        let plain_edit =
            !command && (ev.key() == "Tab" || (ev.key() == "Enter" && !ev.shift_key()));
        if (comment || plain_edit)
            && !ev.alt_key()
            && let Some(area) = input.get_untracked()
            && let (Ok(Some(a)), Ok(Some(b))) = (area.selection_start(), area.selection_end())
        {
            let width = prefs.with_untracked(|p| usize::from(p.tab_size));
            let unit = if prefs.with_untracked(|p| p.tabs) {
                "\t".to_owned()
            } else {
                " ".repeat(width)
            };
            let source = area.value();
            let edit = if comment {
                ev.prevent_default();
                toggle_comment(&source, a, b)
            } else if ev.key() == "Enter" {
                newline(&source, a, b, &unit)
            } else {
                indent(&source, a, b, &unit, width, ev.shift_key())
            };
            if let Some(edit) = edit {
                use wasm_bindgen::JsCast;
                ev.prevent_default();
                if area.set_selection_range(edit.start, edit.end).is_err() {
                    return;
                }
                // Native editing commands preserve the WebView undo history.
                let applied = document()
                    .dyn_ref::<web_sys::HtmlDocument>()
                    .is_some_and(|doc| {
                        if edit.replacement.is_empty() {
                            doc.exec_command("delete")
                        } else {
                            doc.exec_command_with_show_ui_and_value(
                                "insertText",
                                false,
                                &edit.replacement,
                            )
                        }
                        .unwrap_or(false)
                    });
                if applied
                    || area
                        .set_range_text_with_start_and_end_and_mode(
                            &edit.replacement,
                            edit.start,
                            edit.end,
                            "end",
                        )
                        .is_ok()
                {
                    let _ = area.set_selection_range(edit.selection.0, edit.selection.1);
                    update();
                } else {
                    let _ = area.set_selection_range(a, b);
                }
            }
        }
    };
    view! {
        <div class="code-surface">
        <div class="code-find" hidden=move||!visible.get()>
            {icon("search",14)}
            <input node_ref=search placeholder=move||w.t("editor.find") aria-label=move||w.t("editor.find") prop:value=move||query.get()
                on:input=move|ev|{position.set(0);query.set(event_target_value(&ev));}
                on:keydown=move|ev|if !crate::ime_key(&ev){match ev.key().as_str(){
                    "Enter"=>{ev.prevent_default();step(ev.shift_key());},
                    "Escape"=>{ev.prevent_default();close();},
                    _=>()
                }}/>
            <span aria-live="polite">{move||hits.with(|v|format!("{} / {}",(position.get()+1).min(v.len()),v.len()))}</span>
            <button class="icon-btn" title=move||w.t("editor.previous") disabled=move||hits.with(Vec::is_empty) on:click=move |_|step(true)>{icon("chevronL",14)}</button>
            <button class="icon-btn" title=move||w.t("editor.next") disabled=move||hits.with(Vec::is_empty) on:click=move |_|step(false)>{icon("chevronR",14)}</button>
            <button class="icon-btn" title=move||w.t("editor.closeFind") on:click=move |_|close()>{icon("close",14)}</button>
        </div>
        <div class="rust-editor" class:composing=move||composing.get() class:no-wrap=move ||prefs.with(|p|!p.wrap)
            style=move ||prefs.with(|p|format!("--code-size:{}px;--tab-size:{}",p.size,p.tab_size))>
            <pre node_ref=backdrop aria-hidden="true">{paint}</pre>
            <textarea node_ref=input aria-label="JavaScript" spellcheck="false" autocomplete="off"
                readonly=move ||busy.get()
                on:compositionstart=move |_|composing.set(true)
                on:compositionend=move |_|{update();composing.set(false);}
                on:input=move |_|{
                    // Only committed text belongs in the buffer used for saving and running.
                    if !composing.get_untracked() { update(); }
                } on:keydown=key on:scroll=move |_|sync()></textarea>
        </div>
        </div>
    }
}
