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

#[test]
#[ignore = "run after trunk build"]
fn packaged_webview_loads_local_wasm_and_only_generated_bindings() {
    let dir = std::env::var_os("ASM_UI_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("ui/dist"));
    let html = fs::read_to_string(dir.join("index.html")).unwrap();
    assert_eq!(html.matches("<script").count(), 1);
    assert!(html.contains("TrunkApplicationStartupFailed"));
    let mut js = 0;
    let mut wasm = 0;
    for path in files(&dir) {
        let name = path.file_name().unwrap().to_str().unwrap();
        if path == dir.join(".trunk-lock") {
            assert_eq!(path.metadata().unwrap().len(), 0);
            continue;
        }
        match path.extension().and_then(|v| v.to_str()) {
            Some("js") => {
                js += 1;
                assert_eq!(path.parent(), Some(dir.as_path()));
                assert!(name.starts_with("asm-ui") && html.contains(name));
                let glue = fs::read_to_string(&path).unwrap();
                assert!(glue.contains("WebAssembly") && glue.contains("__wbindgen"));
            }
            Some("wasm") => {
                wasm += 1;
                assert!(name.starts_with("asm-ui") && html.contains(name));
                use std::io::Read;
                let mut magic = [0; 4];
                fs::File::open(&path)
                    .unwrap()
                    .read_exact(&mut magic)
                    .unwrap();
                assert_eq!(&magic, b"\0asm");
            }
            Some("css") => assert!(html.contains(name)),
            Some("html") => assert_eq!(path, dir.join("index.html")),
            Some("jpg" | "png" | "svg" | "txt") => assert!(path.starts_with(dir.join("assets"))),
            _ => panic!("Unexpected webview file {}", path.display()),
        }
    }
    assert_eq!((js, wasm), (1, 1));
}
