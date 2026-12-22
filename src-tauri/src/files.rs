use asm_core::archive::{MAX_ARCHIVE, decode};
use serde::Serialize;
use std::{fs, io::Read, path::Path};
use tauri::AppHandle;

#[tauri::command]
pub fn open_target(app: AppHandle, target: String) -> Result<(), String> {
    match target.as_str() {
        "issues" => open::that("https://github.com/JiriKrblich/Affinity-script-manager/issues"),
        "official" => open::that("https://sdk.affinity.studio/"),
        "mcp" => open::that("https://github.com/Stolgeth/mcp.af"),
        "guide" => open::that("https://bolloplayer.github.io/affinity-mcp-setup/"),
        "manager" | "github" => {
            open::that("https://github.com/JiriKrblich/Affinity-script-manager")
        }
        "folder" => open::that(crate::profiles::library_path(&app)?),
        _ => return Err("Unknown destination".into()),
    }
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Draft {
    name: String,
    code: String,
}

fn import(path: &Path) -> Result<Vec<Draft>, String> {
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_ARCHIVE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_ARCHIVE {
        return Err("File exceeds 16 MiB".into());
    }
    if ext == "js" {
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("Invalid filename")?
            .to_owned();
        return Ok(vec![Draft {
            name,
            code: String::from_utf8(bytes).map_err(|e| e.to_string())?,
        }]);
    }
    if !matches!(ext.as_str(), "afscript" | "afscripts") {
        return Err("Unsupported file".into());
    }
    let archive = decode(&bytes, ext == "afscripts").ok_or("Invalid Affinity archive")?;
    let field = |s: &str| {
        s.replace(['\n', '\r', '\u{2028}', '\u{2029}'], " ")
            .replace("*/", "* /")
    };
    Ok(archive
        .scripts
        .into_iter()
        .map(|s| Draft {
            name: format!(
                "{}.js",
                s.name
                    .replace(['/', '\\', ':', '<', '>', '"', '|', '?', '*'], "-")
            ),
            code: format!(
                "/**\n * name: {}\n * description: {}\n */\n\n{}",
                field(&s.name),
                field(&s.description),
                s.code
            ),
        })
        .collect())
}

#[tauri::command]
pub async fn pick_scripts() -> Result<Vec<Draft>, String> {
    let files = rfd::AsyncFileDialog::new()
        .add_filter("Scripts", &["js", "afscript", "afscripts"])
        .pick_files()
        .await
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let mut drafts = Vec::new();
        let mut bytes = 0;
        for file in files {
            for draft in import(file.path())? {
                bytes += draft.code.len();
                if bytes > 64 * 1024 * 1024 || drafts.len() >= 1000 {
                    return Err("Select fewer scripts at once".into());
                }
                drafts.push(draft);
            }
        }
        Ok(drafts)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_selection_preserves_order_and_source() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures/collection.afscripts");
        let scripts = import(&path).unwrap();
        assert_eq!(scripts[0].name, "Příliš žlutý.js");
        assert!(scripts[0].code.ends_with(r#"throw Error("+ltit +gfnC");"#));
        assert_eq!(scripts[1].name, "Hello.js");
    }
}
