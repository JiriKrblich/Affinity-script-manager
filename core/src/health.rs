use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub version: Option<String>,
    pub latency_ms: u64,
    pub access: Result<Access, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    pub permissions: Permissions,
    pub roots: Vec<String>,
    #[serde(default)]
    pub desktop_path: String,
    #[serde(default)]
    pub desktop_allowed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub file_system: bool,
    #[serde(default)]
    pub network: Option<bool>,
    #[serde(rename = "genAI", default)]
    pub ai: Option<bool>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Access {
    pub fn parse(log: &str) -> Result<Self, String> {
        let mut access: Self =
            serde_json::from_str(log.trim().lines().next_back().unwrap_or_default())
                .map_err(|e| format!("Invalid Affinity permission response: {e}"))?;
        let normalized = |s: &str| {
            let p = std::path::Path::new(s);
            if !p.is_absolute()
                || p.components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return None;
            }
            Some(if cfg!(windows) {
                std::path::PathBuf::from(s.to_lowercase())
            } else {
                p.to_owned()
            })
        };
        access.desktop_allowed = access.permissions.file_system
            && normalized(&access.desktop_path).is_some_and(|desktop| {
                access
                    .roots
                    .iter()
                    .filter_map(|s| normalized(s))
                    .any(|root| desktop.starts_with(root))
            });
        Ok(access)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn permission_requires_a_matching_absolute_root() {
        let base = std::env::temp_dir();
        for (root, enabled, expected) in [
            (base.clone(), true, true),
            (base.join("Desktop"), true, true),
            (base.join("Desk"), true, false),
            (base.join("Desktop"), false, false),
            ("".into(), true, false),
            (base.join("Desktop/.."), true, false),
        ] {
            let value = serde_json::json!({"permissions":{"fileSystem":enabled,"network":true,"genAI":false},"roots":[root],"desktopPath":base.join("Desktop")});
            let a = Access::parse(&format!("notice\n{value}\n")).unwrap();
            assert_eq!(a.desktop_allowed, expected);
            assert_eq!(a.permissions.ai, Some(false));
        }
    }
    #[test]
    fn malformed_does_not_mean_denied() {
        for value in [
            "",
            "not JSON",
            r#"{"permissions":{},"roots":[]}"#,
            r#"{"permissions":{"fileSystem":true}}"#,
        ] {
            assert!(Access::parse(value).is_err());
        }
    }
}
