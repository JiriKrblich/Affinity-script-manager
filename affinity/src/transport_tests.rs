//! Exercise the real HTTP client and SSE parser without writing to Affinity.
use super::*;
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex as StdMutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

enum Response {
    Fixture(Value),
    Text(&'static str),
    Ok,
    Drop,
    Silence,
    Tool,
    Rpc,
    Malformed,
    Missing,
    Empty,
    Image,
}
#[derive(Default, Debug)]
struct Trace {
    sessions: usize,
    tools: Vec<String>,
    arguments: Vec<Value>,
    writes: Vec<Value>,
    reads: Vec<String>,
}
struct Server {
    bridge: Bridge,
    trace: Arc<StdMutex<Trace>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let result = worker.join();
            if !thread::panicking() {
                result.unwrap();
            }
        }
    }
}

fn receive(socket: &mut TcpStream) -> Option<Value> {
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let mut size = 0;
    for line in reader.by_ref().lines() {
        let line = line.unwrap();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
            size = n.parse().unwrap();
        }
    }
    if first.starts_with("GET /sse ") {
        return None;
    }
    assert!(first.starts_with("POST /rpc "));
    let mut body = vec![0; size];
    reader.read_exact(&mut body).unwrap();
    Some(serde_json::from_slice(&body).unwrap())
}

