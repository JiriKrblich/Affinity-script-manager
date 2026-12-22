use super::*;
use asm_core::community::{Action, Receipt};
use asm_core::{community::distribution::Asset, library::Library, metadata};
use reqwest::header::LOCATION;
use tauri::Manager;

fn allowed(url: &str, hosts: &[&str]) -> bool {
    registry::https(url)
        .is_some_and(|u| u.port().is_none() && u.host_str().is_some_and(|h| hosts.contains(&h)))
}

async fn get(http: Client, url: String) -> Result<Vec<u8>, String> {
    let mut url = url;
    for hop in 0..=2 {
        let response = http
            .get(&url)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if response.status().is_redirection() && hop < 2 {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or("Missing release redirect")?;
            if !allowed(
                next,
                &[
                    "release-assets.githubusercontent.com",
                    "objects.githubusercontent.com",
                ],
            ) {
                return Err("Unexpected release destination".into());
            }
            url = next.into();
            continue;
        }
        if !response.status().is_success() {
            return Err(format!("Script unavailable ({})", response.status()));
        }
        return bytes(response, 16 * 1024 * 1024).await;
    }
    Err("Too many redirects".into())
}

async fn read<F: Future<Output = Result<Vec<u8>, String>>>(
    entry: &Entry,
    pin: Option<&Asset>,
    mut fetch: impl FnMut(String) -> F,
) -> Result<String, String> {
    if entry.problem.is_some() || !allowed(&entry.download_url, &["raw.githubusercontent.com"]) {
        return Err("Unsupported script source".into());
    }
    let data = if entry.source == DEFAULT_REPO {
        let asset = pin.ok_or("No verified release for this version")?;
        let release = if let Some(url) = &asset.release {
            fetch(url.clone()).await.ok()
        } else {
            None
        };
        let bytes = match release {
            Some(data) => data,
            None => fetch(entry.download_url.clone()).await?,
        };
        asset.verify(&bytes)?;
        bytes
    } else {
        fetch(entry.download_url.clone()).await?
    };
    let code = String::from_utf8(data).map_err(|_| "Script is not UTF-8")?;
    if code.trim().is_empty() {
        return Err("Empty script".into());
    }
    Ok(code)
}

