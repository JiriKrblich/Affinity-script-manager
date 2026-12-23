//! Single-flight client for Affinity's local MCP SSE transport.
const _: Option<&str> = option_env!("ASM_NATIVE_INPUTS");

mod docs;
mod probes;
use eventsource_stream::Eventsource;
use futures_util::{StreamExt, stream::BoxStream};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::timeout};

type Result<T> = std::result::Result<T, String>;
type Events = BoxStream<'static, Result<(String, String)>>;

fn library_titles(list: &str) -> impl Iterator<Item = &str> {
    list.split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

#[derive(Default)]
pub struct Bridge {
    session: Arc<Mutex<Option<Session>>>,
    installing: Mutex<()>,
    #[cfg(test)]
    test_server: Option<(Url, Duration)>,
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    Local(String),
    Connect(String),
    Transport(String),
    Unconfirmed(String),
    Rpc(String),
    Tool(String),
}
impl From<Failure> for String {
    fn from(error: Failure) -> String {
        match error {
            Failure::Local(msg) => msg,
            Failure::Connect(msg) => format!("MCP connection failed before request: {msg}"),
            Failure::Transport(msg) => format!("MCP transport failed: {msg}"),
            Failure::Unconfirmed(msg) => format!(
                "Affinity did not confirm the operation. Check the result before retrying. {msg}"
            ),
            Failure::Rpc(msg) => format!("MCP request rejected: {msg}"),
            Failure::Tool(msg) => format!("Affinity tool failed: {msg}"),
        }
    }
}
enum Reply {
    Result(Value),
    Rejected(String),
}
impl Reply {
    fn initialization(self) -> Result<Value> {
        match self {
            Self::Result(v) => Ok(v),
            Self::Rejected(e) => Err(e),
        }
    }
}
fn repeatable(name: &str) -> bool {
    matches!(
        name,
        "list_library_scripts"
            | "read_library_script"
            | "read_sdk_documentation_topic"
            | "list_sdk_documentation"
    )
}

const IDLE_TIMEOUT: Duration = Duration::from_secs(120);

struct Session {
    idle_until: tokio::time::Instant,
    expiry: Option<tokio::task::JoinHandle<()>>,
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

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = self.expiry.take() {
            task.abort();
        }
    }
}

impl Session {
    // One sleeping task per connection, never one per SDK topic. The caller
    // holds the cache lock for the entire exchange, including the new deadline.
    fn keep_alive(&mut self, cache: &Arc<Mutex<Option<Self>>>, idle: Duration) {
        self.idle_until = tokio::time::Instant::now() + idle;
        if self.expiry.is_some() {
            return;
        }
        let cache = Arc::downgrade(cache);
        let mut deadline = self.idle_until;
        self.expiry = Some(tokio::spawn(async move {
            loop {
                tokio::time::sleep_until(deadline).await;
                let Some(cache) = cache.upgrade() else { return };
                let mut guard = cache.lock().await;
                let Some(session) = guard.as_mut() else {
                    return;
                };
                if session.expiry.as_ref().map(|task| task.id()) != Some(tokio::task::id()) {
                    return;
                }
                deadline = session.idle_until;
                if deadline <= tokio::time::Instant::now() {
                    session.expiry.take();
                    guard.take();
                    return;
                }
            }
        }));
    }

    async fn connect(bases: Vec<Url>, per_host: Duration) -> Result<Self> {
        let http = Client::builder()
            .no_proxy()
            .retry(reqwest::retry::never())
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| e.to_string())?;
        let mut failures = Vec::new();
        for base in bases {
            let host = base.to_string();
            match timeout(per_host, Self::open(http.clone(), base)).await {
                Ok(Ok(s)) => return Ok(s),
                Ok(Err(e)) => failures.push(format!("{host}: {e}")),
                Err(_) => failures.push(format!("{host}: MCP initialization timed out")),
            }
        }
        Err(failures.join(" | "))
    }

    async fn open(http: Client, base: Url) -> Result<Self> {
        let response = http
            .get(base.clone())
            .header("Accept", "text/event-stream")
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.without_url().to_string())?;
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
            idle_until: tokio::time::Instant::now(),
            expiry: None,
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
            .await?
            .initialization()?;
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
            .await?
            .initialization()?;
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

    async fn request(&mut self, method: &str, params: Value) -> Result<Reply> {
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
                return Ok(Reply::Rejected(error.to_string()));
            }
            return item
                .get_mut("result")
                .filter(|v| v.is_object())
                .map(Value::take)
                .map(Reply::Result)
                .ok_or("Malformed MCP result".into());
        }
        Err("Affinity disconnected".into())
    }
}

