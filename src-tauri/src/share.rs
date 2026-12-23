use arboard::Clipboard;
use asm_core::community::share::{
    Source,
    native::{Draft, TEMPLATE},
};
use asm_core::ipc::CommandError;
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

async fn draft_for(
    source: Source,
    local: impl AsyncFnOnce(String) -> Result<String, String>,
    affinity: impl AsyncFnOnce(&str) -> Result<String, String>,
) -> Result<Option<Draft>, String> {
    let (code, hint) = match source {
        Source::Template => return Ok(None),
        Source::Local(file) => (local(file.clone()).await?, file),
        Source::Affinity(title) => (affinity(&title).await?, title),
    };
    Draft::new(&code, &hint).map(Some)
}

#[tauri::command]
pub async fn prepare_issue(
    app: AppHandle,
    bridge: State<'_, asm_affinity::Bridge>,
    clipboard: State<'_, SystemClipboard>,
    source: Source,
) -> Result<(), CommandError> {
    let draft = draft_for(
        source,
        async |file| {
            crate::local::local_read(app, file)
                .await
                .map_err(asm_core::ipc::CommandError::message)
        },
        async |title| bridge.read(title).await,
    )
    .await
    .map_err(CommandError::Sharing)?;
    present(
        draft,
        |body| clipboard.write(body),
        |url| open::that(url).map_err(|e| e.to_string()),
    )
    .map_err(CommandError::Sharing)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires a running Affinity library with a script"]
    async fn live_affinity_draft() {
        let bridge = asm_affinity::Bridge::default();
        let title = bridge.titles().await.unwrap().into_iter().next().unwrap();
        let mut original = String::new();
        let draft = draft_for(
            Source::Affinity(title),
            async |_| unreachable!(),
            async |name| {
                original = bridge.read(name).await?;
                Ok(original.clone())
            },
        )
        .await
        .unwrap();
        let mut copied = false;
        let mut opened = false;
        present(
            draft,
            |body| {
                assert!(!original.is_empty() && body.contains(&original));
                copied = true;
                Ok(())
            },
            |link| {
                let url = tauri::Url::parse(link).unwrap();
                assert_eq!(url.host_str(), Some("github.com"));
                assert_eq!(url.query_pairs().count(), 1);
                assert_eq!(url.query_pairs().next().unwrap().0, "title");
                opened = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(copied && opened);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "run under a private Xvfb display"]
    fn isolated_clipboard_handoff() {
        assert_eq!(std::env::var("ASM_PRIVATE_XVFB").as_deref(), Ok("1"));
        let clipboard = SystemClipboard::default();
        let code = "// Příliš žluťoučký 🦀\nconst x = '⟨⟩';";
        let draft = Draft::new(code, "Local.js").unwrap();
        let expected = draft.body.clone();
        let mut received = None;
        present(
            Some(draft),
            |text| clipboard.write(text),
            |_| {
                // Read from a different process, as the browser would.
                let output = std::process::Command::new("/usr/bin/python3")
                    .args([
                        "-c",
                        r#"
import gi, sys
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk
sys.stdout.buffer.write(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text().encode())
"#,
                    ])
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                received = Some(String::from_utf8(output.stdout).unwrap());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(received.as_ref(), Some(&expected));
    }

    #[tokio::test]
    async fn local_and_affinity_issues_copy_code_but_only_open_the_title() {
        let temp = tempfile::tempdir().unwrap();
        let lib = asm_core::library::Library::open(temp.path()).unwrap();
        lib.save("Local.js", "// local source", None).unwrap();
        for (source, title, code) in [
            (Source::Local("Local.js".into()), "Local", "// local source"),
            (
                Source::Affinity("Remote".into()),
                "Remote",
                "// remote source",
            ),
        ] {
            let draft = draft_for(
                source,
                async |file| lib.read(&file).map_err(|e| e.to_string()),
                async |name| {
                    assert_eq!(name, "Remote");
                    Ok("// remote source".into())
                },
            )
            .await
            .unwrap();
            let mut copied = String::new();
            let mut opened = String::new();
            present(
                draft,
                |body| {
                    copied = body;
                    Ok(())
                },
                |url| {
                    opened = url.to_owned();
                    Ok(())
                },
            )
            .unwrap();
            assert!(copied.contains(&format!("**Script Name:** {title}")));
            assert!(copied.contains(code));
            assert_eq!(
                opened,
                format!(
                    "https://github.com/JiriKrblich/Affinity-Community-Scripts/issues/new?title=New+script%3A+{title}"
                )
            );
        }
    }

    #[tokio::test]
    async fn template_never_reads_scripts_and_read_errors_stop_sharing() {
        let draft = draft_for(
            Source::Template,
            async |_| panic!("local read"),
            async |_| panic!("remote read"),
        )
        .await
        .unwrap();
        present(draft, |_| panic!("clipboard changed"), |url| {
            assert_eq!(url, "https://github.com/JiriKrblich/Affinity-Community-Scripts/issues/new?template=contribute-script.md");
            Ok(())
        }).unwrap();
        assert_eq!(
            draft_for(
                Source::Affinity("Demo".into()),
                async |_| panic!("local read"),
                async |_| Err("offline".into())
            )
            .await
            .unwrap_err(),
            "offline"
        );
        assert_eq!(
            draft_for(
                Source::Local("Demo.js".into()),
                async |_| Err("missing".into()),
                async |_| panic!("remote read")
            )
            .await
            .unwrap_err(),
            "missing"
        );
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
