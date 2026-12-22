use super::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use url::Url;

pub fn https(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some())
    .then_some(url)
}
pub fn normalize(input: &str) -> Result<String, String> {
    let invalid = "Expected a GitHub repository or raw registry URL";
    let url = https(input.trim()).ok_or(invalid)?;
    let parts: Vec<_> = url.path_segments().ok_or(invalid)?.collect();
    if url.port().is_some() || parts.len() < 2 || parts[0].is_empty() || parts[1].is_empty() {
        return Err(invalid.into());
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if ![owner, repo].iter().all(|v| {
        !v.is_empty()
            && v.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    }) {
        return Err(invalid.into());
    }
    let raw = match url.host_str() {
        Some("github.com") => format!(
            "https://raw.githubusercontent.com/{owner}/{repo}/refs/heads/main/registry.json"
        ),
        Some("raw.githubusercontent.com") if parts.len() >= 4 && url.path().ends_with(".json") => {
            url.to_string()
        }
        _ => return Err(invalid.into()),
    };
    if owner.eq_ignore_ascii_case("JiriKrblich")
        && repo.eq_ignore_ascii_case("Affinity-Community-Scripts")
        && (url.host_str() == Some("github.com")
            || matches!(
                &parts[2..],
                ["main", "registry.json"] | ["refs", "heads", "main", "registry.json"]
            ))
    {
        return Ok(DEFAULT_REPO.into());
    }
    Ok(raw)
}

fn featured_ids(data: &Value) -> HashSet<&str> {
    data.as_array()
        .or_else(|| data["featured"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().or_else(|| v["id"].as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}
pub fn parse(source: &str, registry: &[u8], featured: &[u8]) -> Result<Vec<Entry>, String> {
    let url = https(source).ok_or("Invalid registry URL")?;
    let data: Value = serde_json::from_slice(registry).map_err(|e| e.to_string())?;
    let scripts = data["scripts"].as_array().ok_or("Missing scripts array")?;
    let featured: Value = serde_json::from_slice(featured).unwrap_or_default();
    let ids = featured_ids(&featured);
    let mut counts = HashMap::new();
    for row in scripts {
        if let Some(id) = row["id"].as_str() {
            *counts.entry(id).or_insert(0usize) += 1;
        }
    }
    Ok(scripts
        .iter()
        .map(|row| {
            let get = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
            let id = get("id");
            let download_url = get("download_url");
            let problem = if id.trim().is_empty() {
                Some(Problem::Invalid)
            } else if counts.get(id.as_str()).copied().unwrap_or_default() > 1 {
                Some(Problem::Duplicate)
            } else if !https(&download_url)
                .is_some_and(|u| u.path().to_ascii_lowercase().ends_with(".js"))
            {
                Some(Problem::Invalid)
            } else {
                None
            };
            let image = ["image", "image_url", "preview_image", "screenshot"]
                .into_iter()
                .filter_map(|k| row[k].as_str())
                .find(|s| !s.is_empty())
                .and_then(|v| url.join(v).ok())
                .filter(|v| v.scheme() == "https")
                .map(String::from)
                .unwrap_or_default();
            let name = get("name");
            Entry {
                source: source.into(),
                featured: ids.contains(id.as_str()),
                name: if name.is_empty() { id.clone() } else { name },
                id,
                description: get("description"),
                author: get("author"),
                contributors: get("contributors"),
                email: get("email"),
                homepage: get("url"),
                version: get("version"),
                category: get("category"),
                download_url,
                image,
                problem,
                stats: None,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_before_fetch_and_ignore_spoofed_source() {
        let src = "https://raw.githubusercontent.com/a/b/main/registry.json";
        let data=br#"{"scripts":[{"id":"a","_source":"official","download_url":"https://example.org/a.js","screenshot":"art/test.png"},{"id":"b"},{"id":"b"},{"id":null},{"id":"bad","download_url":"http://example.org/a.js"}]}"#;
        let entries = parse(src, data, br#"{"featured":[{"id":" a "}]}"#).unwrap();
        assert_eq!(entries[0].source, src);
        assert_eq!(
            entries[0].image,
            "https://raw.githubusercontent.com/a/b/main/art/test.png"
        );
        assert!(entries[0].featured);
        assert_eq!(
            entries.into_iter().map(|e| e.problem).collect::<Vec<_>>(),
            [
                None,
                Some(Problem::Duplicate),
                Some(Problem::Duplicate),
                Some(Problem::Invalid),
                Some(Problem::Invalid)
            ]
        );
        assert!(
            parse(src, data, b"bad")
                .unwrap()
                .iter()
                .all(|e| !e.featured)
        );
        assert!(parse(src, data, br#"["a"]"#).unwrap()[0].featured);
        assert!(parse(src, b"{}", b"").is_err());
    }
    #[test]
    fn github_sources() {
        assert_eq!(
            normalize("https://github.com/JiriKrblich/Affinity-Community-Scripts.git").unwrap(),
            DEFAULT_REPO
        );
        assert_eq!(
            normalize("https://github.com/a/b").unwrap(),
            "https://raw.githubusercontent.com/a/b/refs/heads/main/registry.json"
        );
        assert!(normalize("https://fakegithub.com/a/b").is_err());
        assert!(normalize("https://github.com@other.example/a/b").is_err());
    }
}
