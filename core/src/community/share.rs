use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Source {
    Template,
    Local(String),
    Affinity(String),
}

#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use crate::metadata;
    use url::Url;

    const ISSUES: &str = "https://github.com/JiriKrblich/Affinity-Community-Scripts/issues/new";
    pub const TEMPLATE: &str = "https://github.com/JiriKrblich/Affinity-Community-Scripts/issues/new?template=contribute-script.md";

    #[derive(Debug)]
    pub struct Draft {
        pub url: String,
        pub body: String,
    }

    impl Draft {
        pub fn new(code: &str, hint: &str) -> Result<Self, String> {
            if code.trim().is_empty() {
                return Err("Empty script".into());
            }
            let meta = metadata::parse(code, hint);
            let mut url = Url::parse(ISSUES).unwrap();
            url.query_pairs_mut()
                .append_pair("title", &format!("New script: {}", meta.name));
            // Keep Markdown inside the script from closing its enclosing code block.
            let width = code
                .split(|ch| ch != '`')
                .map(str::len)
                .max()
                .unwrap_or_default();
            let fence = "`".repeat(3.max(width + 1));
            let body = format!(
                "**Script Name:** {}\n\n**Author:** {}\n\n**Contact:** _(your email, website, …)_\n\n**Description:** {}\n\n**Preview image:** _(drag and drop a 16:9 preview image here)_\n\n**Version:** {}\n\n**Code:**\n\n{fence}js\n{code}\n{fence}\n",
                meta.name, meta.author, meta.description, meta.version
            );
            Ok(Self {
                url: url.into(),
                body,
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn title_is_the_only_query_field() {
            let code = format!(
                "/**\n * name: Mřížka &body=bad #2\n * author: J.\n * description: Lines\n * version: 1.0\n */\nconst secret = '```';\n{}",
                "x".repeat(8000)
            );
            let draft = Draft::new(&code, "grid.js").unwrap();
            let url = Url::parse(&draft.url).unwrap();
            assert_eq!(url.query_pairs().count(), 1);
            assert_eq!(
                url.query_pairs().next().unwrap().1,
                "New script: Mřížka &body=bad #2"
            );
            assert_eq!(url.fragment(), None);
            assert!(!draft.url.contains("secret"));
            assert!(draft.body.contains("**Version:** 1.0"));
            assert!(draft.body.contains("**Author:** J."));
            assert!(draft.body.contains("**Description:** Lines"));
            assert!(draft.body.ends_with(&format!("````js\n{code}\n````\n")));
        }
        #[test]
        fn missing_metadata_and_blank_scripts() {
            assert!(Draft::new(" \t", "a.js").is_err());
            for name in ["Grid.js", "Grid"] {
                let draft = Draft::new("return true;", name).unwrap();
                assert!(draft.body.starts_with("**Script Name:** Grid\n"));
                assert!(draft.body.ends_with("```js\nreturn true;\n```\n"));
            }
        }
    }
}