impl Server {
    fn new(replies: Vec<Response>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/sse", listener.local_addr().unwrap())).unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let trace = Arc::new(StdMutex::new(Trace::default()));
        let worker = {
            let stop = stop.clone();
            let trace = trace.clone();
            thread::spawn(move || {
                let mut stream = None;
                let mut responses = VecDeque::from(replies);
                while !stop.load(Ordering::Acquire) {
                    let (mut socket, _) = match listener.accept() {
                        Ok(connection) => connection,
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(1));
                            continue;
                        }
                        Err(err) => panic!("{err}"),
                    };
                    let Some(req) = receive(&mut socket) else {
                        trace.lock().unwrap().sessions += 1;
                        write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: endpoint\ndata: /rpc\n\n").unwrap();
                        stream = Some(socket);
                        continue;
                    };
                    write!(
                        socket,
                        "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    let mut reply = json!({"jsonrpc":"2.0","id":req["id"]});
                    match req["method"].as_str().unwrap() {
                        "initialize" => reply["result"] = json!({"serverInfo":{"version":"test"}}),
                        "notifications/initialized" => continue,
                        "tools/call" if req["params"]["name"] == "read_sdk_documentation_topic" => {
                            reply["result"] = json!({"content":[]})
                        }
                        "tools/call" => {
                            trace
                                .lock()
                                .unwrap()
                                .tools
                                .push(req["params"]["name"].as_str().unwrap().into());
                            trace
                                .lock()
                                .unwrap()
                                .arguments
                                .push(req["params"]["arguments"].clone());
                            if req["params"]["name"] == "read_library_script" {
                                trace.lock().unwrap().reads.push(
                                    req["params"]["arguments"]["title"].as_str().unwrap().into(),
                                );
                            }
                            if req["params"]["name"] == "save_script_to_library" {
                                trace
                                    .lock()
                                    .unwrap()
                                    .writes
                                    .push(req["params"]["arguments"].clone());
                            }
                            match responses.pop_front().unwrap_or(Response::Ok) {
                                Response::Fixture(value) => reply["result"] = value,
                                Response::Text(text) => {
                                    reply["result"] =
                                        json!({"content":[{"type":"text","text":text}]})
                                }
                                Response::Drop => {
                                    stream.take();
                                    continue;
                                }
                                Response::Silence => continue,
                                Response::Rpc => {
                                    reply["error"] =
                                        json!({"code":-32602,"message":"invalid input"})
                                }
                                Response::Empty => {
                                    reply["result"] = json!({"content":[{"type":"text","text":""}]})
                                }
                                Response::Image => {
                                    reply["result"] = json!({"content":[{"type":"image","mimeType":"image/png","data":"YQ=="}]})
                                }
                                Response::Missing => {
                                    reply["result"] = json!({"isError":true,"content":[{"type":"text","text":"Script not found"}]})
                                }
                                Response::Tool => {
                                    reply["result"] = json!({"isError":true,"content":[{"type":"text","text":"denied"}]})
                                }
                                Response::Ok => {
                                    reply["result"] =
                                        json!({"content":[{"type":"text","text":"Grid"}]})
                                }
                                Response::Malformed => reply["result"] = json!({}),
                            }
                        }
                        method => panic!("{method}"),
                    }
                    write!(
                        stream.as_mut().unwrap(),
                        "event: message\ndata: {reply}\n\n"
                    )
                    .unwrap();
                }
            })
        };
        Self {
            worker: Some(worker),
            stop,
            trace,
            bridge: Bridge {
                installing: Mutex::new(()),
                session: Default::default(),
                test_server: Some((base, Duration::from_millis(500))),
            },
        }
    }
}
#[tokio::test]
async fn read_reconnects_once_on_stale_session() {
    let server = Server::new(vec![Response::Ok, Response::Drop, Response::Ok]);
    assert_eq!(server.bridge.titles().await.unwrap(), ["Grid"]);
    assert_eq!(server.bridge.titles().await.unwrap(), ["Grid"]);
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.sessions, 2);
    assert_eq!(trace.tools, ["list_library_scripts"; 3]);
}
#[tokio::test]
async fn read_failure_stops_after_one_reconnect() {
    let server = Server::new(vec![Response::Ok, Response::Drop, Response::Drop]);
    server.bridge.titles().await.unwrap();
    let err = server
        .bridge
        .checked_call("read_library_script", json!({"title":"Grid"}))
        .await
        .unwrap_err();
    assert!(matches!(err, Failure::Transport(_)));
    assert_eq!(server.trace.lock().unwrap().sessions, 2);
}
#[tokio::test]
async fn never_reissue_an_unconfirmed_action() {
    for (name, reply) in [
        ("execute_script", Response::Drop),
        ("save_script_to_library", Response::Silence),
        ("save_script_to_library", Response::Malformed),
    ] {
        let server = Server::new(vec![Response::Ok, reply, Response::Ok]);
        server.bridge.titles().await.unwrap();
        let err = server
            .bridge
            .checked_call(name, json!({}))
            .await
            .unwrap_err();
        assert!(matches!(err, Failure::Unconfirmed(_)));
        server.bridge.titles().await.unwrap();
        assert_eq!(
            server.trace.lock().unwrap().tools,
            ["list_library_scripts", name, "list_library_scripts"]
        );
    }
}
#[tokio::test]
async fn tool_and_rpc_errors_do_not_restart_session() {
    let server = Server::new(vec![Response::Tool, Response::Rpc, Response::Ok]);
    let read = || {
        server
            .bridge
            .checked_call("list_library_scripts", json!({}))
    };
    assert_eq!(read().await.unwrap_err(), Failure::Tool("denied".into()));
    assert!(matches!(read().await, Err(Failure::Rpc(_))));
    assert!(read().await.is_ok());
    assert_eq!(server.trace.lock().unwrap().sessions, 1);
}
#[tokio::test]
async fn failure_before_dispatch_is_distinct() {
    let server = Server::new(vec![]);
    let target = server.bridge.test_server.clone();
    drop(server);
    let bridge = Bridge {
        test_server: target,
        ..Default::default()
    };
    assert!(matches!(
        bridge.checked_call("execute_script", json!({})).await,
        Err(Failure::Connect(_))
    ));
}

#[tokio::test]
async fn cancelled_request_discards_session() {
    let server = Server::new(vec![Response::Silence, Response::Ok]);
    {
        let request = server.bridge.checked_call("execute_script", json!({}));
        tokio::pin!(request);
        tokio::select! {
            result=&mut request=>panic!("request finished before cancellation: {result:?}"),
            ()=async {
                while server.trace.lock().unwrap().tools.is_empty(){tokio::time::sleep(Duration::from_millis(2)).await;}
            }=>()
        }
    }
    assert_eq!(server.bridge.titles().await.unwrap(), ["Grid"]);
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.sessions, 2);
    assert_eq!(trace.tools, ["execute_script", "list_library_scripts"]);
}

#[tokio::test]
async fn concurrent_reads_share_session() {
    let server = Server::new(vec![Response::Ok, Response::Ok]);
    let (a, b) = tokio::join!(server.bridge.titles(), server.bridge.read("Grid"));
    assert_eq!(a.unwrap(), ["Grid"]);
    assert_eq!(b.unwrap(), "Grid");
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.sessions, 1);
    assert_eq!(trace.tools.len(), 2);
}

