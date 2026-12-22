use arboard::Clipboard;
use asm_core::community::share::{
    Source,
    native::{Draft, TEMPLATE},
};
use std::sync::Mutex;
use tauri::{AppHandle, State};

#[derive(Default)]
pub struct SystemClipboard(Mutex<Option<Clipboard>>);
impl SystemClipboard {
    fn write(&self, text: String) -> Result<(), String> {
        // Keep the clipboard owner alive after opening the browser on Linux.
        let mut state = self.0.lock().map_err(|_| "Clipboard unavailable")?;
        if state.is_none() {
            *state = Some(Clipboard::new().map_err(|e| e.to_string())?)
        }
        state
            .as_mut()
            .unwrap()
            .set_text(text)
            .map_err(|e| e.to_string())
    }
}

fn present(
    draft: Option<Draft>,
    copy: impl FnOnce(String) -> Result<(), String>,
    open: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    match draft {
        None => open(TEMPLATE),
        Some(draft) => {
            copy(draft.body)?;
            open(&draft.url)
        }
    }
}

#[tauri::command]
pub async fn prepare_issue(
    app: AppHandle,
    bridge: State<'_, asm_affinity::Bridge>,
    clipboard: State<'_, SystemClipboard>,
    source: Source,
) -> Result<(), String> {
    let draft = match source {
        Source::Template => None,
        Source::Local(file) => {
            let code = crate::local::local_read(app, file.clone()).await?;
            Some(Draft::new(&code, &file)?)
        }
        Source::Affinity(title) => {
            let code = bridge.read(&title).await?;
            Some(Draft::new(&code, &title)?)
        }
    };
    present(
        draft,
        |body| clipboard.write(body),
        |url| open::that(url).map_err(|e| e.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn template_leaves_clipboard_alone() {
        present(
            None,
            |_| panic!("clipboard changed"),
            |url| {
                assert_eq!(url, TEMPLATE);
                Ok(())
            },
        )
        .unwrap();
    }
    #[test]
    fn clipboard_failure_stops_handoff() {
        let draft = Draft::new("source();", "Test").unwrap();
        assert_eq!(
            present(
                Some(draft),
                |_| Err("no clipboard".into()),
                |_| panic!("opened browser")
            )
            .unwrap_err(),
            "no clipboard"
        );
    }
    #[test]
    fn browser_failure_does_not_report_success() {
        let draft = Draft::new("source();", "Test").unwrap();
        let mut clipboard = String::new();
        let result = present(
            Some(draft),
            |text| {
                clipboard = text;
                Ok(())
            },
            |url| {
                assert!(!url.contains("source"));
                Err("no browser".into())
            },
        );
        assert!(clipboard.contains("source();"));
        assert_eq!(result.unwrap_err(), "no browser");
    }
}