fn header(entry: &Entry, code: &str) -> String {
    let fields = [
        ("name", &entry.name),
        ("description", &entry.description),
        ("version", &entry.version),
        ("author", &entry.author),
    ];
    let clean = code.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (old, body) = clean
        .strip_prefix("/**")
        .and_then(|s| s.split_once("*/"))
        .unwrap_or(("", code));
    let mut out = String::from("/**\n");
    for (key, value) in fields {
        let value = value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace("*/", "* /");
        if !value.is_empty() {
            out.push_str(&format!(" * {key}: {value}\n"))
        }
    }
    for line in old.lines() {
        let text = line.trim_start().trim_start_matches('*').trim_start();
        if line.trim().is_empty()
            || text.split_once(':').is_some_and(|(key, _)| {
                fields
                    .iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case(key) && !v.trim().is_empty())
            })
        {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(" */\n");
    out.push_str(body);
    out
}

#[tauri::command]
pub async fn community_script(
    app: AppHandle,
    service: State<'_, Service>,
    source: String,
    id: String,
    version: String,
    action: Action,
    previous: Option<metadata::Script>,
) -> Result<Receipt, String> {
    let root = crate::profiles::active(&app)?;
    let path = crate::profiles::library_path(&app)?;
    let repos = sources(&root)?;
    let (entry, pin, http) = {
        let mut cache = service.0.lock().await;
        let catalog = cache.load(repos, false).await?;
        let entry = catalog
            .entries
            .into_iter()
            .find(|e| {
                e.source == source && e.id == id && e.version == version && e.problem.is_none()
            })
            .ok_or("Script changed or unavailable. Refresh Community.")?;
        let pin = cache
            .index
            .as_ref()
            .and_then(|(_, idx)| idx.lookup(&entry))
            .cloned();
        (entry, pin, cache.http()?)
    };
    let updating = matches!(action, Action::Update | Action::UpdateInstall);
    let mut file = format!("{}.js", metadata::stem(&entry.name));
    let before = if updating {
        let local = previous
            .filter(|s| entry.can_update(s))
            .ok_or("Update no longer available")?;
        file.clone_from(&local.file);
        let original = Library::open(&path)
            .and_then(|lib| lib.read(&file))
            .map_err(|e| e.to_string())?;
        Some((local, original))
    } else {
        None
    };
    let code = read(&entry, pin.as_ref(), |url| get(http.clone(), url)).await?;

    if root != crate::profiles::active(&app)?
        || path != crate::profiles::library_path(&app)?
        || !sources(&root)?.contains(&source)
    {
        return Err("Script library or source changed".into());
    }
    if action == Action::Run {
        return Ok(Receipt::Review {
            title: entry.name,
            code,
        });
    }
    let content = header(&entry, &code);
    Library::open(&path)
        .and_then(|lib| match before {
            Some((item, original)) => lib.update_with_backup(&item, &original, &content),
            None => lib.save(&file, &content, None),
        })
        .map_err(|e| format!("{file} — {e}"))?;
    let installation = if matches!(action, Action::Install | Action::UpdateInstall) {
        Some(
            app.state::<asm_affinity::Bridge>()
                .install(&file, &content)
                .await,
        )
    } else {
        None
    };
    Ok(Receipt::Local { file, installation })
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;
    fn example() -> (Entry, Index) {
        let entry=Entry{source:DEFAULT_REPO.into(),id:"test".into(),version:"1".into(),download_url:"https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/scripts/test.js".into(),..Default::default()};
        let data = serde_json::json!({"schema":1,"entries":[{"id":"test","version":"1","url":entry.download_url,"tag":format!("scripts-{}","a".repeat(40)),"sha256":"2689367b205c16ce32ed4200942b8b8b1e262dfc70d9bc9fbc77c49699a4f1df","downloads":1,"week":1,"month":1}]});
        (entry, Index::parse(data.to_string().as_bytes()).unwrap())
    }
    #[tokio::test]
    async fn fallback_only_on_transport_error() {
        let (e, index) = example();
        let mut calls = vec![];
        let code = read(&e, index.lookup(&e), |url| {
            let release = url.starts_with("https://github.com/");
            calls.push(url);
            ready(if release {
                Err("offline".into())
            } else {
                Ok(b"ok".to_vec())
            })
        })
        .await
        .unwrap();
        assert_eq!(code, "ok");
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1], e.download_url);
        calls.clear();
        assert!(
            read(&e, index.lookup(&e), |url| {
                calls.push(url);
                ready(Ok(b"tampered".to_vec()))
            })
            .await
            .is_err()
        );
        assert_eq!(calls.len(), 1);
        assert!(read(&e, None, |_| ready(Ok(b"ok".to_vec()))).await.is_err());
    }
    #[tokio::test]
    async fn custom_source_is_separate() {
        let (mut e, _) = example();
        e.source = "custom".into();
        assert_eq!(
            read(&e, None, |_| ready(Ok(b"custom".to_vec())))
                .await
                .unwrap(),
            "custom"
        );
        for url in [
            "https://127.0.0.1/a.js",
            "https://raw.githubusercontent.com.example.org/a.js",
            "http://raw.githubusercontent.com/a.js",
        ] {
            e.download_url = url.into();
            assert!(
                read(&e, None, |_| ready(Ok(b"bad".to_vec())))
                    .await
                    .is_err()
            );
        }
    }
    #[test]
    fn metadata_cannot_escape_comment() {
        let (mut e, _) = example();
        e.name = "Grid".into();
        e.description = "a */\nalert()".into();
        let code = header(
            &e,
            "/**\n * name: Old\n * author: Original\n * @license MIT\n */\noriginal();",
        );
        let info = metadata::parse(&code, "grid.js");
        assert_eq!(info.name, "Grid");
        assert_eq!(info.author, "Original");
        assert!(code.contains("@license MIT"));
        assert_eq!(code.split_once("*/").unwrap().1.trim(), "original();");
    }
}
