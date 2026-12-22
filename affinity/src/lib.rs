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
        };
        s.request(
            "initialize",
            json!({
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"script-mgr-ui","version":env!("CARGO_PKG_VERSION")}
            }),
        )
        .await?;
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
    pub async fn call(&self, name: &str, args: Value) -> Result<Value> {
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
        *guard = Some(session);
        if result["isError"] == true {
            return Err(text(&result));
        }
        Ok(result)
    }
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
        let list = bridge
            .call("list_library_scripts", json!({}))
            .await
            .unwrap();
        assert!(list["content"].is_array());
        let version=bridge.call("execute_script",json!({"script":"const { Application } = require('/application.js'); console.log(Application.shortVersion);"})).await.unwrap();
        assert!(text(&version).trim().starts_with('3'));
    }
}
