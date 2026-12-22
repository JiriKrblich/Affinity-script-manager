use super::{Bridge, Result, text};
use asm_core::api::{Scan, Status, parser};
use asm_core::docs::{self, Snapshot, Topic};
use serde_json::json;

impl Bridge {
    pub async fn scan_compatibility(&self, status: &Status) -> Result<Scan> {
        let mut report = Scan::default();
        if !status.changes.iter().any(|c| c.kind != "added") {
            return Ok(report);
        }
        for title in self.titles().await? {
            if title == "{}" {
                continue;
            }
            let result = self
                .read(&title)
                .await
                .and_then(|code| parser::affected(&code, &status.changes));
            match result {
                Ok(calls) if !calls.is_empty() => report.scripts.push((title, calls)),
                Err(_) => report.failed += 1,
                _ => (),
            }
        }
        Ok(report)
    }

    pub async fn sdk_version(&self) -> Result<String> {
        let output=self.execute("const { Application } = require('/application.js'); console.log(Application.shortVersion);").await?;
        let version = output.trim();
        if !docs::valid_version(version) {
            return Err("Affinity did not return a usable version".into());
        }
        Ok(version.to_owned())
    }
    pub async fn sdk_titles(&self) -> Result<Vec<String>> {
        let reply = self.call("list_sdk_documentation", json!({})).await?;
        docs::names(&text(&reply))
    }
    pub async fn sdk_topic(&self, title: &str) -> Result<String> {
        if !docs::valid_title(title) {
            return Err("Invalid documentation topic".into());
        }
        let result = self
            .call("read_sdk_documentation_topic", json!({"filename":title}))
            .await?;
        let content = text(&result);
        if !docs::usable(&content) {
            return Err(format!("Affinity could not load {title}"));
        }
        Ok(content)
    }
    pub async fn sdk_snapshot(
        &self,
        version: &str,
        titles: &[String],
        progress: impl Fn(usize, usize),
    ) -> Result<Snapshot> {
        let mut topics = Vec::with_capacity(titles.len());
        for title in titles {
            let mut result = self.sdk_topic(title).await;
            for _ in 1..3 {
                if result.is_ok() {
                    break;
                }
                result = self.sdk_topic(title).await;
            }
            topics.push(Topic {
                title: title.clone(),
                content: result.map_err(|e| format!("{title}: {e}"))?,
            });
            progress(topics.len(), titles.len());
        }
        if self.sdk_version().await? != version {
            return Err("Affinity version changed while loading documentation".into());
        }
        Ok(Snapshot {
            version: version.into(),
            captured_at: String::new(),
            topics,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reject_paths_without_connecting() {
        assert!(
            Bridge::default()
                .sdk_topic("../bad.js")
                .await
                .unwrap_err()
                .contains("Invalid")
        );
    }
    #[tokio::test]
    #[ignore = "requires running Affinity"]
    async fn live_sdk() {
        let bridge = Bridge::default();
        let version = bridge.sdk_version().await.unwrap();
        let titles = bridge.sdk_titles().await.unwrap();
        assert!(titles.iter().any(|t| t == "nodes.js"));
        let content = bridge.sdk_topic("nodes.js").await.unwrap();
        println!(
            "SDK {version}, {} topics, nodes.js {} bytes",
            titles.len(),
            content.len()
        );
        assert!(!content.trim().is_empty());
    }
}
