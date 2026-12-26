use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub struct Metadata {
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
}

pub fn stem(name: &str) -> String {
    let lower = name.to_lowercase();
    lower
        .strip_suffix(".js")
        .unwrap_or(&lower)
        .encode_utf16()
        .map(|n| {
            let c = char::from_u32(n as u32).unwrap_or('-');
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

pub fn renamed_file(input: &str) -> Option<String> {
    let normalized = stem(input.trim());
    let base = normalized.trim_matches('-');
    if base.is_empty() || base.len() > 252 {
        return None;
    }
    Some(format!("{base}.js"))
}

pub const LINE_BREAKS: [char; 4] = ['\r', '\n', '\u{2028}', '\u{2029}'];

pub fn field_content(line: &str) -> &str {
    let line = line.trim_start();
    line.strip_prefix('*').unwrap_or(line).trim_start()
}

pub fn parse(code: &str, file: &str) -> Metadata {
    let fallback = file.strip_suffix(".js").unwrap_or(file);
    let header = code
        .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .strip_prefix("/**")
        .and_then(|v| v.split_once("*/"))
        .map_or("", |v| v.0);
    let field = |key: &str| {
        header
            .split(LINE_BREAKS)
            .filter_map(|line| field_content(line).split_once(':'))
            .find_map(|(name, value)| {
                name.eq_ignore_ascii_case(key)
                    .then(|| value.trim().to_owned())
            })
            .unwrap_or_default()
    };
    let name = field("name");
    Metadata {
        name: if name.is_empty() {
            fallback.to_owned()
        } else {
            name
        },
        description: field("description"),
        version: field("version"),
        author: field("author"),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub struct Script {
    pub file: String,
    pub info: Metadata,
    pub size: u64,
    pub modified: u64,
    /// Full file digest. Empty for remote rows and unreadable placeholders.
    #[serde(default)]
    pub revision: String,
    pub folder: Option<String>,
}
impl Script {
    pub fn matches(&self, query: &str) -> bool {
        [
            &self.file,
            &self.info.name,
            &self.info.description,
            &self.info.author,
        ]
        .into_iter()
        .any(|s| s.to_lowercase().contains(query))
    }
    pub fn aliases(&self) -> [String; 2] {
        let file = self.file.to_lowercase();
        [
            file.strip_suffix(".js").unwrap_or(&file).to_owned(),
            self.info.name.to_lowercase(),
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_only() {
        let meta = parse(
            "\u{feff} /**\n* NAME: Název\n * description: A: B\n VERSION: 1.2\n * author: Jiří\n*/\n//name: bad",
            "x.js",
        );
        assert_eq!(
            meta,
            Metadata {
                name: "Název".into(),
                description: "A: B".into(),
                version: "1.2".into(),
                author: "Jiří".into()
            }
        );
        assert_eq!(
            parse("x; /**name: Not a header*/", "fallback.js").name,
            "fallback"
        );
    }
    #[test]
    fn legacy_header_line_boundaries_and_single_optional_star() {
        let info = parse(
            "/**name: Žluťoučký\r * version: 2\u{2028}author: Jiří\u{2029}description: A: B*/",
            "a.js",
        );
        assert_eq!(info.name, "Žluťoučký");
        assert_eq!(info.version, "2");
        assert_eq!(info.author, "Jiří");
        assert_eq!(info.description, "A: B");
        assert_eq!(parse("/****name: Extra*/", "d.js").name, "d");
    }

    #[test]
    fn shared_keys() {
        assert_eq!(stem("Grid 2"), stem("grid-2.JS"));
        assert_eq!(stem("A /B🍎.js"), "a--b--");
    }
}
