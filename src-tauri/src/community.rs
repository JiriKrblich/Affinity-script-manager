use asm_core::ipc::CommandError;
pub mod download;
pub mod history;
use asm_core::{
    community::{
        Catalog, DEFAULT_REPO, Entry, Problem, RepoError, STATS_TTL, Snapshot,
        distribution::{INDEX_URL, Index},
        registry,
    },
    profile,
};
use futures_util::{StreamExt, stream};
use reqwest::{Client, Response, StatusCode};
use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};
use tauri::{AppHandle, State};
use tokio::sync::{Mutex, MutexGuard, watch};

const CATALOG_TTL: Duration = Duration::from_secs(45);

const RETRY: Duration = Duration::from_secs(30);
const TIMEOUT: Duration = Duration::from_secs(6);

pub struct Service {
    cache: Mutex<Cache>,
    changed: watch::Sender<()>,
}
impl Default for Service {
    fn default() -> Self {
        Self {
            cache: Mutex::default(),
            changed: watch::channel(()).0,
        }
    }
}

impl Service {
    fn change(&self, root: &Path, url: &str, remove: bool) -> Result<Vec<String>, String> {
        let list = change(root, url, remove)?;
        self.changed.send_replace(());
        Ok(list)
    }

    // Subscribe before reading the configuration. Dropping the obsolete load
    // releases the cache lock and stops outstanding custom repository probes.
    async fn catalog(
        &self,
        root: &Path,
        refresh: bool,
    ) -> Result<(Catalog, MutexGuard<'_, Cache>), String> {
        let mut changed = self.changed.subscribe();
        let repos = sources(root)?;
        tokio::select! {
            biased;
            _ = changed.changed() => Err("Repositories changed. Refresh Community.".into()),
            result = async {
                let mut cache = self.cache.lock().await;
                let catalog = cache.load(repos, refresh).await?;
                Ok((catalog, cache))
            } => result,
        }
    }
}
#[derive(Default)]
struct Cache {
    http: Option<Client>,
    catalog: Option<(Vec<String>, Instant, Catalog)>,
    index: Option<(Instant, Index)>,
    probes: HashMap<String, Instant>,
}
fn sources(root: &Path) -> Result<Vec<String>, String> {
    let config = profile::configuration(root).map_err(|e| e.to_string())?;
    serde_json::from_value(config["repositories"].clone()).map_err(|e| e.to_string())
}
fn change(root: &Path, url: &str, remove: bool) -> Result<Vec<String>, String> {
    let target = if remove {
        url.to_owned()
    } else {
        registry::normalize(url)?
    };
    if remove && target == DEFAULT_REPO {
        return Err("Cannot remove the default registry".into());
    }
    profile::update_configuration(root, |config| {
        let mut list: Vec<String> = serde_json::from_value(config["repositories"].clone())?;
        if remove {
            list.retain(|v| v != &target);
        } else if !list.contains(&target) {
            list.push(target);
        }
        config["repositories"] = serde_json::json!(list);
        Ok(list)
    })
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn repositories(app: AppHandle) -> Result<Vec<String>, CommandError> {
    sources(&crate::profiles::active(&app).map_err(CommandError::Profile)?)
        .map_err(CommandError::Catalog)
}
#[tauri::command]
pub fn change_repository(
    app: AppHandle,
    service: State<'_, Service>,
    url: String,
    remove: bool,
) -> Result<Vec<String>, CommandError> {
    service
        .change(
            &crate::profiles::active(&app).map_err(CommandError::Profile)?,
            &url,
            remove,
        )
        .map_err(CommandError::Catalog)
}
#[tauri::command]
pub async fn community_catalog(
    app: AppHandle,
    service: State<'_, Service>,
    refresh: bool,
) -> Result<Catalog, CommandError> {
    let root = crate::profiles::active(&app).map_err(CommandError::Profile)?;
    service
        .catalog(&root, refresh)
        .await
        .map(|(catalog, _)| catalog)
        .map_err(CommandError::Catalog)
}

async fn fetch_statistics(http: &Client) -> Option<Index> {
    json_file(http, INDEX_URL)
        .await
        .ok()
        .and_then(|b| Index::parse(&b).ok())
}

#[tauri::command]
pub async fn community_statistics(
    panels: State<'_, crate::jobs::Panels>,
    ticket: u32,
    service: State<'_, Service>,
) -> Result<Snapshot, CommandError> {
    panels
        .statistics
        .command(ticket, async {
            let mut cache = service.cache.lock().await;
            let http = cache.http().map_err(CommandError::Network)?;
            cache
                .statistics(Instant::now(), fetch_statistics(&http))
                .await
                .map_err(CommandError::Catalog)
        })
        .await
}

pub(crate) fn client() -> Result<Client, String> {
    Client::builder()
        .https_only(true)
        .user_agent(concat!(
            "Affinity-Script-Manager/",
            env!("CARGO_PKG_VERSION")
        ))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())
}
async fn bytes(mut response: Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut buffer = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if buffer.len() + chunk.len() > limit {
            return Err("Response too large".into());
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}
pub(crate) async fn json_file(http: &Client, url: &str) -> Result<Vec<u8>, RepoError> {
    let error = |reason: &str, detail: String| RepoError {
        source: url.to_string(),
        reason: reason.into(),
        detail,
    };
    let response = http.get(url).timeout(TIMEOUT).send().await.map_err(|e| {
        error(
            "unreachable",
            if e.is_timeout() {
                "Connection timed out".into()
            } else {
                e.without_url().to_string()
            },
        )
    })?;
    if !response.status().is_success() {
        return Err(error("unavailable", response.status().to_string()));
    }
    bytes(response, 8 * 1024 * 1024)
        .await
        .map_err(|e| error("unreachable", e))
}
async fn load_repo(http: &Client, source: &str) -> Result<Vec<Entry>, RepoError> {
    let invalid = |detail: String| RepoError {
        source: source.into(),
        reason: "invalid-json".into(),
        detail,
    };
    let url = registry::normalize(source).map_err(invalid)?;
    let featured = registry::https(&url)
        .unwrap()
        .join("featured.json")
        .map_err(|e| invalid(e.to_string()))?;
    let (registry, featured) =
        tokio::join!(json_file(http, &url), json_file(http, featured.as_str()));
    registry::parse(&url, &registry?, &featured.unwrap_or_default()).map_err(invalid)
}

enum Availability {
    Available,
    Missing,
    Unknown,
    Invalid,
}

async fn probe(http: &Client, url: &str) -> Availability {
    if registry::script_url(url).is_none() {
        return Availability::Invalid;
    }
    let Ok(mut response) = http.head(url).timeout(TIMEOUT).send().await else {
        return Availability::Unknown;
    };
    if matches!(
        response.status(),
        StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED
    ) {
        let Ok(next) = http
            .get(url)
            .header("Range", "bytes=0-0")
            .timeout(TIMEOUT)
            .send()
            .await
        else {
            return Availability::Unknown;
        };
        response = next;
    }
    match response.status() {
        StatusCode::NOT_FOUND | StatusCode::GONE => Availability::Missing,
        status if status.is_success() => Availability::Available,
        _ => Availability::Unknown,
    }
}

impl Cache {
    async fn check_custom<F: Future<Output = Availability> + Send>(
        &mut self,
        entries: &mut [Entry],
        now: Instant,
        check: impl Fn(String) -> F + Sync,
    ) {
        self.probes.retain(|_, expiry| *expiry > now);
        let checks = stream::iter(
            entries
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.source != DEFAULT_REPO
                        && e.problem.is_none()
                        && !self.probes.contains_key(&e.download_url)
                })
                .map(|(i, e)| {
                    let response = check(e.download_url.clone());
                    async move { (i, response.await) }
                })
                .collect::<Vec<_>>(),
        )
        .buffer_unordered(16)
        .collect::<Vec<_>>()
        .await;
        for (i, availability) in checks {
            let row = &mut entries[i];
            match availability {
                Availability::Available => {
                    self.probes
                        .insert(row.download_url.clone(), now + Duration::from_secs(300));
                }
                Availability::Missing => row.problem = Some(Problem::Missing),
                Availability::Invalid => row.problem = Some(Problem::Invalid),
                // A timeout or rate limit is not evidence in either direction.
                Availability::Unknown => (),
            }
        }
    }

    fn http(&mut self) -> Result<Client, String> {
        if self.http.is_none() {
            self.http = Some(client()?);
        }
        Ok(self.http.clone().unwrap())
    }
    fn expired(&self, now: Instant) -> bool {
        self.index.as_ref().is_none_or(|(expiry, _)| *expiry <= now)
    }

    async fn statistics(
        &mut self,
        now: Instant,
        fetch: impl Future<Output = Option<Index>>,
    ) -> Result<Snapshot, String> {
        if self.expired(now) {
            self.update_index(fetch.await)?;
        }
        Ok(self.index.as_ref().unwrap().1.statistics())
    }

    fn update_index(&mut self, latest: Option<Index>) -> Result<(), String> {
        let now = Instant::now();
        if let Some(index) = latest {
            self.index = Some((now + STATS_TTL, index));
        } else if let Some((deadline, _)) = &mut self.index {
            *deadline = now + RETRY;
        } else {
            self.index = Some((now + RETRY, Index::bundled()?));
        }
        Ok(())
    }
    async fn load(&mut self, repos: Vec<String>, refresh: bool) -> Result<Catalog, String> {
        let http = self.http()?;
        let client = &http;
        self.load_with(
            repos,
            refresh,
            fetch_statistics(client),
            |source| async move { load_repo(client, &source).await },
            |url| async move { probe(client, &url).await },
        )
        .await
    }

    async fn load_with<R, P>(
        &mut self,
        repos: Vec<String>,
        refresh: bool,
        statistics: impl Future<Output = Option<Index>>,
        registry: impl Fn(String) -> R,
        probe: impl Fn(String) -> P + Sync,
    ) -> Result<Catalog, String>
    where
        R: Future<Output = Result<Vec<Entry>, RepoError>>,
        P: Future<Output = Availability> + Send,
    {
        let now = Instant::now();
        let cached = self
            .catalog
            .as_ref()
            .filter(|(list, expiry, _)| !refresh && list == &repos && *expiry > now);
        let need_index = self.expired(now) || refresh;
        let fetch_index = async {
            if !need_index {
                return None;
            }
            statistics.await
        };
        let fetch_catalog = async {
            if let Some((_, _, catalog)) = cached {
                return catalog.clone();
            }
            let mut catalog = Catalog::default();
            let results = stream::iter(repos.iter().cloned().map(registry).collect::<Vec<_>>())
                .buffered(6)
                .collect::<Vec<_>>()
                .await;
            for result in results {
                match result {
                    Ok(rows) => catalog.entries.extend(rows),
                    Err(error) => catalog.errors.push(error),
                }
            }
            catalog
        };
        let (latest, mut catalog) = tokio::join!(fetch_index, fetch_catalog);
        let reused = cached.is_some();
        if need_index {
            self.update_index(latest)?;
        }
        self.index
            .as_ref()
            .unwrap()
            .1
            .annotate(&mut catalog.entries);
        if !reused {
            if refresh {
                self.probes.clear();
            }
            self.check_custom(&mut catalog.entries, now, probe).await;
        }
        let expiry = if reused {
            self.catalog.as_ref().unwrap().1
        } else if catalog.errors.is_empty() {
            Instant::now() + CATALOG_TTL
        } else {
            // A batch resolves every script against this catalog. Avoid retrying
            // an unavailable repository for every file in the same batch.
            Instant::now() + RETRY
        };
        self.catalog = Some((repos, expiry, catalog.clone()));
        Ok(catalog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn partial_catalog_is_reused_and_manual_refresh_rechecks_every_source() {
        use std::future::ready;
        let sources = vec!["first".to_string(), "second".to_string()];
        let row = |source: String| Entry {
            download_url: format!("https://raw.githubusercontent.com/user/repo/main/{source}.js"),
            source,
            ..Default::default()
        };
        let mut cache = Cache::default();
        let partial = cache
            .load_with(
                sources.clone(),
                false,
                ready(None),
                |source| {
                    ready(if source == "first" {
                        Ok(vec![row(source)])
                    } else {
                        Err(RepoError {
                            source,
                            reason: "unreachable".into(),
                            detail: "timeout".into(),
                        })
                    })
                },
                |_| ready(Availability::Available),
            )
            .await
            .unwrap();
        assert_eq!(partial.entries.len(), 1);
        assert_eq!(partial.entries[0].source, "first");
        assert_eq!(partial.errors[0].source, "second");
        let cached = cache
            .load_with(
                sources.clone(),
                false,
                async { panic!("retried index") },
                |_| async { panic!("retried registry") },
                |_| async { panic!("retried probe") },
            )
            .await
            .unwrap();
        assert_eq!(cached, partial);
        let fresh = cache
            .load_with(
                sources,
                true,
                ready(None),
                |source| ready(Ok(vec![row(source)])),
                |url| {
                    ready(if url.ends_with("/first.js") {
                        Availability::Missing
                    } else {
                        Availability::Available
                    })
                },
            )
            .await
            .unwrap();
        assert!(fresh.errors.is_empty());
        assert_eq!(fresh.entries.len(), 2);
        assert_eq!(fresh.entries[0].problem, Some(Problem::Missing));
        assert_eq!(fresh.entries[1].source, "second");
        assert_eq!(fresh.entries[1].problem, None);
    }

    #[tokio::test]
    async fn only_valid_custom_entries_are_probed_and_only_success_is_cached() {
        let source = "https://raw.githubusercontent.com/user/repo/main/registry.json";
        let registry = br#"{"scripts":[
            {"id":"ready","download_url":"https://raw.githubusercontent.com/user/repo/main/ready.js"},
            {"id":"later","download_url":"https://raw.githubusercontent.com/user/repo/main/later.js"},
            {"id":"duplicate"},{"id":"duplicate"},{"id":""},{"id":"bad","download_url":"https://example.org/a.txt"}
        ]}"#;
        let fresh = || {
            let mut rows = registry::parse(source, registry, b"").unwrap();
            rows.push(Entry {
                source: DEFAULT_REPO.into(),
                ..Default::default()
            });
            rows
        };
        let mut cache = Cache::default();
        let now = Instant::now();
        let mut rows = fresh();
        cache
            .check_custom(&mut rows, now, |url| async move {
                if url.ends_with("/ready.js") {
                    Availability::Available
                } else {
                    assert!(url.ends_with("/later.js"));
                    Availability::Missing
                }
            })
            .await;
        use Problem::*;
        assert_eq!(
            rows.iter().map(|r| r.problem.clone()).collect::<Vec<_>>(),
            [
                None,
                Some(Missing),
                Some(Duplicate),
                Some(Duplicate),
                Some(Invalid),
                Some(Invalid),
                None
            ]
        );
        let mut rows = fresh();
        cache
            .check_custom(&mut rows, now, |url| async move {
                assert!(url.ends_with("/later.js"));
                Availability::Unknown
            })
            .await;
        assert!(rows[1].problem.is_none());
        assert_eq!(cache.probes.len(), 1);
        cache
            .check_custom(&mut rows, now, |url| async move {
                assert!(url.ends_with("/later.js"));
                Availability::Available
            })
            .await;
        assert_eq!(cache.probes.len(), 2);
        cache
            .check_custom(&mut rows, now, |_| async { panic!("cached") })
            .await;
        cache
            .check_custom(&mut rows, now + Duration::from_secs(300), |_| async {
                Availability::Missing
            })
            .await;
        assert_eq!(rows[0].problem, Some(Missing));
        assert_eq!(rows[1].problem, Some(Missing));
    }

    #[tokio::test]
    async fn committed_repository_change_cancels_waiting_loads_only() {
        let service = Service::default();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lock = service.cache.lock().await;
        let mut load = Box::pin(service.catalog(root, false));
        // Poll while the cache is occupied, without making any network request.
        assert!(futures_util::poll!(&mut load).is_pending());
        assert!(service.change(root, DEFAULT_REPO, true).is_err());
        assert!(futures_util::poll!(&mut load).is_pending());
        let list = service
            .change(root, "https://github.com/user/repo", false)
            .unwrap();
        assert_eq!(list.len(), 2);
        assert!(matches!(
            futures_util::poll!(&mut load),
            std::task::Poll::Ready(Err(_))
        ));
        let mut next = Box::pin(service.catalog(root, true));
        assert!(futures_util::poll!(&mut next).is_pending());
        assert_eq!(
            service.change(root, &list[1], true).unwrap(),
            [DEFAULT_REPO]
        );
        assert!(matches!(
            futures_util::poll!(&mut next),
            std::task::Poll::Ready(Err(_))
        ));
        drop(lock);
    }

    #[test]
    fn persist_sources_without_losing_favorites() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        profile::toggle(root, "Example").unwrap();
        let list = change(root, "https://github.com/user/repo.git", false).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(
            change(root, "https://github.com/user/repo", false).unwrap(),
            list
        );
        assert!(change(root, DEFAULT_REPO, true).is_err());
        assert_eq!(change(root, &list[1], true).unwrap(), [DEFAULT_REPO]);
        assert_eq!(profile::favorites(root).unwrap(), ["example"]);
    }
    #[tokio::test]
    async fn statistics_refresh_at_expiry_and_survive_an_outage() {
        let index = |total| {
            let data = serde_json::json!({"schema":1,"entries":[{
                "id":"test","version":"1",
                "url":"https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/scripts/test.js",
                "tag":format!("scripts-{}", "a".repeat(40)), "sha256":"0".repeat(64),
                "downloads":total,"week":2,"month":7
            }]});
            Index::parse(&serde_json::to_vec(&data).unwrap()).unwrap()
        };
        let mut cache = Cache::default();
        assert_eq!(STATS_TTL, Duration::from_secs(900));
        let initial = cache
            .statistics(Instant::now(), async { Some(index(12)) })
            .await
            .unwrap();
        let expiry = cache.index.as_ref().unwrap().0;
        let cached = cache
            .statistics(expiry - Duration::from_millis(1), async {
                panic!("premature request")
            })
            .await
            .unwrap();
        assert_eq!(initial["test"].counts, cached["test"].counts);
        let fresh = cache
            .statistics(expiry, async { Some(index(15)) })
            .await
            .unwrap();
        assert_eq!(fresh["test"].counts.downloads, 15);
        let expiry = cache.index.as_ref().unwrap().0;
        let offline = cache.statistics(expiry, async { None }).await.unwrap();
        assert_eq!(offline["test"].counts, fresh["test"].counts);
        assert!(cache.catalog.is_none());
    }

    #[test]
    fn removal_survives_outage() {
        let mut cache = Cache::default();
        cache.update_index(None).unwrap();
        let entry=Entry{source:DEFAULT_REPO.into(),id:"helloworldexample".into(),version:"1.0".into(),download_url:"https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/scripts/helloworldexample.js".into(),..Default::default()};
        assert!(cache.index.as_ref().unwrap().1.lookup(&entry).is_some());
        cache
            .update_index(Some(Index::parse(br#"{"schema":1,"entries":[]}"#).unwrap()))
            .unwrap();
        assert!(
            cache
                .index
                .as_ref()
                .unwrap()
                .0
                .duration_since(Instant::now())
                > Duration::from_secs(890)
        );
        cache.update_index(None).unwrap();
        assert!(cache.index.as_ref().unwrap().1.lookup(&entry).is_none());
    }
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "read-only GitHub registry, features and statistics"]
    async fn live_catalog() {
        let mut cache = Cache::default();
        let sources = vec![
            DEFAULT_REPO.into(),
            "https://invalid.example/registry.json".into(),
        ];
        let response = cache.load(sources, false).await.unwrap();
        println!(
            "{} entries, {} featured, {} with counts, errors: {:?}",
            response.entries.len(),
            response.entries.iter().filter(|e| e.featured).count(),
            response
                .entries
                .iter()
                .filter(|e| e.stats.is_some())
                .count(),
            response.errors
        );
        assert_eq!(response.errors.len(), 1);
        assert!(response.entries.iter().any(|e| e.stats.is_some()));
        assert!(cache.probes.is_empty());
    }
}
