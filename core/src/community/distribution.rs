use super::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub const INDEX_URL: &str = "https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/distribution/distribution.json";
const RAW: &str = "https://raw.githubusercontent.com/JiriKrblich/Affinity-Community-Scripts/main/";
pub const RELEASE_PREFIX: &str =
    "https://github.com/JiriKrblich/Affinity-Community-Scripts/releases/download/";

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    entries: Vec<Record>,
}
#[derive(Deserialize)]
struct Record {
    id: String,
    version: String,
    url: String,
    tag: String,
    sha256: String,
    #[serde(flatten)]
    stats: Counts,
}
#[derive(Deserialize)]
struct Pin {
    version: String,
    path: String,
    sha256: String,
}

#[derive(Clone, Debug)]
pub struct Asset {
    version: String,
    url: String,
    sha256: String,
    pub release: Option<String>,
    pub stats: Option<Counts>,
}
impl Asset {
    pub fn verify(&self, bytes: &[u8]) -> Result<(), String> {
        if format!("{:x}", Sha256::digest(bytes)) != self.sha256 {
            return Err("Script checksum mismatch. Download stopped.".into());
        }
        Ok(())
    }
}
pub struct Index(HashMap<String, Asset>);
fn part(value: &str) -> bool {
    value
        .as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}
