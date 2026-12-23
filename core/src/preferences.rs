use crate::language::{CATALOGS, initial_language};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub language: String,
    pub appearance: String,
    pub tone: String,
    pub glass: bool,
    pub size: u8,
    pub wrap: bool,
    pub tabs: bool,
    pub tab_size: u8,
    pub collapsed: bool,
    pub start: String,
    pub details: bool,
    pub featured: bool,
    pub local_view: String,
    pub favorites_view: String,
    pub updates_view: String,
    pub community_view: String,
    pub editor_sort: String,
}
pub const TONES: [&str; 5] = ["Midnight", "Ink", "Slate", "Graphite", "Charcoal"];
pub const SIZES: [u8; 8] = [11, 12, 13, 14, 15, 16, 18, 20];
pub const STARTS: [&str; 5] = ["local", "favorites", "updates", "community", "develop"];
pub const VIEWS: [&str; 3] = ["list", "compact", "grid"];

impl Default for Preferences {
    fn default() -> Self {
        Self::from_legacy(&Value::Null, &Value::Null, "en", cfg!(target_os = "macos"))
    }
}

impl Preferences {
    fn view_slot(&mut self, page: &str) -> Option<&mut String> {
        match page {
            "local" => Some(&mut self.local_view),
            "favorites" => Some(&mut self.favorites_view),
            "updates" => Some(&mut self.updates_view),
            "community" => Some(&mut self.community_view),
            _ => None,
        }
    }

    pub fn set_view(&mut self, page: &str, mode: &str) {
        if VIEWS.contains(&mode)
            && let Some(slot) = self.view_slot(page)
        {
            mode.clone_into(slot);
        }
    }
    pub fn view(&self, page: &str) -> &str {
        match page {
            "favorites" => &self.favorites_view,
            "updates" => &self.updates_view,
            "community" => &self.community_view,
            _ => &self.local_view,
        }
    }

    pub fn editor_order(&self) -> crate::listing::Order {
        use crate::listing::Order;
        match self.editor_sort.as_str() {
            "size" => Order::Size,
            "modified" => Order::Modified,
            _ => Order::Name,
        }
    }

    pub fn from_legacy(config: &Value, storage: &Value, locale: &str, mac: bool) -> Self {
        Self::import_legacy(config, storage, locale, mac).0
    }

    /// The export may be empty or contain only a legacy sidebar flag.
    /// Report a workspace import only when a supported visual setting was read.
    pub(crate) fn import_legacy(
        config: &Value,
        storage: &Value,
        locale: &str,
        mac: bool,
    ) -> (Self, bool) {
        let used = std::cell::Cell::new(false);
        let get = |key: &str| storage[format!("workspace.{key}")].as_str();
        let choice = |key: &str, choices: &[&str]| {
            get(key)
                .filter(|v| choices.contains(v))
                .inspect(|_| used.set(true))
        };
        let flag = |key: &str, fallback: bool| {
            choice(key, &["yes", "no"]).map_or(fallback, |v| v == "yes")
        };
        let text = |key: &str, choices: &[&str], fallback: &str| {
            choice(key, choices).unwrap_or(fallback).to_owned()
        };
        let preferences = Self {
            language: match &config["language"] {
                Value::Null => initial_language(locale),
                Value::String(code) if CATALOGS.iter().any(|(id, _)| id == code) => code.as_str(),
                _ => "en",
            }
            .into(),
            appearance: text("appearance", &["light", "dark"], "dark"),
            tone: text("tone", &TONES, "Midnight"),
            glass: flag("liquidGlass", mac),
            size: get("size")
                .and_then(|v| v.parse().ok())
                .filter(|v| SIZES.contains(v))
                .inspect(|_| used.set(true))
                .unwrap_or(13),
            wrap: flag("wrap", true),
            tabs: config["editorIndentStyle"] == "tabs",
            tab_size: config["editorTabSize"]
                .as_u64()
                .filter(|v| (1..=8).contains(v))
                .unwrap_or(2) as u8,
            collapsed: storage["sidebar-collapsed"]
                .as_str()
                .map(|v| v == "1")
                .or(config["sidebarCollapsed"].as_bool())
                .unwrap_or(false),
            start: text("start", &STARTS, "local"),
            details: flag("details", true),
            featured: flag("featured", true),
            local_view: text("view.local", &VIEWS, "list"),
            favorites_view: text("view.favorites", &VIEWS, "list"),
            updates_view: text("view.updates", &VIEWS, "compact"),
            community_view: text("view.community", &VIEWS, "grid"),
            editor_sort: text("sort.editor", &["name", "modified", "size"], "name"),
        };
        (preferences, used.get())
    }

