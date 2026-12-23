use std::{
    fs,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut list = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        assert!(!path.is_symlink(), "Unexpected symlink {}", path.display());
        if path.is_dir() {
            assert_ne!(path.file_name().unwrap(), "node_modules");
            list.extend(files(&path));
        } else {
            list.push(path);
        }
    }
    list
}

#[test]
fn rust_ui_has_no_manual_script_entry_points() {
    let base = root().join("ui");
    let html = fs::read_to_string(base.join("index.html")).unwrap();
    assert!(html.contains("data-trunk rel=\"rust\""));
    assert!(!html.to_lowercase().contains("<script"));
    for dir in [base.join("src"), root().join("assets")] {
        for path in files(&dir) {
            assert!(
                !matches!(
                    path.extension().and_then(|v| v.to_str()),
                    Some("js" | "cjs" | "mjs" | "ts" | "jsx" | "tsx")
                ),
                "{}",
                path.display()
            );
        }
    }
}

// Trunk emits one integrity attribute per compiled asset. Bind each digest
// to its own link so a stale file cannot pass by matching a different tag.
fn check_integrity(html: &str, name: &str, bytes: &[u8]) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha384};
    let href = format!(r#"href="/{name}""#);
    let digest = STANDARD.encode(Sha384::digest(bytes));
    let integrity = format!(r#"integrity="sha384-{digest}""#);
    let mut links = html
        .split("<link ")
        .skip(1)
        .filter_map(|s| s.split_once('>'));
    assert!(
        links.any(|(tag, _)| tag.contains(&href) && tag.contains(&integrity)),
        "Missing or mismatched Trunk integrity for {name}"
    );
}

#[test]
#[ignore = "run after trunk build"]
fn packaged_webview_loads_local_wasm_and_only_generated_bindings() {
    let dir = std::env::var_os("ASM_UI_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("ui/dist"));
    for name in [
        "Lucide-LICENSE.txt",
        "icon.png",
        "updatescript.png",
        "resource-mcp-wordmark.svg",
        "resource-affinity-mcp-guide.jpg",
    ] {
        let expected = fs::read(root().join("assets").join(name)).unwrap();
        let packaged = fs::read(dir.join("assets").join(name))
            .unwrap_or_else(|error| panic!("Missing packaged asset {name}: {error}"));
        assert!(
            !expected.is_empty() && packaged == expected,
            "Invalid packaged asset {name}"
        );
    }
    let html = fs::read_to_string(dir.join("index.html")).unwrap();
    assert_eq!(html.matches("<script").count(), 1);
    assert!(html.contains("TrunkApplicationStartupFailed"));
    let mut js = 0;
    let mut wasm = 0;
    let mut styles = 0;
    for path in files(&dir) {
        let name = path.file_name().unwrap().to_str().unwrap();
        if path == dir.join(".trunk-lock") {
            assert_eq!(path.metadata().unwrap().len(), 0);
            continue;
        }
        let extension = path.extension().and_then(|v| v.to_str());
        if matches!(extension, Some("jpg" | "png" | "svg" | "txt")) {
            assert!(path.starts_with(dir.join("assets")));
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        if matches!(extension, Some("js" | "css" | "wasm")) {
            check_integrity(&html, name, &bytes);
        }
        if matches!(extension, Some("js" | "html" | "wasm")) {
            for forbidden in [
                "switch_profile",
                "profiles.switch",
                "Application.shortVersion",
                "Environment.fileSystemRoots",
                "Document.current.sessionUuid",
            ] {
                assert!(
                    memchr::memmem::find(&bytes, forbidden.as_bytes()).is_none(),
                    "Unexpected WebView content {forbidden} found in {}",
                    path.display()
                );
            }
        }
        match extension {
            Some("js") => {
                js += 1;
                assert_eq!(path.parent(), Some(dir.as_path()));
                assert!(name.starts_with("asm-ui") && html.contains(name));
                let glue = std::str::from_utf8(&bytes).unwrap();
                assert!(glue.contains("WebAssembly") && glue.contains("__wbindgen"));
            }
            Some("wasm") => {
                wasm += 1;
                assert!(name.starts_with("asm-ui") && html.contains(name));
                assert!(bytes.starts_with(b"\0asm"));
            }
            Some("css") => styles += 1,
            Some("html") => assert_eq!(path, dir.join("index.html")),
            _ => panic!("Unexpected webview file {}", path.display()),
        }
    }
    assert_eq!((js, wasm, styles), (1, 1, 3));
}

#[test]
fn webview_permissions_are_local_and_minimal() {
    use serde_json::{Value, json};
    let native = root().join("src-tauri");
    let config: Value =
        serde_json::from_slice(&fs::read(native.join("tauri.conf.json")).unwrap()).unwrap();
    let security = &config["app"]["security"];
    assert_eq!(
        security["capabilities"],
        json!([{
            "identifier":"main-window",
            "windows":["main"],
            "permissions":["core:window:allow-start-dragging","core:event:allow-listen","core:event:allow-unlisten"]
        }])
    );
    assert!(security.get("devCsp").is_none());
    assert!(
        security
            .get("dangerousDisableAssetCspModification")
            .is_none()
    );
    let mut directives = std::collections::BTreeMap::new();
    for directive in security["csp"].as_str().unwrap().split(';') {
        let mut words = directive.split_whitespace();
        let name = words.next().unwrap();
        assert!(directives.insert(name, words.collect::<Vec<_>>()).is_none());
    }
    assert_eq!(directives["default-src"], ["'self'"]);
    assert_eq!(directives["script-src"], ["'self'", "'wasm-unsafe-eval'"]);
    assert_eq!(
        directives["connect-src"],
        ["ipc:", "http://ipc.localhost", "'self'"]
    );
    assert_eq!(
        directives["img-src"],
        [
            "'self'",
            "data:",
            "blob:",
            "https://raw.githubusercontent.com"
        ]
    );
    assert_eq!(directives["style-src"], ["'self'", "'unsafe-inline'"]);
    for key in ["base-uri", "form-action", "object-src", "frame-src"] {
        assert_eq!(directives[key], ["'none'"]);
    }
    assert_eq!(directives.len(), 9);
    for entry in fs::read_dir(native).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if name
            .strip_prefix("tauri.")
            .is_some_and(|suffix| suffix.ends_with(".conf.json"))
        {
            let overlay: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert!(
                overlay["app"].get("security").is_none(),
                "{name} overrides webview policy"
            );
        }
    }
}

#[test]
fn fallible_commands_use_shared_errors() {
    use syn::{GenericArgument, Item, PathArguments, ReturnType, Type};

    let mut checked = 0;
    for file in files(&root().join("src-tauri/src")) {
        if file.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let source = syn::parse_file(&fs::read_to_string(file).unwrap()).unwrap();
        for item in source.items {
            let Item::Fn(function) = item else { continue };
            if !function.attrs.iter().any(|a| {
                a.path()
                    .segments
                    .last()
                    .is_some_and(|s| s.ident == "command")
            }) {
                continue;
            }
            let name = &function.sig.ident;
            // These commands return a value or unit directly.
            if matches!(
                name.to_string().as_str(),
                "message"
                    | "protect_editor"
                    | "panel_begin"
                    | "panel_cancel"
                    | "editor_begin"
                    | "editor_cancel"
                    | "docs_begin"
                    | "docs_cancel"
                    | "docs_progress"
            ) {
                continue;
            }
            let ReturnType::Type(_, output) = &function.sig.output else {
                panic!("{name} has no result")
            };
            let Type::Path(path) = output.as_ref() else {
                panic!("{name} must return Result")
            };
            let result = path.path.segments.last().unwrap();
            assert!(result.ident == "Result", "{name} must return Result");
            let PathArguments::AngleBracketed(args) = &result.arguments else {
                panic!("{name} has no error type")
            };
            assert!(
                matches!(args.args.last(), Some(GenericArgument::Type(Type::Path(t))) if t.path.is_ident("CommandError")),
                "{name} must return CommandError"
            );
            checked += 1;
        }
    }
    assert!(checked >= 49, "Only found {checked} fallible commands");
}