fn path_ok(url: &str) -> bool {
    url.strip_prefix(RAW)
        .and_then(|v| v.strip_prefix("scripts/"))
        .and_then(|v| v.strip_suffix(".js"))
        .is_some_and(part)
}
impl Index {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let manifest: Manifest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if manifest.schema != 1 {
            return Err("Unsupported distribution schema".into());
        }
        let mut map = HashMap::new();
        for Record {
            id,
            version,
            url,
            tag,
            sha256,
            stats,
        } in manifest.entries
        {
            if !part(&id)
                || !part(&version)
                || !path_ok(&url)
                || !hex(&sha256, 64)
                || !tag.strip_prefix("scripts-").is_some_and(|v| hex(v, 40))
                || stats.week > stats.month
                || stats.month > stats.downloads
                || stats.downloads > 9_007_199_254_740_991
                || map.contains_key(&id)
            {
                return Err("Invalid distribution entry".into());
            }
            let release = Some(format!("{RELEASE_PREFIX}{tag}/{id}-v{version}.js"));
            map.insert(
                id,
                Asset {
                    version,
                    url,
                    sha256,
                    release,
                    stats: Some(stats),
                },
            );
        }
        Ok(Self(map))
    }
    pub fn bundled() -> Result<Self, String> {
        let pins: HashMap<String, Pin> =
            serde_json::from_str(include_str!("../../../community-checksums.json"))
                .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        for (
            id,
            Pin {
                version,
                path,
                sha256,
            },
        ) in pins
        {
            let url = format!("{RAW}{path}");
            if !part(&id) || !part(&version) || !path_ok(&url) || !hex(&sha256, 64) {
                return Err("Invalid bundled distribution".into());
            }
            map.insert(
                id,
                Asset {
                    version,
                    url,
                    sha256,
                    release: None,
                    stats: None,
                },
            );
        }
        Ok(Self(map))
    }
    pub fn lookup(&self, entry: &Entry) -> Option<&Asset> {
        if entry.source != DEFAULT_REPO || entry.problem.is_some() {
            return None;
        }
        self.0
            .get(&entry.id)
            .filter(|a| a.version == entry.version && a.url == entry.download_url)
    }
    pub fn statistics(&self) -> Snapshot {
        self.0
            .iter()
            .filter_map(|(id, asset)| {
                Some((
                    id.clone(),
                    Statistics {
                        counts: asset.stats.clone()?,
                        version: asset.version.clone(),
                        url: asset.url.clone(),
                    },
                ))
            })
            .collect()
    }
    pub fn annotate(&self, entries: &mut [Entry]) {
        for e in entries.iter_mut().filter(|e| e.source == DEFAULT_REPO) {
            if e.problem == Some(Problem::Missing) {
                e.problem = None;
            }
            e.stats = None;
            if e.problem.is_some() {
                continue;
            }
            if let Some(asset) = self.lookup(e) {
                e.stats = asset.stats.clone();
            } else {
                e.problem = Some(Problem::Missing);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn record() -> serde_json::Value {
        json!({"id":"test","version":"1","url":format!("{RAW}scripts/test.js"),"tag":format!("scripts-{}","a".repeat(40)),"sha256":format!("{:x}",Sha256::digest(b"ok")),"downloads":12,"week":2,"month":7})
    }
    fn parse(rows: serde_json::Value) -> Result<Index, String> {
        Index::parse(json!({"schema":1,"entries":rows}).to_string().as_bytes())
    }
    #[test]
    fn integrity_and_provenance() {
        let index = parse(json!([record()])).unwrap();
        let mut entry = Entry {
            id: "test".into(),
            source: DEFAULT_REPO.into(),
            version: "1".into(),
            download_url: format!("{RAW}scripts/test.js"),
            ..Default::default()
        };
        let asset = index.lookup(&entry).unwrap();
        assert_eq!(
            asset.release,
            Some(format!(
                "{RELEASE_PREFIX}scripts-{}/test-v1.js",
                "a".repeat(40)
            ))
        );
        assert!(asset.verify(b"ok").is_ok());
        assert!(asset.verify(b"bad").is_err());
        index.annotate(std::slice::from_mut(&mut entry));
        let snapshot = index.statistics();
        let counts = Counts {
            downloads: 12,
            week: 2,
            month: 7,
        };
        assert_eq!(entry.stats.as_ref(), Some(&counts));
        assert_eq!(entry.refreshed_counts(&snapshot), Some(counts));
        entry.problem = Some(Problem::Duplicate);
        assert_eq!(entry.refreshed_counts(&snapshot), None);
        entry.problem = None;
        entry.source = "custom".into();
        assert!(index.lookup(&entry).is_none());
        assert_eq!(entry.refreshed_counts(&snapshot), None);
        entry.source = DEFAULT_REPO.into();
        entry.version = "2".into();
        assert!(index.lookup(&entry).is_none());
        assert_eq!(entry.refreshed_counts(&snapshot), None);
        entry.version = "1".into();
        entry.download_url.push('x');
        assert!(index.lookup(&entry).is_none());
        assert_eq!(entry.refreshed_counts(&snapshot), None);
    }
    #[test]
    fn malformed_index() {
        assert!(parse(json!([record(), record()])).is_err());
        for (key, value) in [
            ("tag", json!("../../x")),
            ("id", json!("../x")),
            ("week", json!(8)),
            ("downloads", json!(5)),
            ("month", json!(-1)),
            ("url", json!(format!("{RAW}scripts/../x.js"))),
            ("sha256", json!("abc")),
        ] {
            let mut item = record();
            item[key] = value;
            assert!(parse(json!([item])).is_err());
        }
    }
    #[test]
    fn no_invented_stats_and_no_fallback_after_removal() {
        let baseline = Index::bundled().unwrap();
        let (id, asset) = baseline.0.iter().next().unwrap();
        let mut item = Entry {
            source: DEFAULT_REPO.into(),
            id: id.clone(),
            download_url: asset.url.clone(),
            version: asset.version.clone(),
            ..Default::default()
        };
        baseline.annotate(std::slice::from_mut(&mut item));
        assert!(item.stats.is_none() && item.problem.is_none());
        assert!(baseline.lookup(&item).unwrap().release.is_none());
        parse(json!([]))
            .unwrap()
            .annotate(std::slice::from_mut(&mut item));
        assert_eq!(item.problem, Some(Problem::Missing));
    }
    #[test]
    #[ignore = "requires ASM_CATALOG_DIR and ASM_DISTRIBUTION_INDEX"]
    fn real_snapshot() {
        use std::{fs, path::PathBuf};
        let root = PathBuf::from(std::env::var_os("ASM_CATALOG_DIR").unwrap());
        let index =
            Index::parse(&fs::read(std::env::var_os("ASM_DISTRIBUTION_INDEX").unwrap()).unwrap())
                .unwrap();
        let mut rows = registry::parse(
            DEFAULT_REPO,
            &fs::read(root.join("registry.json")).unwrap(),
            &fs::read(root.join("featured.json")).unwrap(),
        )
        .unwrap();
        index.annotate(&mut rows);
        let mut verified = 0;
        for entry in &rows {
            if let Some(asset) = index.lookup(entry) {
                let bytes = fs::read(root.join(asset.url.strip_prefix(RAW).unwrap())).unwrap();
                asset.verify(&bytes).unwrap();
                verified += 1;
            }
        }
        assert!(verified > 0);
        println!(
            "{} catalog rows, {} verified, {} featured",
            rows.len(),
            verified,
            rows.iter().filter(|e| e.featured).count()
        );
    }
}
