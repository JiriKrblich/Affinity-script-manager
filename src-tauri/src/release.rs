use crate::community::{client, json_file};
use asm_core::ipc::CommandError;
use semver::Version;

const LATEST: &str =
    "https://api.github.com/repos/JiriKrblich/Affinity-script-manager/releases/latest";

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

fn newer(bytes: &[u8], current: &str) -> Result<Option<String>, String> {
    let release: Release = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let tag = release.tag_name.trim();
    let version =
        Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|e| e.to_string())?;
    let current = Version::parse(current).map_err(|e| e.to_string())?;
    Ok((!release.draft
        && !release.prerelease
        && version.pre.is_empty()
        && version.cmp_precedence(&current).is_gt())
    .then(|| version.to_string()))
}

#[tauri::command]
pub async fn check_updates() -> Result<Option<String>, CommandError> {
    let bytes = json_file(&client().map_err(CommandError::Network)?, LATEST)
        .await
        .map_err(|e| CommandError::Network(e.detail))?;
    newer(&bytes, env!("CARGO_PKG_VERSION")).map_err(CommandError::InvalidInput)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_upgrade_only() {
        let check = |tag, draft, prerelease| {
            newer(
                serde_json::json!({"tag_name":tag,"draft":draft,"prerelease":prerelease})
                    .to_string()
                    .as_bytes(),
                "2.0.0-alpha.1",
            )
        };
        assert_eq!(
            check("v2.0.0", false, false).unwrap().as_deref(),
            Some("2.0.0")
        );
        for args in [
            ("1.4.2", false, false),
            ("2.1.0", true, false),
            ("2.1.0", false, true),
            ("v3.0.0-beta.1", false, false),
        ] {
            assert_eq!(check(args.0, args.1, args.2).unwrap(), None);
        }
        assert!(check("https://example.com", false, false).is_err());
        assert!(newer(b"{}", "1.0.0").is_err());
    }
    #[tokio::test]
    #[ignore = "requires GitHub"]
    async fn live_release() {
        eprintln!("Upgrade available: {:?}", check_updates().await.unwrap());
    }
}
