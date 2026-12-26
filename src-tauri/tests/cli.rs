//! Exercise the real headless executable with a disposable user profile.
#![cfg(unix)]
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn invoke(home: &Path, args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_affinity-script-manager"))
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env_remove("DISPLAY")
        .current_dir(home)
        .args(["--cli", "--json"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{args:?} {output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn local_workflow_without_window_or_affinity() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let run = |args: &[&str], ok| invoke(home, args, ok);
    let source = home.join("Test script.js");
    fs::write(&source, "// first").unwrap();
    let install = ["install", "--local", "Test script.js"];
    run(&["install", "--local", "Test script.js", "--dry-run"], true);
    assert_eq!(run(&["list"], true)["results"], serde_json::json!([]));
    run(&install, true);
    assert_eq!(run(&["list"], true)["results"][0]["file"], "Test script.js");
    fs::write(source, "// revised").unwrap();
    assert!(
        run(&install, false)["error"]
            .as_str()
            .unwrap()
            .contains("--yes")
    );
    run(&["install", "--local", "Test script.js", "--yes"], true);
    run(&["run", "test-script", "--dry-run"], true);
    run(&["uninstall", "test-script", "--dry-run"], true);
    run(&["uninstall", "test-script"], false);
    assert_eq!(run(&["list"], true)["results"].as_array().unwrap().len(), 1);
    run(&["update"], false);
    run(&["update", "test-script", "--all"], false);
}

#[test]
fn uses_custom_library_and_never_recreates_an_offline_folder() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let run = |args: &[&str], ok| invoke(home, args, ok);
    fs::write(home.join("one.js"), "// test").unwrap();
    let install = ["install", "--local", "one.js"];
    run(&install, true);
    let data = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join("data")
    };
    let root = fs::read_dir(data)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|dir| dir.join("MyScripts/one.js").exists())
        .unwrap();
    let custom = home.join("Custom Scripts");
    fs::write(
        root.join("config.json"),
        serde_json::json!({"scriptsDirectory": custom}).to_string(),
    )
    .unwrap();
    run(&install, false);
    assert!(!custom.exists());
    fs::create_dir(&custom).unwrap();
    run(&install, true);
    assert_eq!(
        fs::read_to_string(custom.join("one.js")).unwrap(),
        "// test"
    );
}