impl Bridge {
    #[cfg(test)]
    async fn wait_for_idle_release(&self) {
        timeout(Duration::from_secs(2), async {
            while self.session.lock().await.is_some() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("idle MCP session was not released");
    }

    pub async fn titles(&self) -> Result<Vec<String>> {
        let list = self.call("list_library_scripts", json!({})).await?;
        let mut seen = std::collections::HashSet::new();
        Ok(library_titles(&text(&list))
            .filter(|title| seen.insert(*title))
            .map(str::to_owned)
            .collect())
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

    /// The library API has no replace-by-ID operation. Never use save as
    /// an update: even an identical title can produce a second installation.
    pub async fn differs(&self, file: &str, title: &str, code: &str) -> Result<bool> {
        if title.trim().is_empty()
            || code.trim().is_empty()
            || asm_core::metadata::parse(code, file).name != title
        {
            return Ok(false);
        }
        let _guard = self.installing.lock().await;
        let list = text(&self.call("list_library_scripts", json!({})).await?);
        let index = asm_core::reconcile::TitleIndex::new(library_titles(&list));
        if !index.identifies(file, title) {
            return Ok(false);
        }
        let remote = self.read(title).await?;
        Ok(remote.replace("\r\n", "\n") != code.replace("\r\n", "\n"))
    }

    /// Validate the freshly re-read local source before contacting Affinity.
    pub async fn install_revision(
        &self,
        file: &str,
        code: &str,
        title: &str,
        revision: &str,
        verify: impl Fn() -> Result<()>,
    ) -> Result<bool> {
        if asm_core::library::revision(code) != revision
            || asm_core::metadata::parse(code, file).name != title
        {
            return Err("Script changed. Refresh the library.".into());
        }
        self.install(file, code, verify).await
    }

    /// Match the visible inventory's two aliases even when a category is
    /// absent from the list. A miss never authorizes a background install.
    pub async fn lookup_script(&self, title: &str, file: &str) -> Result<Option<String>> {
        let mut candidates = Vec::with_capacity(4);
        for alias in [title, file] {
            let alternate = if alias.to_ascii_lowercase().ends_with(".js") {
                alias[..alias.len() - 3].to_owned()
            } else {
                format!("{alias}.js")
            };
            for candidate in [alias.to_owned(), alternate] {
                if !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
            }
        }
        for candidate in candidates {
            if candidate.trim().is_empty() {
                return Err("Empty script title".into());
            }
            match self
                .checked_call("read_library_script", json!({"title":candidate}))
                .await
            {
                Ok(result) if !text(&result).trim().is_empty() => {
                    return Ok(Some(candidate));
                }
                Ok(_) => return Err("Empty script".into()),
                Err(Failure::Tool(msg)) if msg.trim() == "Script not found" => (),
                Err(err) => return Err(err.into()),
            }
        }
        Ok(None)
    }

    /// Only for an explicit installation. MCP can hide categories, so neither
    /// the list nor a failed read authorizes background installation.
    pub async fn install(
        &self,
        file: &str,
        code: &str,
        verify: impl Fn() -> Result<()>,
    ) -> Result<bool> {
        let meta = asm_core::metadata::parse(code, file);
        if meta.name.trim().is_empty() || code.trim().is_empty() {
            return Err("Empty script or title".into());
        }
        let _guard = self.installing.lock().await;
        let script = asm_core::metadata::Script {
            file: file.to_owned(),
            info: meta,
            ..Default::default()
        };
        let titles = self.titles().await?;
        if asm_core::listing::Inventory::new(std::slice::from_ref(&script), &titles, &[])
            .includes(&script)
        {
            return Ok(false);
        }
        let title = &script.info.name;
        if self.lookup_script(title, file).await?.is_some() {
            return Ok(false);
        }
        self.checked_with(
            "save_script_to_library",
            json!({"title":title,"description":script.info.description,"code":code}),
            verify,
        )
        .await?;
        Ok(true)
    }

    pub async fn execute(&self, code: &str) -> Result<String> {
        let result = self.call("execute_script", json!({"script":code})).await?;
        Ok(text(&result))
    }

    pub async fn preview(&self) -> Result<Option<String>> {
        let id = self.execute(probes::DOCUMENT_ID).await?;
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
        let (reply, version) = self
            .exchange(
                "execute_script",
                json!({"script":probes::ACCESS}),
                || Ok(()),
            )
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
        self.checked_call(name, args).await.map_err(String::from)
    }
    pub async fn checked_call(
        &self,
        name: &str,
        args: Value,
    ) -> std::result::Result<Value, Failure> {
        self.checked_with(name, args, || Ok(())).await
    }

    async fn checked_with(
        &self,
        name: &str,
        args: Value,
        verify: impl Fn() -> Result<()>,
    ) -> std::result::Result<Value, Failure> {
        let (result, _) = self.exchange(name, args, verify).await?;
        if result["isError"] == true {
            return Err(Failure::Tool(text(&result)));
        }
        Ok(result)
    }
    fn targets(&self) -> (Vec<Url>, Duration) {
        #[cfg(test)]
        if let Some((base, deadline)) = &self.test_server {
            return (vec![base.clone()], *deadline);
        }
        let bases = ["[::1]", "127.0.0.1"]
            .map(|host| Url::parse(&format!("http://{host}:6767/sse")).unwrap());
        (bases.into(), Duration::from_secs(60))
    }
    async fn exchange(
        &self,
        name: &str,
        args: Value,
        verify: impl Fn() -> Result<()>,
    ) -> std::result::Result<(Value, Option<String>), Failure> {
        let mut guard = self.session.lock().await;
        // A cancelled or failed request must never leave a half-read SSE stream for the next caller.
        let mut cached = guard.take();
        let mut reconnect = cached.is_some() && repeatable(name);
        loop {
            let (bases, deadline) = self.targets();
            let mut session = match cached.take() {
                Some(s) => s,
                None => Session::connect(bases, Duration::from_secs(5))
                    .await
                    .map_err(Failure::Connect)?,
            };
            // Waiting for the session or a reconnect can outlive a file edit.
            // No request has been sent yet, so a failed check can reuse the session.
            if let Err(message) = verify() {
                session.keep_alive(&self.session, IDLE_TIMEOUT);
                *guard = Some(session);
                return Err(Failure::Local(message));
            }
            let request = session.request("tools/call", json!({"name":name,"arguments":args}));
            let result = timeout(deadline, request)
                .await
                .unwrap_or_else(|_| Err("MCP timed out".into()));
            match result {
                Ok(reply) => {
                    let version = session.version.clone();
                    session.keep_alive(&self.session, IDLE_TIMEOUT);
                    *guard = Some(session);
                    return match reply {
                        Reply::Rejected(msg) => Err(Failure::Rpc(msg)),
                        Reply::Result(value) if value["content"].is_array() => Ok((value, version)),
                        Reply::Result(_) => Err(if repeatable(name) {
                            Failure::Transport("Malformed tool response".into())
                        } else {
                            Failure::Unconfirmed("Malformed tool response".into())
                        }),
                    };
                }
                Err(_) if reconnect => reconnect = false,
                Err(msg) if repeatable(name) => return Err(Failure::Transport(msg)),
                Err(msg) => return Err(Failure::Unconfirmed(msg)),
            }
        }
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
            // Only reads. Simulate a changed metadata title with a known library alias.
            let renamed = "ASM Missing 4983afd6-d14c-457a-a11b-dc8a4218c05c";
            assert_eq!(
                bridge.lookup_script(renamed, title).await.unwrap().as_ref(),
                Some(title)
            );
        }
        let version = bridge.sdk_version().await.unwrap();
        println!("MCP {:?}, application {version}", health.version);
        assert!(version.trim().starts_with('3'));
        let preview = bridge.preview().await.unwrap();
        println!(
            "Read source: {}, active preview: {}",
            !titles.is_empty(),
            preview.is_some()
        );
        // Exercise real expiry and reconnection without closing Affinity.
        {
            let mut guard = bridge.session.lock().await;
            let session = guard.as_mut().unwrap();
            session.expiry.take().unwrap().abort();
            session.keep_alive(&bridge.session, Duration::from_millis(50));
        }
        bridge.wait_for_idle_release().await;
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

#[cfg(test)]
mod transport_tests;

#[tokio::test]
#[ignore]
async fn live_missing_title_response() {
    let bridge = Bridge::default();
    for suffix in ["", ".js"] {
        let title = format!("ASM Missing 4983afd6-d14c-457a-a11b-dc8a4218c05c{suffix}");
        let result = bridge
            .checked_call("read_library_script", json!({"title":title}))
            .await;
        assert_eq!(result, Err(Failure::Tool("Script not found".into())));
    }
}

#[tokio::test]
#[ignore = "requires running Affinity MCP"]
async fn live_library_capabilities() {
    let bridge = Bridge::default();
    bridge.titles().await.unwrap();
    let mut session = bridge.session.lock().await;
    let session = session.as_mut().unwrap();
    let reply = timeout(
        Duration::from_secs(5),
        session.request("tools/list", json!({})),
    )
    .await
    .unwrap()
    .unwrap()
    .initialization()
    .unwrap();
    let tools = reply["tools"].as_array().unwrap();
    for tool in tools {
        println!("{}", tool["name"]);
        if matches!(
            tool["name"].as_str(),
            Some(
                "save_script_to_library"
                    | "read_library_script"
                    | "list_library_scripts"
                    | "render_spread"
                    | "execute_script"
                    | "list_sdk_documentation"
            )
        ) {
            println!("{tool}");
        }
    }
    // Validate the arguments we send without saving or executing user code.
    // Additional optional parameters remain compatible.
    let arguments: &[(&str, &[(&str, &str)])] = &[
        ("list_library_scripts", &[]),
        ("read_library_script", &[("title", "string")]),
        (
            "save_script_to_library",
            &[
                ("title", "string"),
                ("description", "string"),
                ("code", "string"),
            ],
        ),
        ("execute_script", &[("script", "string")]),
        (
            "render_spread",
            &[
                ("document_session_uuid", "string"),
                ("spread_index", "number"),
            ],
        ),
    ];
    for &(name, sent) in arguments {
        let tool = tools
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("Missing {name}"));
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "{name}");
        for &(key, kind) in sent {
            assert_eq!(schema["properties"][key]["type"], kind, "{name}.{key}");
        }
        if let Some(required) = schema.get("required") {
            for key in required.as_array().expect("required must be an array") {
                assert!(
                    sent.iter().any(|&(field, _)| key == field),
                    "{name} now requires an unsupported argument {key}"
                );
            }
        }
    }
}
