use super::*;
use asm_core::{
    community::history::{
        Revision, RevisionAction, Saved,
        native::{Location, commits, valid_sha},
    },
    library::Library,
    metadata::{self, Script, stem},
};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;

#[derive(serde::Deserialize)]
pub struct Key {
    source: String,
    id: String,
    version: String,
}
async fn resolve(app: &AppHandle, service: &Service, key: &Key) -> Result<(Entry, Client), String> {
    let root = crate::profiles::active(app)?;
    let (catalog, mut cache) = service.catalog(&root, false).await?;
    let entry = catalog
        .entries
        .into_iter()
        .find(|e| {
            e.source == key.source
                && e.id == key.id
                && e.version == key.version
                && e.problem.is_none()
        })
        .ok_or("Script changed or unavailable")?;
    Ok((entry, cache.http()?))
}
#[tauri::command]
pub async fn author_link(
    app: AppHandle,
    service: State<'_, Service>,
    key: Key,
    email: bool,
) -> Result<(), CommandError> {
    let (entry, _) = resolve(&app, &service, &key)
        .await
        .map_err(CommandError::Catalog)?;
    open::that(author_destination(&entry, email).map_err(CommandError::InvalidInput)?)
        .map_err(CommandError::from)
}

fn author_destination(entry: &Entry, email: bool) -> Result<String, String> {
    let destination = if email {
        let address = registry::author_email(&entry.email).ok_or("Invalid email")?;
        format!("mailto:{address}")
    } else {
        registry::https(&entry.homepage)
            .ok_or("Invalid homepage")?
            .into()
    };
    Ok(destination)
}
async fn recent(http: &Client, loc: &Location) -> Result<Vec<Revision>, String> {
    let data = json_file(http, &loc.api()).await.map_err(|e| e.detail)?;
    commits(&data)
}
#[tauri::command]
pub async fn script_history(
    panels: State<'_, crate::jobs::Panels>,
    ticket: u32,
    app: AppHandle,
    service: State<'_, Service>,
    key: Key,
) -> Result<Vec<Revision>, CommandError> {
    panels
        .history
        .command(ticket, async {
            let (entry, http) = resolve(&app, &service, &key)
                .await
                .map_err(CommandError::Catalog)?;
            let loc = Location::parse(&entry.download_url).map_err(CommandError::InvalidInput)?;
            let rows = recent(&http, &loc).await.map_err(CommandError::Network)?;
            Ok(load_versions(rows, &loc, |url| download::get(http.clone(), url)).await)
        })
        .await
}

async fn load_versions<F: Future<Output = Result<Vec<u8>, String>>>(
    rows: Vec<Revision>,
    loc: &Location,
    fetch: impl Fn(String) -> F,
) -> Vec<Revision> {
    let jobs = rows.into_iter().map(|mut row| {
        let request = loc.raw(&row.sha).map(&fetch);
        async move {
            if let Ok(request) = request
                && let Ok(data) = request.await
                && let Ok(code) = std::str::from_utf8(&data)
            {
                row.version = metadata::parse(code, "").version;
            }
            row
        }
    });
    stream::iter(jobs).buffered(4).collect().await
}