#[tokio::test]
async fn install_checks_visible_and_hidden_titles() {
    let server = Server::new(vec![Response::Ok, Response::Ok, Response::Ok]);
    assert!(
        !server
            .bridge
            .install("grid.js", "// original", || Ok(()))
            .await
            .unwrap()
    );
    assert!(
        !server
            .bridge
            .install("hidden.js", "// hidden", || Ok(()))
            .await
            .unwrap()
    );
    let trace = server.trace.lock().unwrap();
    assert_eq!(
        trace.tools,
        [
            "list_library_scripts",
            "list_library_scripts",
            "read_library_script"
        ]
    );
    assert!(trace.writes.is_empty());
}
#[tokio::test]
async fn manual_title_check_returns_only_verified_names_without_writes() {
    let server = Server::new(vec![
        Response::Missing,
        Response::Text("// hidden"),
        Response::Missing,
        Response::Missing,
        Response::Empty,
    ]);
    assert_eq!(
        server
            .bridge
            .lookup_script("Hidden Tools", "Hidden Tools.js")
            .await
            .unwrap()
            .as_deref(),
        Some("Hidden Tools.js")
    );
    assert_eq!(
        server
            .bridge
            .lookup_script("Absent", "Absent.js")
            .await
            .unwrap(),
        None
    );
    assert!(
        server
            .bridge
            .lookup_script("Empty", "Empty.js")
            .await
            .is_err()
    );
    let trace = server.trace.lock().unwrap();
    assert_eq!(
        trace.reads,
        [
            "Hidden Tools",
            "Hidden Tools.js",
            "Absent",
            "Absent.js",
            "Empty"
        ]
    );
    assert!(trace.tools.iter().all(|tool| tool == "read_library_script"));
}

#[tokio::test]
async fn hidden_title_with_another_extension_never_causes_an_install() {
    for (name, alternate) in [
        ("Hidden", "Hidden.js"),
        ("Hidden.js", "Hidden"),
        ("Hidden.JS", "Hidden"),
    ] {
        for (response, expected) in [
            (Response::Text("// hidden"), Ok(false)),
            (Response::Tool, Err("Affinity tool failed: denied".into())),
        ] {
            let server = Server::new(vec![Response::Ok, Response::Missing, response]);
            let code = format!("/**\n * name: {name}\n */\n// local");
            let result = server.bridge.install("custom.js", &code, || Ok(())).await;
            let trace = server.trace.lock().unwrap();
            assert!(trace.writes.is_empty(), "{trace:?}");
            assert_eq!(trace.reads, [name, alternate]);
            assert_eq!(result, expected);
        }
    }
}

#[tokio::test]
async fn install_does_not_treat_read_errors_as_absence() {
    for reply in [Response::Tool, Response::Rpc, Response::Malformed] {
        let server = Server::new(vec![Response::Ok, reply]);
        assert!(
            server
                .bridge
                .install("x.js", "// original", || Ok(()))
                .await
                .is_err()
        );
        assert!(server.trace.lock().unwrap().writes.is_empty());
    }
}
#[tokio::test]
async fn installation_rechecks_local_source_after_remote_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let lib = asm_core::library::Library::open(dir.path()).unwrap();
    let file = "file.js";
    let code = "// before";
    lib.save(file, code, None).unwrap();
    let server = Server::new(vec![
        Response::Ok,
        Response::Missing,
        Response::Missing,
        Response::Ok,
    ]);
    let result = server
        .bridge
        .install(file, code, || {
            assert_eq!(
                server.trace.lock().unwrap().tools,
                [
                    "list_library_scripts",
                    "read_library_script",
                    "read_library_script"
                ]
            );
            assert!(
                server.bridge.session.try_lock().is_err(),
                "must verify after waiting for the MCP session"
            );
            lib.save(file, "// edited", Some(code)).unwrap();
            lib.verify_install(file, code).map_err(|e| e.to_string())
        })
        .await;
    assert!(result.unwrap_err().contains("Script changed"));
    assert_eq!(server.bridge.titles().await.unwrap(), ["Grid"]);
    let trace = server.trace.lock().unwrap();
    assert!(trace.writes.is_empty());
    assert_eq!(trace.sessions, 1);
}

