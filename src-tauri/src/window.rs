use tauri::{Url, WebviewWindowBuilder, webview::NewWindowResponse};

fn local_document(url: &Url, windows: bool) -> bool {
    let (scheme, host) = if windows {
        ("http", "tauri.localhost")
    } else {
        ("tauri", "localhost")
    };
    url.scheme() == scheme
        && url.host_str() == Some(host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.path(), "/" | "/index.html")
        && url.query().is_none()
}

pub fn create(app: &tauri::App) -> tauri::Result<()> {
    let config = &app.config().app.windows[0];
    WebviewWindowBuilder::from_config(app.handle(), config)?
        .on_navigation(|url| local_document(url, cfg!(windows)))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_embedded_document_and_fragment_navigation() {
        for (origin, windows) in [
            ("tauri://localhost", false),
            ("http://tauri.localhost", true),
        ] {
            for path in ["/", "/index.html", "/#settings", "/index.html#settings"] {
                let url = Url::parse(&format!("{origin}{path}")).unwrap();
                assert!(local_document(&url, windows));
                assert!(!local_document(&url, !windows));
            }
            for suffix in [
                ".example.com/",
                ":8080/",
                "/other.html",
                "/?url=https://example.com",
                "/index.html/other",
            ] {
                let url = Url::parse(&format!("{origin}{suffix}")).unwrap();
                assert!(!local_document(&url, windows));
            }
            for target in [
                "https://github.com/",
                "https://raw.githubusercontent.com/",
                "http://localhost/",
                "tauri://other@localhost/",
                "http://user@tauri.localhost/",
                "file:///index.html",
                "data:text/html,Example",
                "about:blank",
                "blob:https://example.com/test",
            ] {
                assert!(!local_document(&Url::parse(target).unwrap(), windows));
            }
        }
    }
}
