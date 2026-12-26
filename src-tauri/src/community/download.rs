use super::*;
use asm_core::community::{Action, Receipt};
use asm_core::{
    community::distribution::{Asset, RELEASE_PREFIX},
    library::Library,
    metadata,
};
use reqwest::header::LOCATION;
use tauri::Manager;

fn allowed(url: &str, hosts: &[&str]) -> bool {
    registry::https(url)
        .is_some_and(|u| u.port().is_none() && u.host_str().is_some_and(|h| hosts.contains(&h)))
}

fn release_redirect(origin: &str, destination: &str) -> bool {
    origin.starts_with(RELEASE_PREFIX)
        && allowed(
            destination,
            &[
                "release-assets.githubusercontent.com",
                "objects.githubusercontent.com",
            ],
        )
}

pub(super) async fn get(http: Client, url: String) -> Result<Vec<u8>, String> {
    let origin = url.clone();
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
            if !release_redirect(&origin, next) {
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
    if entry.problem.is_some() || registry::script_url(&entry.download_url).is_none() {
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

pub(super) fn header(entry: &Entry, code: &str) -> String {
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
    for line in old.split(metadata::LINE_BREAKS) {
        let text = metadata::field_content(line);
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

// Keep terminal downloads pinned to the same catalog and release index.
pub(crate) struct TerminalCatalog {
    pub catalog: Catalog,
    cache: Cache,
}

impl TerminalCatalog {
    pub async fn load(root: &Path) -> Result<Self, String> {
        let mut cache = Cache::default();
        let catalog = cache.load(sources(root)?, false).await?;
        if !catalog.errors.is_empty() {
            return Err(format!(
                "Incomplete Community catalog: {:?}",
                catalog.errors
            ));
        }
        Ok(Self { catalog, cache })
    }

    pub async fn content(&mut self, entry: &Entry) -> Result<String, String> {
        let http = self.cache.http()?;
        let pin = self
            .cache
            .index
            .as_ref()
            .and_then(|(_, index)| index.lookup(entry));
        let code = read(entry, pin, |url| get(http.clone(), url)).await?;
        Ok(header(entry, &code))
    }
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
) -> Result<Receipt, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    let (entry, pin, http) = {
        let (catalog, mut cache) = service
            .catalog(&root, false)
            .await
            .map_err(CommandError::Catalog)?;
        let entry = catalog
            .entries
            .into_iter()
            .find(|e| {
                e.source == source && e.id == id && e.version == version && e.problem.is_none()
            })
            .ok_or_else(|| {
                CommandError::Catalog("Script changed or unavailable. Refresh Community.".into())
            })?;
        let pin = cache
            .index
            .as_ref()
            .and_then(|(_, idx)| idx.lookup(&entry))
            .cloned();
        (entry, pin, cache.http().map_err(CommandError::Network)?)
    };
    transfer(
        &entry,
        action,
        previous,
        || crate::profiles::library_path(&app),
        async {
            let code = read(&entry, pin.as_ref(), |url| get(http.clone(), url)).await?;
            if root != crate::profiles::active(&app)? || !sources(&root)?.contains(&source) {
                return Err("Script library or source changed".into());
            }
            Ok(code)
        },
        async |path, file, content| {
            app.state::<asm_affinity::Bridge>()
                .install(file, content, || {
                    crate::local::verify_install(&app, None, path, file, content)
                })
                .await
        },
    )
    .await
    .map_err(CommandError::Catalog)
}

async fn transfer(
    entry: &Entry,
    action: Action,
    previous: Option<metadata::Script>,
    library: impl Fn() -> Result<std::path::PathBuf, String>,
    download: impl Future<Output = Result<String, String>>,
    install: impl AsyncFnOnce(&Path, &str, &str) -> Result<bool, String>,
) -> Result<Receipt, String> {
    // Reviewing a script does not depend on a mounted local library.
    if action == Action::Run {
        return Ok(Receipt::Review {
            title: entry.name.clone(),
            code: download.await?,
        });
    }
    let path = match library() {
        Ok(path) => path,
        Err(error) => return Ok(Receipt::LocalFailure(error)),
    };
    let updating = matches!(action, Action::Update | Action::UpdateInstall);
    let mut file = format!("{}.js", metadata::stem(&entry.name));
    let before = if updating {
        let local = previous
            .filter(|s| entry.can_update(s))
            .ok_or("Update no longer available")?;
        file.clone_from(&local.file);
        let original = match Library::existing(&path).and_then(|lib| lib.read(&file)) {
            Ok(code) => code,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Receipt::MissingLocal),
            Err(e) => return Ok(Receipt::LocalFailure(e.to_string())),
        };
        Some((local, original))
    } else {
        // Avoid counting a release download for an occupied destination.
        // The atomic no-clobber save still handles files created in flight.
        match std::fs::symlink_metadata(path.join(&file)) {
            Ok(_) => {
                return Ok(Receipt::LocalFailure(format!(
                    "{file} — file already exists"
                )));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Ok(Receipt::LocalFailure(format!("{file} — {e}"))),
        }
        None
    };
    let code = download.await?;
    match library() {
        Ok(current) if current == path => (),
        Ok(_) => return Ok(Receipt::LocalFailure("Script library changed".into())),
        Err(error) => return Ok(Receipt::LocalFailure(error)),
    }
    let content = match persist(&path, entry, &file, &code, before) {
        Ok(content) => content,
        Err(e) if updating => return Ok(Receipt::LocalFailure(e.to_string())),
        Err(e) => return Ok(Receipt::LocalFailure(format!("{file} — {e}"))),
    };
    let installation = if matches!(action, Action::Install | Action::UpdateInstall) {
        Some(install(&path, &file, &content).await)
    } else {
        None
    };
    Ok(Receipt::Local { file, installation })
}
fn persist(
    path: &Path,
    entry: &Entry,
    file: &str,
    code: &str,
    before: Option<(metadata::Script, String)>,
) -> std::io::Result<String> {
    let content = header(entry, code);
    let lib = Library::existing(path)?;
    match before {
        Some((item, original)) => lib.update_with_backup(&item, &original, &content)?,
        None => lib.save(file, &content, None)?,
    }
    Ok(content)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;
    #[tokio::test]
    #[ignore = "read-only community snapshot with temporary library"]
    async fn staged_updates_from_snapshot() {
        use asm_core::community::updates::Plan;
        use std::{fs, path::PathBuf};
        let root = PathBuf::from(std::env::var_os("ASM_CATALOG_DIR").unwrap());
        let index =
            Index::parse(&fs::read(std::env::var_os("ASM_DISTRIBUTION_INDEX").unwrap()).unwrap())
                .unwrap();
        let mut entries = registry::parse(
            DEFAULT_REPO,
            &fs::read(root.join("registry.json")).unwrap(),
            &[],
        )
        .unwrap();
        index.annotate(&mut entries);
        let catalog = Catalog {
            entries,
            errors: vec![],
        };
        let temp = tempfile::tempdir().unwrap();
        let lib = Library::open(temp.path()).unwrap();
        let mut idx = asm_core::index::Index::default();
        for entry in catalog
            .entries
            .iter()
            .filter(|e| {
                index.lookup(e).is_some()
                    && asm_core::community::compare_versions(&e.version, "0").is_gt()
            })
            .take(5)
        {
            let mut older = entry.clone();
            older.version = "0".into();
            let file = format!("{}.js", metadata::stem(&entry.name));
            persist(temp.path(), &older, &file, "old();", None).unwrap();
        }
        let files = idx.scan(&lib, &lib.list().unwrap(), false).unwrap();
        let plan = Plan::new(&files, &catalog);
        assert!(plan.count() >= 3);
        let rows = plan.visible(&files);
        let untouched = &rows[0].previous.file;
        let keep = lib.read(untouched).unwrap();
        for update in &rows[1..3] {
            let entry = &update.next;
            let file = &update.previous.file;
            let original = lib.read(file).unwrap();
            let name = entry.download_url.rsplit('/').next().unwrap();
            let data = fs::read(root.join("scripts").join(name)).unwrap();
            let code = read(entry, index.lookup(entry), |_| ready(Ok(data.clone())))
                .await
                .unwrap();
            let saved = persist(
                temp.path(),
                entry,
                file,
                &code,
                Some((update.previous.clone(), original.clone())),
            )
            .unwrap();
            assert_eq!(lib.read(file).unwrap(), saved);
            assert_eq!(metadata::parse(&saved, file).version, entry.version);
            assert_eq!(
                fs::read_to_string(temp.path().join(format!("{file}.bak"))).unwrap(),
                original
            );
        }
        assert_eq!(lib.read(untouched).unwrap(), keep);
        let after = idx.scan(&lib, &lib.list().unwrap(), false).unwrap();
        assert_eq!(Plan::new(&after, &catalog).count(), plan.count() - 2);
    }
    fn example() -> (Entry, Index) {
        let entry=Entry{source:DEFAULT_REPO.into(),id:"test".into(),version:"1".into(),download_url:"https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/scripts/test.js".into(),..Default::default()};
        let data = serde_json::json!({"schema":1,"entries":[{"id":"test","version":"1","url":entry.download_url,"tag":format!("scripts-{}","a".repeat(40)),"sha256":"2689367b205c16ce32ed4200942b8b8b1e262dfc70d9bc9fbc77c49699a4f1df","downloads":1,"week":1,"month":1}]});
        (entry, Index::parse(data.to_string().as_bytes()).unwrap())
    }
    #[tokio::test]
    async fn review_save_and_install_are_separate() {
        let (mut entry, index) = example();
        entry.name = "Example".into();
        let download = || read(&entry, index.lookup(&entry), |_| ready(Ok(b"ok".to_vec())));
        let review = transfer(
            &entry,
            Action::Run,
            None,
            || panic!("library accessed"),
            download(),
            async |_, _, _| panic!("unexpected install"),
        )
        .await
        .unwrap();
        assert!(
            matches!(review, Receipt::Review { title, code } if title == "Example" && code == "ok")
        );

        let temp = tempfile::tempdir().unwrap();
        let library = || Ok(temp.path().to_owned());
        let saved = transfer(
            &entry,
            Action::Save,
            None,
            library,
            download(),
            async |_, _, _| panic!("unexpected install"),
        )
        .await
        .unwrap();
        assert!(
            matches!(saved, Receipt::Local { file, installation: None } if file == "example.js")
        );
        let lib = Library::existing(temp.path()).unwrap();
        let content = lib.read("example.js").unwrap();
        assert_eq!(metadata::parse(&content, "example.js").name, "Example");
        assert!(content.ends_with("ok"));
        let duplicate = transfer(
            &entry,
            Action::Install,
            None,
            library,
            async { panic!("duplicate downloaded") },
            async |_, _, _| panic!("duplicate installed"),
        )
        .await
        .unwrap();
        assert!(matches!(duplicate, Receipt::LocalFailure(_)));
        assert_eq!(lib.read("example.js").unwrap(), content);

        let other = tempfile::tempdir().unwrap();
        let installed = transfer(
            &entry,
            Action::Install,
            None,
            || Ok(other.path().to_owned()),
            download(),
            async |_, file, code| {
                assert_eq!(file, "example.js");
                assert_eq!(code, content);
                assert_eq!(
                    std::fs::read_to_string(other.path().join(file)).unwrap(),
                    code
                );
                Err("offline".into())
            },
        )
        .await
        .unwrap();
        assert!(
            matches!(installed, Receipt::Local { installation: Some(Err(e)), .. } if e == "offline")
        );
        assert_eq!(
            std::fs::read_to_string(other.path().join("example.js")).unwrap(),
            content
        );
    }

    #[tokio::test]
    async fn review_and_install_use_the_verified_snapshot_without_fetching_twice() {
        use asm_core::review::{Review, check};
        use std::cell::Cell;
        let (mut entry, index) = example();
        entry.name = "Example".into();
        let requests = Cell::new(0);
        let installs = Cell::new(0);
        let tmp = tempfile::tempdir().unwrap();
        let library = Library::open(tmp.path()).unwrap();
        let download = || {
            read(&entry, index.lookup(&entry), |url| {
                assert!(url.starts_with("https://github.com/"));
                requests.set(requests.get() + 1);
                ready(Ok(b"ok".to_vec()))
            })
        };
        let receipt = transfer(
            &entry,
            Action::Run,
            None,
            || panic!("review opened library"),
            download(),
            async |_, _, _| panic!("review installed code"),
        )
        .await
        .unwrap();
        let Receipt::Review { code, title } = receipt else {
            panic!("missing review")
        };
        assert_eq!(title, entry.name);
        assert!(library.list().unwrap().is_empty());
        assert_eq!(check(&code, Ok(code.clone())), Review::Ready("ok".into()));
        assert!(matches!(check("changed", Ok(code)), Review::Changed(_)));
        assert_eq!(requests.get(), 1);

        let saved = transfer(
            &entry,
            Action::Install,
            None,
            || Ok(tmp.path().into()),
            download(),
            async |_, file, source| {
                installs.set(installs.get() + 1);
                assert_eq!(library.read(file).unwrap(), source);
                assert_eq!(source, header(&entry, "ok"));
                Ok(true)
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            saved,
            Receipt::Local {
                installation: Some(Ok(true)),
                ..
            }
        ));
        assert_eq!((requests.get(), installs.get()), (2, 1));
    }

    #[tokio::test]
    async fn invalid_bytes_never_reach_review_library_or_affinity() {
        let (mut entry, index) = example();
        entry.name = "Example".into();
        let tmp = tempfile::tempdir().unwrap();
        for action in [Action::Run, Action::Save, Action::Install] {
            let result = transfer(
                &entry,
                action,
                None,
                || Ok(tmp.path().into()),
                read(&entry, index.lookup(&entry), |_| {
                    ready(Ok(b"changed".to_vec()))
                }),
                async |_, _, _| panic!("unverified install"),
            )
            .await;
            assert!(matches!(result,Err(message) if message.contains("checksum")));
            assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn only_official_release_downloads_follow_asset_redirects() {
        let (entry, index) = example();
        let release = index.lookup(&entry).unwrap().release.as_deref().unwrap();
        for host in [
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        ] {
            let url = format!("https://{host}/asset?signature=test");
            assert!(release_redirect(release, &url));
            assert!(!release_redirect(&entry.download_url, &url));
            assert!(!release_redirect(
                "https://github.com/user/repo/releases/download/tag/file.js",
                &url
            ));
        }
        for destination in [
            "http://objects.githubusercontent.com/file",
            "https://objects.githubusercontent.com:8443/file",
            "https://objects.githubusercontent.com.example.org/file",
            "https://user@release-assets.githubusercontent.com/file",
        ] {
            assert!(!release_redirect(release, destination));
        }
    }

    #[tokio::test]
    async fn corrupt_update_preserves_both_script_and_existing_backup() {
        let (mut entry, index) = example();
        entry.name = "Example".into();
        let tmp = tempfile::tempdir().unwrap();
        let library = Library::open(tmp.path()).unwrap();
        let old = "/**name: Example\nversion: 0*/\nold();";
        library.save("example.js", old, None).unwrap();
        let backup = tmp.path().join("example.js.bak");
        std::fs::write(&backup, "previous backup").unwrap();
        let row = asm_core::index::Index::default()
            .local_listing(&library)
            .unwrap()
            .remove(0);
        for action in [Action::Update, Action::UpdateInstall] {
            for outage in [false, true] {
                let mut requests = Vec::new();
                let result = transfer(
                    &entry,
                    action,
                    Some(row.clone()),
                    || Ok(tmp.path().into()),
                    read(&entry, index.lookup(&entry), |url| {
                        let release = url != entry.download_url;
                        requests.push(url);
                        ready(if outage && release {
                            Err("offline".into())
                        } else {
                            Ok(b"wrong".to_vec())
                        })
                    }),
                    async |_, _, _| panic!("unverified update reached Affinity"),
                )
                .await;
                assert!(matches!(result,Err(error) if error.contains("checksum")));
                assert_eq!(requests.len(), if outage { 2 } else { 1 });
                assert_eq!(library.read("example.js").unwrap(), old);
                assert_eq!(std::fs::read_to_string(&backup).unwrap(), "previous backup");
            }
        }
    }

    #[tokio::test]
    async fn missing_update_target_never_starts_a_download() {
        let (mut entry, _) = example();
        entry.name = "Example".into();
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path()).unwrap();
        lib.save("example.js", "/**name: Example\nversion: 0*/", None)
            .unwrap();
        let previous = asm_core::index::Index::default()
            .local_listing(&lib)
            .unwrap()
            .remove(0);
        std::fs::remove_file(tmp.path().join("example.js")).unwrap();
        for action in [Action::Update, Action::UpdateInstall] {
            let receipt = transfer(
                &entry,
                action,
                Some(previous.clone()),
                || Ok(tmp.path().into()),
                async { panic!("missing file triggered download") },
                async |_, _, _| panic!("missing file triggered installation"),
            )
            .await
            .unwrap();
            assert!(matches!(receipt, Receipt::MissingLocal));
            assert!(lib.list().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn mixed_batch_continues_after_each_failure_and_reports_saved_files() {
        use asm_core::community::updates::{Outcome, Update, apply_batch};
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path()).unwrap();
        let names = ["dirty", "network", "disk", "bridge", "existing", "success"];
        for name in names {
            lib.save(
                &format!("{name}.js"),
                &format!("/**name: {name}\nversion: 0*/\nold();"),
                None,
            )
            .unwrap();
        }
        let rows = asm_core::index::Index::default()
            .local_listing(&lib)
            .unwrap();
        let batch = names.map(|name| Update {
            previous: rows
                .iter()
                .find(|row| row.info.name == name)
                .unwrap()
                .clone(),
            next: Entry {
                name: name.into(),
                version: "1".into(),
                ..Default::default()
            },
        });
        let result = apply_batch(
            batch.into(),
            |i, item| {
                assert_eq!(names[i], item.next.name);
                i != 0
            },
            async |update| {
                let name = update.next.name.as_str();
                assert_ne!(name, "dirty");
                transfer(
                    &update.next,
                    Action::UpdateInstall,
                    Some(update.previous),
                    || {
                        if name == "disk" {
                            Err("offline".into())
                        } else {
                            Ok(tmp.path().into())
                        }
                    },
                    async {
                        assert_ne!(name, "disk");
                        if name == "network" {
                            Err("timeout".into())
                        } else {
                            Ok("new();".into())
                        }
                    },
                    async |_, _, _| match name {
                        "bridge" => Err("disconnected".into()),
                        "existing" => Ok(false),
                        "success" => Ok(true),
                        _ => panic!("unexpected installation"),
                    },
                )
                .await
            },
        )
        .await;
        let expected = [
            Outcome::Unsaved,
            Outcome::DownloadFailed("timeout".into()),
            Outcome::SaveFailed("offline".into()),
            Outcome::InstallFailed("disconnected".into()),
            Outcome::AlreadyInstalled,
            Outcome::Installed,
        ];
        assert_eq!(result.len(), names.len());
        for (i, ((file, outcome), expected)) in result.into_iter().zip(expected).enumerate() {
            assert_eq!(file, format!("{}.js", names[i]));
            assert_eq!(outcome, expected);
            let backup = tmp.path().join(format!("{file}.bak"));
            let code = lib.read(&file).unwrap();
            if i < 3 {
                assert!(!backup.exists());
                assert!(code.ends_with("old();"));
            } else {
                assert!(std::fs::read_to_string(backup).unwrap().ends_with("old();"));
                assert!(code.ends_with("new();"));
            }
        }
    }

    #[tokio::test]
    async fn file_created_during_transfer_is_preserved() {
        let (mut entry, _) = example();
        entry.name = "Example".into();
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("example.js");
        let result = transfer(
            &entry,
            Action::Install,
            None,
            || Ok(tmp.path().into()),
            async {
                std::fs::write(&file, "user edit").unwrap();
                Ok("download".into())
            },
            async |_, _, _| panic!("conflicting install"),
        )
        .await
        .unwrap();
        assert!(matches!(result, Receipt::LocalFailure(_)));
        assert_eq!(std::fs::read_to_string(file).unwrap(), "user edit");
    }

    #[tokio::test]
    async fn offline_or_switched_library_never_receives_a_download() {
        let (entry, _) = example();
        let offline = transfer(
            &entry,
            Action::Save,
            None,
            || Err("offline".into()),
            async { panic!("release request for unavailable library") },
            async |_, _, _| panic!("unexpected install"),
        )
        .await
        .unwrap();
        assert!(matches!(offline, Receipt::LocalFailure(e) if e == "offline"));

        let original = tempfile::tempdir().unwrap();
        let replacement = tempfile::tempdir().unwrap();
        let active = std::cell::Cell::new(original.path());
        let switched = transfer(
            &entry,
            Action::Install,
            None,
            || Ok(active.get().to_owned()),
            async {
                active.set(replacement.path());
                Ok("ok".into())
            },
            async |_, _, _| panic!("unexpected install"),
        )
        .await
        .unwrap();
        assert!(matches!(switched, Receipt::LocalFailure(_)));
        for dir in [original, replacement] {
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[tokio::test]
    async fn concurrent_statistics_and_availability_share_one_index_until_download() {
        use std::cell::Cell;
        let service = Service::default();
        let requests = Cell::new(0);
        let load = async || {
            let mut cache = service.cache.lock().await;
            cache
                .statistics(Instant::now(), async {
                    requests.set(requests.get() + 1);
                    tokio::task::yield_now().await;
                    Some(example().1)
                })
                .await
                .unwrap()
        };
        let (first, second) = tokio::join!(load(), load());
        assert_eq!(requests.get(), 1);
        assert_eq!(first["test"].counts, second["test"].counts);
        let cache = service.cache.lock().await;
        let index = &cache.index.as_ref().unwrap().1;
        let entry = example().0;
        let unknown = Entry {
            id: "unknown".into(),
            ..entry.clone()
        };
        let mut rows = [entry, unknown];
        index.annotate(&mut rows);
        assert!(rows[0].problem.is_none());
        assert_eq!(rows[1].problem, Some(Problem::Missing));
        assert_eq!(requests.get(), 1);
        let code = read(&rows[0], index.lookup(&rows[0]), |url| {
            assert_eq!(url, format!("https://github.com/JiriKrblich/Affinity-Community-Scripts/releases/download/scripts-{}/test-v1.js", "a".repeat(40)));
            requests.set(requests.get() + 1);
            ready(Ok(b"ok".to_vec()))
        }).await.unwrap();
        assert_eq!(code, "ok");
        assert_eq!(requests.get(), 2);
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
        let mismatch = read(&e, index.lookup(&e), |url| {
            ready(if url == e.download_url {
                Ok(b"bad".to_vec())
            } else {
                Err("offline".into())
            })
        })
        .await
        .unwrap_err();
        assert!(mismatch.contains("checksum"));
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
            read(&e, None, |url| {
                assert_eq!(url, e.download_url);
                ready(Ok(b"custom".to_vec()))
            })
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
