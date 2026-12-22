#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use asm_affinity::{Bridge, text};
use serde_json::json;
use tauri::State;

#[tauri::command]
async fn library(bridge: State<'_, Bridge>) -> Result<Vec<String>, String> {
    let list = bridge.call("list_library_scripts", json!({})).await?;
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

#[tauri::command]
async fn read_script(bridge: State<'_, Bridge>, title: String) -> Result<String, String> {
    let code = text(
        &bridge
            .call("read_library_script", json!({"title":title}))
            .await?,
    );
    if code.is_empty() {
        return Err("Empty script".into());
    }
    Ok(code)
}

#[tauri::command]
async fn run(bridge: State<'_, Bridge>, code: String) -> Result<String, String> {
    let result = bridge
        .call("execute_script", json!({"script":code}))
        .await?;
    Ok(text(&result))
}

fn main() {
    tauri::Builder::default()
        .manage(Bridge::default())
        .invoke_handler(tauri::generate_handler![library, read_script, run])
        .run(tauri::generate_context!())
        .expect("failed to start Script Manager");
}