    pub fn start_page(&self) -> &'static str {
        STARTS
            .into_iter()
            .find(|page| *page == self.start)
            .unwrap_or("local")
    }
    pub fn valid(&self) -> bool {
        initial_language(&self.language) == self.language
            && matches!(self.appearance.as_str(), "light" | "dark")
            && TONES.contains(&self.tone.as_str())
            && SIZES.contains(&self.size)
            && (1..=8).contains(&self.tab_size)
            && STARTS.contains(&self.start.as_str())
            && [
                &self.local_view,
                &self.favorites_view,
                &self.updates_view,
                &self.community_view,
            ]
            .iter()
            .all(|v| VIEWS.contains(&v.as_str()))
            && matches!(self.editor_sort.as_str(), "name" | "modified" | "size")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn explicit_legacy_language_takes_precedence_over_the_system() {
        for (id, _) in CATALOGS {
            let pref =
                Preferences::from_legacy(&json!({"language":id}), &Value::Null, "cs-CZ", false);
            assert_eq!(pref.language, id);
        }
        for (value, expected) in [
            (Value::Null, "cs"),
            (json!(123), "en"),
            (json!("de-AT"), "en"),
            (json!("../cs"), "en"),
        ] {
            let pref =
                Preferences::from_legacy(&json!({"language":value}), &Value::Null, "cs-CZ", false);
            assert_eq!(pref.language, expected);
        }
    }

    #[test]
    fn platform_defaults_and_bad_values() {
        for mac in [false, true] {
            let pref = Preferences::from_legacy(
                &json!({"editorTabSize":-1}),
                &json!({"workspace.size":"600","workspace.tone":"custom","workspace.start":"none"}),
                "cs-CZ",
                mac,
            );
            assert!(pref.valid());
            assert_eq!(pref.language, "cs");
            assert_eq!(pref.glass, mac);
            assert_eq!(pref.appearance, "dark");
            assert_eq!(pref.tab_size, 2);
            assert_eq!(pref.size, 13);
        }
    }
    #[test]
    fn startup_routes_round_trip() {
        for page in STARTS {
            let pref =
                Preferences::from_legacy(&json!({}), &json!({"workspace.start":page}), "cs", false);
            let restored: Preferences =
                serde_json::from_value(serde_json::to_value(pref).unwrap()).unwrap();
            assert_eq!(restored.start_page(), page);
        }
        let invalid = Preferences {
            start: "invalid".into(),
            ..Default::default()
        };
        assert_eq!(invalid.start_page(), "local");
        assert!(!invalid.valid());
    }
    #[test]
    fn exported_settings_win_over_defaults() {
        let old = serde_json::from_str(include_str!("../tests/fixtures/profile.json")).unwrap();
        let pref = Preferences::from_legacy(
            &old,
            &json!({"workspace.appearance":"light","workspace.liquidGlass":"no","workspace.wrap":"no","sidebar-collapsed":"0","workspace.view.local":"grid"}),
            "en",
            true,
        );
        assert!(pref.valid());
        assert!(!pref.collapsed && !pref.glass && !pref.wrap && pref.tabs);
        assert_eq!(pref.tab_size, 4);
        assert_eq!(pref.local_view, "grid");
        assert_eq!(pref.appearance, "light");
    }
}