#[tokio::test]
async fn hidden_filename_blocks_install_after_metadata_rename() {
    let code = "/**\n * name: New title\n */\n// local";
    for (reply, expected) in [
        (Response::Text("// original"), Ok(false)),
        (Response::Tool, Err("Affinity tool failed: denied".into())),
    ] {
        let server = Server::new(vec![
            Response::Ok,
            Response::Missing,
            Response::Missing,
            Response::Missing,
            reply,
        ]);
        let result = server.bridge.install("Old.js", code, || Ok(())).await;
        let trace = server.trace.lock().unwrap();
        assert!(trace.writes.is_empty(), "{trace:?}");
        assert_eq!(trace.reads, ["New title", "New title.js", "Old.js", "Old"]);
        assert_eq!(result, expected);
    }
}

#[tokio::test]
async fn install_sends_exact_script_once() {
    for (reply, success) in [(Response::Ok, true), (Response::Drop, false)] {
        let server = Server::new(vec![
            Response::Ok,
            Response::Missing,
            Response::Missing,
            Response::Missing,
            Response::Missing,
            reply,
        ]);
        let code = "/**\n * name: Custom Title\n * description: A B\n */\n// license";
        let result = server.bridge.install("file.js", code, || Ok(())).await;
        if success {
            assert_eq!(result, Ok(true));
        } else {
            assert!(result.is_err());
        }
        let trace = server.trace.lock().unwrap();
        assert_eq!(
            trace.writes,
            [json!({"title":"Custom Title","description":"A B","code":code})]
        );
    }
}

#[tokio::test]
async fn no_document_skips_render() {
    let server = Server::new(vec![Response::Empty]);
    assert_eq!(server.bridge.preview().await.unwrap(), None);
    assert_eq!(server.trace.lock().unwrap().tools, ["execute_script"]);
}
#[tokio::test]
async fn run_then_preview_never_installs_or_replays_the_user_script() {
    for render in [Response::Image, Response::Drop] {
        let success = matches!(render, Response::Image);
        let server = Server::new(vec![Response::Ok, Response::Text("  session-42\n"), render]);
        let output = server.bridge.execute("console.log('Grid')").await.unwrap();
        let image = server.bridge.preview().await;
        assert_eq!(output, "Grid");
        if success {
            assert_eq!(
                image.unwrap().as_deref(),
                Some("data:image/png;base64,YQ==")
            );
        } else {
            assert!(image.is_err());
        }
        let trace = server.trace.lock().unwrap();
        assert_eq!(
            trace.tools,
            ["execute_script", "execute_script", "render_spread"]
        );
        assert_eq!(
            trace.arguments,
            [
                json!({"script": "console.log('Grid')"}),
                json!({"script": probes::DOCUMENT_ID}),
                json!({"document_session_uuid": "session-42", "spread_index": 0}),
            ]
        );
        assert!(trace.writes.is_empty());
    }
}

#[tokio::test]
async fn compatibility_scan_only_lists_and_reads() {
    use asm_core::api::{
        Status,
        parser::{Modules, compare},
    };
    let server = Server::new(vec![
        Response::Text("One,Two,Three,Four"),
        Response::Text("Grid.create(1);"),
        Response::Text("// Grid.create()"),
        Response::Tool,
        Response::Text("Grid.create("),
    ]);
    let before = Modules::from([("nodes.js".into(), "class Grid {create(x) {}}".into())]);
    let status = Status {
        changes: compare(&before, &Modules::new()).unwrap(),
        ..Default::default()
    };
    let report = server.bridge.scan_compatibility(&status).await.unwrap();
    assert_eq!(
        report.scripts,
        vec![("One".to_owned(), vec!["Grid.create".to_owned()])]
    );
    assert_eq!(report.failed, 2);
    let trace = server.trace.lock().unwrap();
    assert_eq!(
        trace.tools,
        [
            "list_library_scripts",
            "read_library_script",
            "read_library_script",
            "read_library_script",
            "read_library_script"
        ]
    );
    assert!(trace.writes.is_empty());
}

