use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt::Write;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Topic {
    pub title: String,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: String,
    pub captured_at: String,
    pub topics: Vec<Topic>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hit {
    pub title: String,
    pub line: usize,
    pub snippet: String,
}

pub fn valid_title(s: &str) -> bool {
    let Some(path) = s.strip_suffix(".json").or_else(|| s.strip_suffix(".js")) else {
        return false;
    };
    path.split('/').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    })
}
pub fn valid_version(s: &str) -> bool {
    let count = s.split('.').count();
    (2..=5).contains(&count)
        && s.split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}
pub fn usable(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && !s.get(..5).is_some_and(|p| {
            p.eq_ignore_ascii_case("error")
                && s[5..].starts_with(|c: char| c == ':' || c.is_whitespace())
        })
}
pub fn names(raw: &str) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let names: Vec<_> = raw
        .split([',', '\n'])
        .map(str::trim)
        .filter(|s| valid_title(s) && seen.insert(*s))
        .map(str::to_owned)
        .collect();
    if !usable(raw) || names.is_empty() {
        return Err("Affinity did not return valid SDK topics".into());
    }
    Ok(names)
}
impl Snapshot {
    pub fn valid(&self) -> bool {
        let mut seen = HashSet::new();
        valid_version(&self.version)
            && !self.topics.is_empty()
            && self
                .topics
                .iter()
                .all(|t| valid_title(&t.title) && usable(&t.content) && seen.insert(&t.title))
    }
    pub fn search(&self, query: &str) -> Vec<Hit> {
        let q = query.trim().to_lowercase();
        let mut hits = Vec::new();
        if q.is_empty() {
            return hits;
        }
        for t in &self.topics {
            let mut found = 0;
            for (i, line) in t.content.lines().enumerate() {
                if (i == 0 && t.title.to_lowercase().contains(&q))
                    || line.to_lowercase().contains(&q)
                {
                    hits.push(Hit {
                        title: t.title.clone(),
                        line: i + 1,
                        snippet: line.trim().chars().take(220).collect(),
                    });
                    found += 1;
                    if hits.len() == 30 {
                        return hits;
                    }
                    if found == 3 {
                        break;
                    }
                }
            }
        }
        hits
    }
    pub fn markdown(&self) -> String {
        let mut md = format!(
            "# Affinity SDK {}\n\nCaptured: {}\n\nSource: Affinity MCP SDK documentation\n",
            self.version, self.captured_at
        );
        for t in &self.topics {
            let fence = "`".repeat(
                3.max(
                    1 + t
                        .content
                        .split(|c| c != '`')
                        .map(str::len)
                        .max()
                        .unwrap_or_default(),
                ),
            );
            let syntax = if t.title.ends_with(".json") {
                "json"
            } else {
                "js"
            };
            writeln!(
                &mut md,
                "\n## {}\n\n{fence}{syntax}\n{}\n{fence}",
                t.title, t.content
            )
            .unwrap();
        }
        md
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod cache {
    use super::*;
    use std::path::Path;
    const FILE: &str = "sdk_docs_snapshot.json";
    pub fn load(root: &Path) -> Option<Snapshot> {
        let path = root.join(FILE);
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let result: Snapshot = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        result.valid().then_some(result)
    }
    pub fn publish(root: &Path, expected: &[String], snapshot: &Snapshot) -> Result<(), String> {
        if !snapshot.valid() || !snapshot.topics.iter().map(|t| &t.title).eq(expected) {
            return Err("Incomplete SDK snapshot".into());
        }
        crate::profile::atomic_json(&root.join(FILE), snapshot).map_err(|e| e.to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render(content: &str) -> String {
    // MCP currently serves plain JSLib and JSON. Preserve their indentation,
    // operators and comments even if they contain Markdown punctuation.
    let first = content.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if !first.starts_with("# ") && !first.starts_with("## ") && !first.starts_with("```") {
        let escaped = content
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        return format!("<pre><code>{escaped}</code></pre>");
    }
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
    // Never pass SDK HTML or remote resource requests into the privileged webview.
    let events = Parser::new_ext(
        content,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .filter_map(|event| match event {
        Event::Html(text) | Event::InlineHtml(text) => Some(Event::Text(text)),
        Event::Start(Tag::Link { .. } | Tag::Image { .. })
        | Event::End(TagEnd::Link | TagEnd::Image) => None,
        other => Some(other),
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Snapshot {
        Snapshot {
            version: "3.1.0".into(),
            captured_at: "2026-10-30T00:00:00.000Z".into(),
            topics: vec![Topic {
                title: "nodes.js".into(),
                content: "class Node {\r\n addPoint(x, y) {}\r\n}".into(),
            }],
        }
    }
    #[test]
    fn raw_js_is_displayed_verbatim() {
        assert_eq!(
            render("const x = '<img>';\n  // **value**"),
            "<pre><code>const x = '&lt;img&gt;';\n  // **value**</code></pre>"
        );
    }
    #[test]
    fn topic_paths_and_errors() {
        assert_eq!(
            names(
                "preamble, nodes.js, examples/addPoints.js, nodes.js, ../bad.js, data.json, /abs.js"
            )
            .unwrap(),
            ["nodes.js", "examples/addPoints.js", "data.json"]
        );
        assert!(names("error: topics, nodes.js").is_err());
        assert!(names("preamble").is_err());
        assert!(!valid_title("a//b.js"));
        assert!(!valid_title("x.js?path"));
        assert!(!valid_version("../bad"));
        assert!(!usable(" Error: missing"));
    }
    #[test]
    fn search_limits_and_fences() {
        let mut s = sample();
        assert_eq!(
            s.search(" addPOINT "),
            [Hit {
                title: "nodes.js".into(),
                line: 2,
                snippet: "addPoint(x, y) {}".into()
            }]
        );
        assert_eq!(s.search("nodes.js")[0].line, 1);
        assert!(s.search(" ").is_empty());
        assert!(s.markdown().starts_with("# Affinity SDK 3.1.0\n"));
        assert!(s.markdown().contains("## nodes.js\n\n```js"));
        for i in 0..15 {
            s.topics.push(Topic {
                title: format!("test{i}.json"),
                content: "```\nabc\nabc\nabc\nabc".into(),
            })
        }
        assert!(s.markdown().contains("````json"));
        let hits = s.search("abc");
        assert_eq!(hits.len(), 30);
        assert_eq!(hits[3].title, "test1.json");
    }
    #[test]
    #[ignore = "read-only legacy Electron SDK cache"]
    fn legacy_snapshot() {
        let path = std::path::PathBuf::from(std::env::var_os("ASM_LEGACY_SDK_ROOT").unwrap());
        let s = cache::load(&path).unwrap();
        assert!(s.valid());
        assert!(!s.search("nodes.js").is_empty());
        let source: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path.join("sdk_docs_snapshot.json")).unwrap())
                .unwrap();
        let version = source["version"].as_str().unwrap();
        assert_eq!(s.version, version);
        let markdown = s.markdown();
        assert_eq!(
            markdown.lines().next().unwrap(),
            format!("# Affinity SDK {version}")
        );
        assert!(markdown.contains("## nodes.js"));
        println!("{} · {} topics", s.version, s.topics.len());
    }
    #[test]
    fn partial_refresh_never_discards_complete_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let mut s = sample();
        cache::publish(root.path(), &["nodes.js".into()], &s).unwrap();
        s.version = "3.2".into();
        assert!(
            cache::publish(root.path(), &["nodes.js".into(), "missing.js".into()], &s).is_err()
        );
        s.topics[0].content = "Error: disconnected".into();
        assert!(cache::publish(root.path(), &["nodes.js".into()], &s).is_err());
        assert_eq!(cache::load(root.path()).unwrap(), sample());
    }
}

#[cfg(test)]
#[test]
fn markdown_keeps_code_and_strips_active_content() {
    let html = render(
        "# SDK\n\n<script>alert(1)</script>\n\n[reference](https://example.org) ![image](https://example.org/a.png)\n\n```js\na < b\n```",
    );
    assert!(html.contains("<h1>SDK</h1>"));
    assert!(html.contains("a &lt; b"));
    assert!(html.contains("reference"));
    for forbidden in ["<script", "<img", "href=", "src="] {
        assert!(!html.contains(forbidden))
    }
}
