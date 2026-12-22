//! Single-flight client for Affinity's local MCP SSE transport.
use eventsource_stream::Eventsource;
use futures_util::{StreamExt, stream::BoxStream};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{sync::Mutex, time::timeout};

type Result<T> = std::result::Result<T, String>;
type Events = BoxStream<'static, Result<(String, String)>>;

#[derive(Default)]
pub struct Bridge(Mutex<Option<Session>>);

struct Session {
    http: Client,
    endpoint: Url,
    events: Events,
    next_id: u64,
    version: Option<String>,
}

fn endpoint(base: &Url, path: &str) -> Result<Url> {
    let url = base.join(path).map_err(|e| e.to_string())?;
    if base.origin() != url.origin() || !url.username().is_empty() || url.password().is_some() {
        return Err("Invalid MCP endpoint".into());
    }
    Ok(url)
}

impl Session {
    async fn connect() -> Result<Self> {
        let http = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| e.to_string())?;
        let mut last = String::new();
        for host in ["[::1]", "127.0.0.1"] {
            let base = Url::parse(&format!("http://{host}:6767/sse")).unwrap();
            match timeout(Duration::from_secs(5), Self::open(http.clone(), base)).await {
                Ok(Ok(s)) => return Ok(s),
                Ok(Err(e)) => last.push_str(&format!("{host} {e} ")),
                Err(_) => last = "MCP initialization timed out".into(),
            }
        }
        Err(last)
    }

    async fn open(http: Client, base: Url) -> Result<Self> {
        let response = http
            .get(base.clone())
            .header("Accept", "text/event-stream")
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?;
        let mut events = response
            .bytes_stream()
            .eventsource()
            .map(|r| r.map(|e| (e.event, e.data)).map_err(|e| e.to_string()))
            .boxed();
        let (kind, path) = events.next().await.ok_or("Missing MCP endpoint")??;
        if kind != "endpoint" {
            return Err("Expected endpoint event".into());
        }
        let mut s = Self {
            http,
            endpoint: endpoint(&base, path.trim())?,
            events,
            next_id: 0,
            version: None,
        };
        let info = s
            .request(
                "initialize",
                json!({
                    "protocolVersion":"2025-11-25","capabilities":{},
                    "clientInfo":{"name":"script-mgr-ui","version":env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        s.version = info["serverInfo"]["version"].as_str().map(str::to_owned);
        s.post(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await?;
        let preamble = s
            .request(
                "tools/call",
                json!({
                    "name":"read_sdk_documentation_topic","arguments":{"filename":"preamble"}
                }),
            )
            .await?;
        if preamble["isError"] == true {
            return Err(text(&preamble));
        }
        Ok(s)
    }

    async fn post(&mut self, body: Value) -> Result<()> {
        let status = self
            .http
            .post(self.endpoint.clone())
            .json(&body)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?
            .status();
        if !status.is_success() {
            return Err(format!("MCP HTTP {status}"));
        }
        Ok(())
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.post(json!({"jsonrpc":"2.0","method":method,"params":params,"id":id}))
            .await?;
        while let Some(event) = self.events.next().await {
            let (kind, data) = event?;
            if kind != "message" {
                continue;
            }
            let mut item: Value = serde_json::from_str(&data).map_err(|e| e.to_string())?;
            if item["id"] != id {
                continue;
            }
            if let Some(error) = item.get("error") {
                return Err(error.to_string());
            }
            return item
                .get_mut("result")
                .map(Value::take)
                .ok_or("Malformed MCP result".into());
        }
        Err("Affinity disconnected".into())
    }
}

impl Bridge {
    pub async fn titles(&self) -> Result<Vec<String>> {
        let list = self.call("list_library_scripts", json!({})).await?;
        let mut titles = Vec::new();
        for title in text(&list)
            .split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !titles.iter().any(|s| s == title) {
                titles.push(title.to_owned());
            }
        }
        Ok(titles)
    }

    pub async fn read(&self, title: &str) -> Result<String> {
        let code = text(
            &self
                .call("read_library_script", json!({"title":title}))
                .await?,
        );
        if code.is_empty() {
            return Err("Empty script".into());
        }
        Ok(code)
    }

    pub async fn execute(&self, code: &str) -> Result<String> {
        let result = self.call("execute_script", json!({"script":code})).await?;
        Ok(text(&result))
    }

    pub async fn preview(&self) -> Result<Option<String>> {
        let id=self.execute("const { Document } = require('/document'); console.log(Document.current ? Document.current.sessionUuid : '');").await?;
        let id = id.trim();
        if id.is_empty() {
            return Ok(None);
        }
        let result = self
            .call(
                "render_spread",
                json!({"document_session_uuid":id,"spread_index":0}),
            )
            .await?;
        image(&result).map(Some)
    }

    pub async fn health(&self) -> Result<asm_core::health::Health> {
        let started = std::time::Instant::now();
        let probe = "const { Environment } = require('/environment.js'); const { Application } = require('/application.js'); console.log(JSON.stringify({ permissions: Environment.permissions, roots: Environment.fileSystemRoots, desktopPath: Application.userDesktopPath }));";
        let (reply, version) = self
            .exchange("execute_script", json!({"script":probe}))
            .await?;
        let access = if reply["isError"] == true {
            Err(text(&reply))
        } else {
            asm_core::health::Access::parse(&text(&reply))
        };
        Ok(asm_core::health::Health {
            access,
            version,
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }
    pub async fn call(&self, name: &str, args: Value) -> Result<Value> {
        let (result, _) = self.exchange(name, args).await?;
        if result["isError"] == true {
            return Err(text(&result));
        }
        Ok(result)
    }
    async fn exchange(&self, name: &str, args: Value) -> Result<(Value, Option<String>)> {
        let mut guard = self.0.lock().await;
        // Removing the session also prevents reusing it after cancellation.
        let mut session = match guard.take() {
            Some(s) => s,
            None => Session::connect().await?,
        };
        let result = timeout(
            Duration::from_secs(60),
            session.request("tools/call", json!({"name":name,"arguments":args})),
        )
        .await
        .map_err(|_| "MCP timed out")??;
        let version = session.version.clone();
        *guard = Some(session);
        Ok((result, version))
    }
}

fn image(result: &Value) -> Result<String> {
    let item = result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|i| i["type"] == "image");
    let (kind, encoded) = if let Some(item) = item {
        (
            item["mimeType"].as_str().unwrap_or("image/jpeg"),
            item["data"].as_str().unwrap_or("").to_owned(),
        )
    } else {
        let value = text(result);
        let value = value.trim();
        if let Some((kind, data)) = value
            .strip_prefix("data:")
            .and_then(|v| v.split_once(";base64,"))
        {
            return image(&json!({"content":[{"type":"image","mimeType":kind,"data":data}]}));
        }
        ("image/jpeg", value.to_owned())
    };
    if !matches!(kind, "image/jpeg" | "image/png")
        || encoded.is_empty()
        || !encoded
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
    {
        return Err("Invalid preview image".into());
    }
    Ok(format!("data:{kind};base64,{encoded}"))
}

pub fn text(result: &Value) -> String {
    result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("text")?.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_session_to_original_listener() {
        let base = Url::parse("http://[::1]:6767/sse").unwrap();
        assert!(endpoint(&base, "/messages?sessionId=x").is_ok());
        for path in [
            "//example.invalid/message",
            "http://[::1]:8888/",
            "file:///tmp/x",
        ] {
            assert!(endpoint(&base, path).is_err());
        }
    }

    #[tokio::test]
    #[ignore = "requires running Affinity with MCP enabled"]
    async fn live_read_only() {
        let bridge = Bridge::default();
        let health = bridge.health().await.unwrap();
        assert!(health.version.is_some());
        health.access.unwrap();
        let titles = bridge.titles().await.unwrap();
        if let Some(title) = titles.first() {
            assert!(!bridge.read(title).await.unwrap().is_empty());
        }
        let version=bridge.execute("const { Application } = require('/application.js'); console.log(Application.shortVersion);").await.unwrap();
        assert!(version.trim().starts_with('3'));
        let preview = bridge.preview().await.unwrap();
        println!(
            "Read source: {}, active preview: {}",
            !titles.is_empty(),
            preview.is_some()
        );
        // Simulate a discarded connection without closing the user's app.
        bridge.0.lock().await.take();
        bridge.titles().await.unwrap();
    }

    #[test]
    fn preview_formats() {
        for value in [
            json!({"type":"text","text":"data:image/jpeg;base64,YQ=="}),
            json!({"type":"image","data":"YQ=="}),
            json!({"type":"text","text":"YQ=="}),
        ] {
            assert_eq!(
                image(&json!({"content":[value]})).unwrap(),
                "data:image/jpeg;base64,YQ=="
            );
        }
        assert!(
            image(&json!({"content":[{"type":"text","text":"data:text/html;base64,YQ=="}]}))
                .is_err()
        );
    }
}