#[tokio::test]
async fn edited_script_comparison_only_reads_existing_titles() {
    let server = Server::new(vec![]);
    assert!(!server.bridge.differs("New.js", "New", "new").await.unwrap());
    assert!(
        !server
            .bridge
            .differs("Grid.js", "Grid", "Grid")
            .await
            .unwrap()
    );
    assert!(
        server
            .bridge
            .differs("Grid.js", "Grid", "edited")
            .await
            .unwrap()
    );
    assert!(
        !server
            .bridge
            .differs("Changed.js", "Grid", "edited")
            .await
            .unwrap()
    );
    let trace = server.trace.lock().unwrap();
    assert_eq!(
        trace.tools,
        [
            "list_library_scripts",
            "list_library_scripts",
            "read_library_script",
            "list_library_scripts",
            "read_library_script"
        ]
    );
    assert!(trace.writes.is_empty());
}

#[tokio::test]
async fn displayed_titles_keep_order_but_duplicate_entries_block_comparison() {
    let list = " Beta, Grid, Beta\n Grid , grid,  ";
    let server = Server::new(vec![Response::Text(list), Response::Text(list)]);
    assert_eq!(
        server.bridge.titles().await.unwrap(),
        ["Beta", "Grid", "grid"]
    );
    assert!(
        !server
            .bridge
            .differs("Beta.js", "Beta", "edited")
            .await
            .unwrap()
    );
    assert_eq!(
        server.trace.lock().unwrap().tools,
        ["list_library_scripts"; 2]
    );
}

#[tokio::test]
async fn refreshed_library_must_still_identify_one_script_before_reading() {
    let source = "/** name: Grid Tools */\nedited";
    for listing in [
        "Grid Tools, Grid Tools",
        "Grid Tools, GRID TOOLS",
        "Grid Tools\ngrid-tools.js",
        "Grid Tools, Layout",
        "Layout, Grid Tools",
        "grid-tools.js",
    ] {
        let server = Server::new(vec![Response::Text(listing)]);
        assert!(
            !server
                .bridge
                .differs("layout.js", "Grid Tools", source)
                .await
                .unwrap(),
            "{listing}"
        );
        let trace = server.trace.lock().unwrap();
        assert_eq!(trace.tools, ["list_library_scripts"]);
        assert!(trace.writes.is_empty());
    }
}

#[tokio::test]
async fn comparison_read_failure_never_installs() {
    let server = Server::new(vec![Response::Ok, Response::Missing]);
    assert!(
        server
            .bridge
            .differs("Grid.js", "Grid", "edited")
            .await
            .is_err()
    );
    assert!(server.trace.lock().unwrap().writes.is_empty());
}

#[tokio::test]
async fn initialization_retains_both_endpoint_failures_in_order() {
    // Accept TCP connections but provide no SSE headers, like a saturated server.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let stalled = Url::parse(&format!("http://{}/sse", silent.local_addr().unwrap())).unwrap();
    let unavailable = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed = Url::parse(&format!("http://{}/sse", unavailable.local_addr().unwrap())).unwrap();
    drop(unavailable);
    for targets in [
        [stalled.clone(), closed.clone()],
        [closed.clone(), stalled.clone()],
    ] {
        let message = Session::connect(targets.to_vec(), Duration::from_millis(150))
            .await
            .err()
            .expect("neither host provides MCP");
        let parts: Vec<_> = message.split(" | ").collect();
        assert_eq!(parts.len(), 2);
        for (part, url) in parts.iter().zip(targets) {
            assert!(part.starts_with(url.as_str()));
            assert_eq!(part.matches(url.as_str()).count(), 1);
            assert_eq!(part.contains("initialization timed out"), url == stalled);
        }
    }
}

#[tokio::test]
async fn stalled_first_endpoint_falls_back_before_calling_any_tool() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let stalled = Url::parse(&format!("http://{}/sse", silent.local_addr().unwrap())).unwrap();
    let server = Server::new(vec![]);
    let fallback = server.bridge.test_server.as_ref().unwrap().0.clone();
    let session = Session::connect(vec![stalled, fallback], Duration::from_millis(500))
        .await
        .unwrap();
    assert_eq!(session.version.as_deref(), Some("test"));
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.sessions, 1);
    assert!(trace.tools.is_empty());
}

