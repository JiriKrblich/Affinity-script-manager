use std::{collections::BTreeMap, sync::LazyLock};

pub const CATALOGS: [(&str, &str); 8] = [
    ("en", include_str!("../../locales/en.json")),
    ("cs", include_str!("../../locales/cs.json")),
    ("ja", include_str!("../../locales/ja.json")),
    ("zh-CN", include_str!("../../locales/zh-CN.json")),
    ("ko", include_str!("../../locales/ko.json")),
    ("de", include_str!("../../locales/de.json")),
    ("fr", include_str!("../../locales/fr.json")),
    ("es", include_str!("../../locales/es.json")),
];

pub fn initial_language(locale: &str) -> &'static str {
    let mut parts = locale
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .split(['-', '_']);
    let base = parts.next().unwrap_or_default();
    if base.eq_ignore_ascii_case("zh") {
        return if parts.any(|part| {
            ["CN", "SG", "Hans"]
                .iter()
                .any(|tag| part.eq_ignore_ascii_case(tag))
        }) {
            "zh-CN"
        } else {
            "en"
        };
    }
    CATALOGS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(base))
        .map_or("en", |v| v.0)
}

type Messages = BTreeMap<String, String>;
static ENGLISH: LazyLock<Messages> =
    LazyLock::new(|| serde_json::from_str(CATALOGS[0].1).expect("invalid English translation"));

#[derive(PartialEq)]
pub struct Dictionary(Messages);

impl Dictionary {
    pub fn new(language: &str) -> Self {
        let locale = initial_language(language);
        if locale == "en" {
            return Self(Messages::new());
        }
        let source = CATALOGS.iter().find(|v| v.0 == locale).unwrap().1;
        Self(serde_json::from_str(source).expect("invalid bundled translation"))
    }
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.0
            .get(key)
            .or_else(|| ENGLISH.get(key))
            .map_or(key, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_languages() {
        for (locale, expected) in [
            ("cs-CZ", "cs"),
            ("ja-JP", "ja"),
            ("ko-KR", "ko"),
            ("zh-Hans-CN", "zh-CN"),
            ("zh-CN", "zh-CN"),
            ("zh_CN", "zh-CN"),
            ("zh_CN.UTF-8", "zh-CN"),
            ("zh-cmn-Hans-CN", "zh-CN"),
            ("zh-Hant-TW", "en"),
            ("cs_CZ.UTF-8", "cs"),
            ("zh-SG", "zh-CN"),
            ("zh-TW", "en"),
            ("de-DE", "de"),
            ("fr-CA", "fr"),
            ("es-MX", "es"),
            ("it-IT", "en"),
            ("", "en"),
        ] {
            assert_eq!(initial_language(locale), expected);
        }
    }

    fn variables(text: &str) -> Vec<&str> {
        let mut values: Vec<_> = text
            .split('{')
            .skip(1)
            .filter_map(|s| s.split_once('}').map(|v| v.0))
            .collect();
        values.sort_unstable();
        values
    }

    #[test]
    fn missing_translation_uses_english_then_the_key() {
        let partial = Dictionary(Messages::from([(
            "nav.community".into(),
            "Komunita".into(),
        )]));
        assert_eq!(partial.get("nav.community"), "Komunita");
        assert_eq!(
            partial.get("docs.topicCount"),
            Dictionary::new("en").get("docs.topicCount")
        );
        assert_eq!(partial.get("no.such.key"), "no.such.key");
    }

    #[test]
    fn translations_match() {
        let english = Dictionary::new("en");
        assert!(english.get("docs.topicCount").contains("{count}"));
        for (language, raw) in CATALOGS {
            let translated = Dictionary::new(language);
            // Validate the actual file before applying any runtime fallback.
            let messages: Messages = serde_json::from_str(raw).unwrap();
            assert!(ENGLISH.keys().eq(messages.keys()));
            for (key, value) in ENGLISH.iter() {
                let t = translated.get(key);
                assert_eq!(t, messages[key]);
                assert!(!t.trim().is_empty(), "{language}: {key}");
                assert_eq!(variables(value), variables(t), "{language}: {key}");
            }
        }
    }
}