fn unique(lib: &Library, base: &str, code: &str) -> Result<String, String> {
    for n in 1..=100 {
        let file = if n == 1 {
            format!("{base}.js")
        } else {
            format!("{base}-{n}.js")
        };
        match lib.save(&file, code, None) {
            Ok(()) => return Ok(file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("No free filename".into())
}

fn write(
    lib: &Library,
    entry: &Entry,
    sha: &str,
    action: RevisionAction,
    code: &str,
    previous: Option<(Script, String)>,
) -> Result<(Saved, String), String> {
    if !valid_sha(sha) || code.trim().is_empty() {
        return Err("Invalid revision".into());
    }
    let meta = metadata::parse(code, &entry.name);
    let base = stem(&entry.name);
    let mut historical = Entry {
        name: meta.name,
        ..Default::default()
    };
    let mut backup = None;
    let (file, content) = if action == RevisionAction::Copy {
        let short = &sha[..7];
        historical.name.push_str(&format!(" (rev {short})"));
        let content = download::header(&historical, code);
        (unique(lib, &format!("{base}-{short}"), &content)?, content)
    } else {
        if meta.author.is_empty() {
            historical.author.clone_from(&entry.author)
        }
        if meta.description.is_empty() {
            historical.description.clone_from(&entry.description)
        }
        let content = download::header(&historical, code);
        let file = if action == RevisionAction::Downgrade {
            let (item, original) = previous.ok_or("Local script required")?;
            if item.folder.is_some()
                || stem(&item.file) != base
                || !item.info.name.eq_ignore_ascii_case(entry.name.trim())
            {
                return Err("Local script does not match".into());
            }
            let mut index = asm_core::index::Index::default();
            let current = index
                .scan(lib, std::slice::from_ref(&item.file), false)
                .map_err(|e| e.to_string())?;
            if current.first() != Some(&item)
                || lib.read(&item.file).map_err(|e| e.to_string())? != original
            {
                return Err("Local script changed".into());
            }
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            backup = Some(unique(lib, &format!("{base}-backup-{millis}"), &original)?);
            lib.save(&item.file, &content, Some(&original))
                .map_err(|e| e.to_string())?;
            item.file
        } else {
            let file = format!("{base}.js");
            lib.save(&file, &content, None).map_err(|e| e.to_string())?;
            file
        };
        (file, content)
    };
    Ok((
        Saved {
            file,
            backup,
            installation: None,
        },
        content,
    ))
}
#[tauri::command]
pub async fn save_revision(
    app: AppHandle,
    service: State<'_, Service>,
    key: Key,
    sha: String,
    action: RevisionAction,
    previous: Option<Script>,
) -> Result<Saved, CommandError> {
    if !valid_sha(&sha) {
        return Err(CommandError::InvalidInput("Invalid revision".into()));
    }
    let path = crate::profiles::library_path(&app).map_err(CommandError::Profile)?;
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let before = if action == RevisionAction::Downgrade {
        let item =
            previous.ok_or_else(|| CommandError::InvalidInput("Local script required".into()))?;
        let original = Library::existing(&path).and_then(|lib| lib.read(&item.file))?;
        Some((item, original))
    } else {
        None
    };
    let (entry, http) = resolve(&app, &service, &key)
        .await
        .map_err(CommandError::Catalog)?;
    let loc = Location::parse(&entry.download_url).map_err(CommandError::InvalidInput)?;
    if !recent(&http, &loc)
        .await
        .map_err(CommandError::Network)?
        .iter()
        .any(|r| r.sha == sha)
    {
        return Err(CommandError::Catalog(
            "Revision no longer in recent history".into(),
        ));
    }
    let data = download::get(http, loc.raw(&sha).map_err(CommandError::InvalidInput)?)
        .await
        .map_err(CommandError::Network)?;
    let code = String::from_utf8(data)
        .map_err(|_| CommandError::InvalidInput("Invalid script encoding".into()))?;
    if root != crate::profiles::active(&app).map_err(CommandError::Profile)?
        || path != crate::profiles::library_path(&app).map_err(CommandError::Profile)?
        || !sources(&root)
            .map_err(CommandError::Profile)?
            .contains(&entry.source)
    {
        return Err(CommandError::Profile(
            "Script library or source changed".into(),
        ));
    }
    let lib = Library::existing(&path)?;
    let (mut saved, content) =
        write(&lib, &entry, &sha, action, &code, before).map_err(CommandError::Storage)?;
    if action == RevisionAction::Install {
        saved.installation = Some(
            app.state::<asm_affinity::Bridge>()
                .install(&saved.file, &content, || {
                    crate::local::verify_install(&app, None, &path, &saved.file, &content)
                })
                .await,
        )
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn author_links_only_accept_https_and_single_addresses() {
        let mut entry = Entry {
            homepage: "https://example.org/about".into(),
            email: "author+scripts@example.org".into(),
            ..Default::default()
        };
        assert_eq!(author_destination(&entry, false).unwrap(), entry.homepage);
        assert_eq!(
            author_destination(&entry, true).unwrap(),
            "mailto:author+scripts@example.org"
        );
        for bad in [
            "@",
            "a@",
            "@host",
            "a@b@c",
            "a@b?bcc=x@y",
            "a@b\r\nSubject: Test",
            "a@b,c@d",
        ] {
            entry.email = bad.into();
            assert!(author_destination(&entry, true).is_err());
        }
        for bad in [
            "file:///tmp/a",
            "javascript:void(0)",
            "http://example.org",
            "https://user@example.org",
        ] {
            entry.homepage = bad.into();
            assert!(author_destination(&entry, false).is_err());
        }
    }

    #[test]
    #[ignore = "requires captured GitHub history and script bytes"]
    fn github_snapshot() {
        let bytes = std::fs::read(std::env::var_os("ASM_HISTORY_RESPONSE").unwrap()).unwrap();
        let data =
            std::fs::read_to_string(std::env::var_os("ASM_REVISION_SOURCE").unwrap()).unwrap();
        let recent = commits(&bytes).unwrap();
        assert!((1..=10).contains(&recent.len()));
        let rev = &recent[0];
        let entry = Entry {
            name: "Markdown import to text frame".into(),
            ..Default::default()
        };
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path()).unwrap();
        let (receipt, code) =
            write(&lib, &entry, &rev.sha, RevisionAction::Copy, &data, None).unwrap();
        assert!(receipt.file.ends_with(&format!("-{}.js", &rev.sha[..7])));
        assert!(code.ends_with(&data));
        assert_eq!(lib.read(&receipt.file).unwrap(), code);
        assert!(receipt.installation.is_none());
    }
    #[tokio::test]
    async fn history_keeps_ten_in_order_when_a_source_is_missing() {
        let loc =
            Location::parse("https://raw.githubusercontent.com/user/repo/main/scripts/test.js")
                .unwrap();
        let data = (1..=12)
            .map(|i| serde_json::json!({"sha":format!("{i:040x}")}))
            .collect::<Vec<_>>();
        let rows = commits(&serde_json::to_vec(&data).unwrap()).unwrap();
        let versions = load_versions(rows, &loc, |url| async move {
            let hash = url.split('/').nth(5).unwrap();
            let id = usize::from_str_radix(hash, 16).unwrap();
            assert!(id <= 10);
            if id == 1 {
                tokio::task::yield_now().await;
            }
            if id == 3 {
                return Err("unavailable".into());
            }
            Ok(format!("/**name: Test\rversion: {id}*/").into_bytes())
        })
        .await;
        assert_eq!(versions.len(), 10);
        for (i, rev) in versions.iter().enumerate() {
            assert_eq!(rev.sha, data[i]["sha"]);
            assert_eq!(
                rev.version,
                if i == 2 {
                    String::new()
                } else {
                    (i + 1).to_string()
                }
            );
        }
    }

    #[test]
    fn historical_copy_keeps_legacy_header_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path()).unwrap();
        let entry = Entry {
            name: "Grid".into(),
            ..Default::default()
        };
        let code = "/**name: Grid\rversion: 1\u{2028}author: Jiří\u{2029} @license MIT*/\r\nold();";
        let (saved, content) = write(
            &lib,
            &entry,
            &"a".repeat(40),
            RevisionAction::Copy,
            code,
            None,
        )
        .unwrap();
        let meta = metadata::parse(&content, &saved.file);
        assert_eq!(meta.version, "1");
        assert_eq!(meta.author, "Jiří");
        assert!(content.contains("@license MIT"));
        assert!(content.ends_with("\r\nold();"));
    }

    #[test]
    fn copies_restore_and_conflicts() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path()).unwrap();
        let entry = Entry {
            name: "Grid A".into(),
            version: "3".into(),
            ..Default::default()
        };
        let sha = "a".repeat(40);
        let old = "/**\n * version: 1\n */\nold();";
        let latest = "/**\n * name: Grid A\n * version: 3\n */\nnewer();";
        lib.save("grid-a.js", latest, None).unwrap();
        let item = asm_core::index::Index::default()
            .scan(&lib, &["grid-a.js".into()], false)
            .unwrap()
            .remove(0);
        for name in ["grid-a-aaaaaaa.js", "grid-a-aaaaaaa-2.js"] {
            let (saved, content) =
                write(&lib, &entry, &sha, RevisionAction::Copy, old, None).unwrap();
            assert_eq!(saved.file, name);
            assert_eq!(metadata::parse(&content, name).name, "Grid A (rev aaaaaaa)");
        }
        assert!(write(&lib, &entry, &sha, RevisionAction::Install, old, None).is_err());
        assert!(
            write(
                &lib,
                &entry,
                &sha,
                RevisionAction::Downgrade,
                old,
                Some((item.clone(), "changed".into()))
            )
            .is_err()
        );
        assert_eq!(lib.read("grid-a.js").unwrap(), latest);
        let (saved, content) = write(
            &lib,
            &entry,
            &sha,
            RevisionAction::Downgrade,
            old,
            Some((item, latest.into())),
        )
        .unwrap();
        assert_eq!(lib.read(&saved.backup.unwrap()).unwrap(), latest);
        assert_eq!(lib.read("grid-a.js").unwrap(), content);
        assert_eq!(metadata::parse(&content, "grid-a.js").version, "1");
    }
}