#[tokio::test]
async fn idle_connection_expires_and_next_read_opens_a_new_session() {
    let server = Server::new(vec![Response::Ok, Response::Ok, Response::Ok]);
    let cache = &server.bridge.session;
    server.bridge.titles().await.unwrap();
    {
        let mut guard = cache.lock().await;
        let session = guard.as_mut().unwrap();
        session.expiry.take().unwrap().abort();
        session.keep_alive(cache, Duration::from_millis(20));
        // Simulate an exchange that holds the cache past the original deadline.
        tokio::time::sleep(Duration::from_millis(40)).await;
        session.keep_alive(cache, Duration::from_millis(100));
    }
    tokio::task::yield_now().await;
    assert!(cache.lock().await.is_some());
    server.bridge.wait_for_idle_release().await;
    assert_eq!(server.bridge.titles().await.unwrap(), ["Grid"]);
    assert_eq!(server.bridge.titles().await.unwrap(), ["Grid"]);
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.sessions, 2);
    assert_eq!(trace.tools, ["list_library_scripts"; 3]);
}

#[tokio::test]
async fn local_and_watched_installs_bind_to_the_confirmed_revision() {
    use asm_core::{index::Index, library::Library, watched::native};
    for watched in [false, true] {
        let profile = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(dir.path()).unwrap();
        let file = "file.js";
        let code = "/**\n * name: Custom Title\n * description: A B\n */\n// license\nlet a = 1;";
        lib.save(file, code, None).unwrap();
        let mut index = Index::default();
        let item = if watched {
            native::add(profile.path(), dir.path()).unwrap();
            native::scan(profile.path(), &mut index)
                .unwrap()
                .remove(0)
                .scripts
                .remove(0)
        } else {
            index.local_listing(&lib).unwrap().remove(0)
        };
        let read = || match &item.folder {
            Some(path) => native::read_script(profile.path(), std::path::Path::new(path), file),
            None => lib.read(file),
        };
        let revision = lib.install_revision(&item).unwrap();
        let server = Server::new(vec![
            Response::Ok,
            Response::Missing,
            Response::Missing,
            Response::Missing,
            Response::Missing,
            Response::Ok,
        ]);
        let changed = code.replace("a = 1", "a = 2");
        assert_eq!(changed.len(), code.len());
        lib.save(file, &changed, Some(code)).unwrap();
        let title = &item.info.name;
        assert!(
            server
                .bridge
                .install_revision(file, &read().unwrap(), title, &revision, || lib
                    .verify_install(file, code)
                    .map_err(|e| e.to_string()))
                .await
                .is_err()
        );
        assert!(
            server
                .bridge
                .install_revision(file, code, "different", &revision, || panic!(
                    "invalid title"
                ))
                .await
                .is_err()
        );
        assert_eq!(server.trace.lock().unwrap().sessions, 0);
        lib.save(file, code, Some(&changed)).unwrap();
        assert_eq!(
            server
                .bridge
                .install_revision(file, &read().unwrap(), title, &revision, || lib
                    .verify_install(file, code)
                    .map_err(|e| e.to_string()))
                .await,
            Ok(true)
        );
        assert_eq!(
            server.trace.lock().unwrap().writes,
            [json!({"title":"Custom Title","description":"A B","code":code})]
        );
        if watched {
            native::remove(profile.path(), &dir.path().canonicalize().unwrap()).unwrap();
            assert!(read().is_err());
        }
        lib.save(file, "// replaced", Some(code)).unwrap();
        assert!(lib.install_revision(&item).is_err());
    }
}

#[tokio::test]
async fn import_install_refuses_a_same_title_replacement_after_save() {
    use asm_core::{
        import::{Fields, native::Batch},
        library::Library,
    };
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("input.js");
    std::fs::write(&path, "// original").unwrap();
    let lib = Library::open(&temp.path().join("out")).unwrap();
    let batch = Batch::read(vec![path])
        .unwrap()
        .edited(Fields {
            name: "Example".into(),
            description: "Test".into(),
        })
        .unwrap();
    let row = batch.save(&lib, &[0]).unwrap().remove(0);
    let code = lib.read(&row.file).unwrap();
    let server = Server::new(vec![
        Response::Ok,
        Response::Missing,
        Response::Missing,
        Response::Missing,
        Response::Missing,
        Response::Ok,
    ]);
    lib.save(
        &row.file,
        &code.replace("original", "modified"),
        Some(&code),
    )
    .unwrap();
    assert!(
        server
            .bridge
            .install_revision(
                &row.file,
                &lib.read(&row.file).unwrap(),
                &row.name,
                &row.revision,
                || panic!("unexpected verification")
            )
            .await
            .is_err()
    );
    assert_eq!(server.trace.lock().unwrap().sessions, 0);
    lib.save(&row.file, &code, Some(&lib.read(&row.file).unwrap()))
        .unwrap();
    assert_eq!(
        server
            .bridge
            .install_revision(&row.file, &code, &row.name, &row.revision, || lib
                .verify_install(&row.file, &code)
                .map_err(|e| e.to_string()))
            .await,
        Ok(true)
    );
    assert_eq!(
        server.trace.lock().unwrap().writes,
        [json!({"title":"Example","description":"Test","code":code})]
    );
}

