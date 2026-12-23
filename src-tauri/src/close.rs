use std::sync::Mutex;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};

#[derive(Default)]
pub struct Guard(Mutex<Pending>);

#[derive(Default)]
struct Pending {
    question: Option<String>,
    revision: u64,
    showing: bool,
}

impl Pending {
    fn update(&mut self, question: Option<String>) {
        self.question = question;
        self.revision = self.revision.wrapping_add(1);
    }
    fn begin(&mut self) -> Option<(u64, String)> {
        if self.showing {
            return None;
        }
        let text = self.question.clone()?;
        self.showing = true;
        Some((self.revision, text))
    }
    fn finish(&mut self, revision: u64, confirmed: bool) -> bool {
        self.showing = false;
        if confirmed && revision == self.revision {
            self.update(None);
            return true;
        }
        false
    }
}

#[tauri::command]
pub fn protect_editor(guard: State<'_, Guard>, question: Option<String>) {
    guard.0.lock().unwrap().update(question);
}

pub fn handle(app: &AppHandle, event: RunEvent) {
    if !matches!(
        &event,
        RunEvent::WindowEvent {
            event: WindowEvent::CloseRequested { .. },
            ..
        } | RunEvent::ExitRequested { .. }
    ) {
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let guard = app.state::<Guard>();
    let (revision, question, quit) = {
        let mut pending = guard.0.lock().unwrap();
        if pending.question.is_none() {
            return;
        }
        let quit = match event {
            RunEvent::WindowEvent {
                label,
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } if label == "main" => {
                api.prevent_close();
                false
            }
            RunEvent::ExitRequested { api, .. } => {
                api.prevent_exit();
                true
            }
            _ => return,
        };
        let Some((revision, question)) = pending.begin() else {
            return;
        };
        (revision, question, quit)
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let accepted = crate::message(window.clone(), question, true).await;
        let guard = app.state::<Guard>();
        let proceed = guard.0.lock().unwrap().finish(revision, accepted);
        if proceed {
            if quit {
                app.exit(0);
            } else {
                let _ = window.destroy();
            }
        }
    });
}

// AppKit's predefined Quit sends terminate: directly, bypassing Tauri's
// ExitRequested event. Route the menu and its shortcut through AppHandle.
#[cfg(target_os = "macos")]
pub const QUIT: &str = "quit-with-editor-check";
#[cfg(target_os = "macos")]
pub fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app)?;
    let items = menu.items()?;
    if let Some(submenu) = items.first().and_then(|item| item.as_submenu())
        && let Some(last) = submenu.items()?.len().checked_sub(1)
        && let Some(quit) = submenu.items()?[last].as_predefined_menuitem()
    {
        let label = quit.text()?;
        let replacement = MenuItem::with_id(
            app,
            QUIT,
            if label.is_empty() {
                format!("Quit {}", app.package_info().name)
            } else {
                label
            },
            true,
            Some("Cmd+Q"),
        )?;
        submenu.remove_at(last)?;
        submenu.append(&replacement)?;
    }
    Ok(menu)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_prompt_and_no_stale_approval() {
        let mut state = Pending::default();
        assert!(state.begin().is_none());
        state.update(Some("discard?".into()));
        let (first, _) = state.begin().unwrap();
        assert!(state.begin().is_none());
        assert!(!state.finish(first, false));
        let (second, _) = state.begin().unwrap();
        state.update(None);
        state.update(Some("other draft".into()));
        assert!(!state.finish(second, true));
        let (third, question) = state.begin().unwrap();
        assert_eq!(question, "other draft");
        assert!(state.finish(third, true));
        assert!(state.begin().is_none());
    }
}