#[tokio::test]
async fn health_distinguishes_permission_failures_from_disconnects() {
    let server = Server::new(vec![
        Response::Tool,
        Response::Text("not permission data"),
        Response::Text(
            r#"{"permissions":{"fileSystem":false,"network":true},"roots":[],"desktopPath":"","desktopAllowed":true}"#,
        ),
        Response::Drop,
    ]);
    let denied = server.bridge.health().await.unwrap();
    assert_eq!(denied.version.as_deref(), Some("test"));
    assert_eq!(denied.access.unwrap_err(), "denied");
    assert!(server.bridge.health().await.unwrap().access.is_err());
    let access = server.bridge.health().await.unwrap().access.unwrap();
    assert_eq!(access.permissions.network, Some(true));
    assert_eq!(access.permissions.ai, None);
    assert!(!access.desktop_allowed);
    assert!(server.bridge.health().await.is_err());
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.tools, ["execute_script"; 4]);
    assert!(trace.writes.is_empty());
}

#[tokio::test]
async fn migrated_duplicate_titles_stay_local_after_edit() {
    use asm_core::{
        community::registry, index::Index, library::Library, listing::Inventory, profile,
        reconcile::Edits,
    };
    use std::fs;
    let fixture: Value =
        serde_json::from_str(include_str!("../../core/tests/fixtures/library.json")).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("electron");
    let dest = temp.path().join("tauri");
    let old = Library::open(&source.join("MyScripts")).unwrap();
    fs::write(
        source.join("config.json"),
        include_bytes!("../../core/tests/fixtures/profile.json"),
    )
    .unwrap();
    for row in fixture["local"].as_array().unwrap() {
        let content = format!(
            "/**\n * name: {}\n * version: {}\n * description: {}\n */\n// fixture",
            row["name"].as_str().unwrap(),
            row["version"].as_str().unwrap(),
            row["description"].as_str().unwrap()
        );
        old.save(row["file"].as_str().unwrap(), &content, None)
            .unwrap();
    }
    profile::migrate(&source, &dest, "en").unwrap();
    assert_eq!(profile::favorites(&dest).unwrap(), ["grid"]);
    let library = Library::existing(&dest.join("MyScripts")).unwrap();
    let mut index = Index::default();
    let local = index.local_listing(&library).unwrap();
    assert_eq!(local.len(), 2);
    assert!(local.iter().all(|item| item.info.name == "Grid"));
    let entries = registry::parse(
        "https://raw.githubusercontent.com/fixture/catalog/main/registry.json",
        &serde_json::to_vec(&json!({"scripts":fixture["community"]})).unwrap(),
        b"[]",
    )
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, local[0].info.name);
    assert_eq!(entries[0].problem, None);
    let server = Server::new(vec![Response::Fixture(fixture["mcp"].clone())]);
    let titles = server.bridge.titles().await.unwrap();
    assert_eq!(titles, ["Grid", "Remote"]);
    assert_eq!(Inventory::new(&local, &titles, &[]).remote_only, ["Remote"]);
    let mut edits = Edits::default();
    assert!(edits.compare(&local, &[], &titles).is_empty());
    let original = old.read("grid.js").unwrap();
    library
        .save(
            "grid.js",
            &format!("{original}\n// changed"),
            Some(&original),
        )
        .unwrap();
    let changed = index.local_listing(&library).unwrap();
    assert_ne!(changed, local);
    assert!(edits.compare(&changed, &[], &titles).is_empty());
    assert_eq!(old.read("grid.js").unwrap(), original);
    let trace = server.trace.lock().unwrap();
    assert_eq!(trace.tools, ["list_library_scripts"]);
    assert!(trace.writes.is_empty());
}
