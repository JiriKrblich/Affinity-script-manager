use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub sha: String,
    pub date: String,
    pub message: String,
    pub version: String,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum RevisionAction {
    Copy,
    Install,
    Downgrade,
}

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub file: String,
    pub backup: Option<String>,
    pub installation: Option<Result<bool, String>>,
}

#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use super::*;
    use crate::community::registry::https;
    use percent_encoding::percent_decode_str;
    use serde_json::Value;
    use url::Url;

    pub struct Location {
        owner: String,
        repo: String,
        branch: String,
        path: Vec<String>,
    }
    pub fn valid_sha(s: &str) -> bool {
        s.len() == 40
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    }
    impl Location {
        pub fn parse(raw: &str) -> Result<Self, String> {
            let invalid = "Invalid GitHub script URL";
            let url = https(raw)
                .filter(|u| {
                    u.host_str() == Some("raw.githubusercontent.com")
                        && u.port().is_none()
                        && u.path().ends_with(".js")
                })
                .ok_or(invalid)?;
            let parts = url
                .path_segments()
                .ok_or(invalid)?
                .map(|s| {
                    let part = percent_decode_str(s).decode_utf8().map_err(|_| invalid)?;
                    if part.is_empty()
                        || matches!(part.as_ref(), "." | "..")
                        || part.contains(['/', '\\'])
                        || part.chars().any(char::is_control)
                    {
                        return Err(invalid);
                    }
                    Ok(part.into_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            let [owner, repo, rest @ ..] = parts.as_slice() else {
                return Err(invalid.into());
            };
            if ![owner, repo].iter().all(|part| {
                part.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            }) {
                return Err(invalid.into());
            }
            let rest = match rest {
                [refs, heads, tail @ ..] if refs == "refs" && heads == "heads" => tail,
                _ => rest,
            };
            let [branch, path @ ..] = rest else {
                return Err(invalid.into());
            };
            if path.is_empty() {
                return Err(invalid.into());
            }
            Ok(Self {
                owner: owner.clone(),
                repo: repo.clone(),
                branch: branch.clone(),
                path: path.to_vec(),
            })
        }
        pub fn api(&self) -> String {
            let mut url = Url::parse("https://api.github.com").unwrap();
            url.path_segments_mut()
                .unwrap()
                .extend(["repos", &self.owner, &self.repo, "commits"]);
            url.query_pairs_mut()
                .append_pair("sha", &self.branch)
                .append_pair("path", &self.path.join("/"))
                .append_pair("per_page", "10");
            url.into()
        }
        pub fn raw(&self, sha: &str) -> Result<String, String> {
            if !valid_sha(sha) {
                return Err("Invalid revision".into());
            }
            let mut url = Url::parse("https://raw.githubusercontent.com").unwrap();
            url.path_segments_mut()
                .unwrap()
                .extend([&self.owner, &self.repo])
                .push(sha)
                .extend(&self.path);
            Ok(url.into())
        }
    }

    pub fn commits(bytes: &[u8]) -> Result<Vec<Revision>, String> {
        let rows: Vec<Value> =
            serde_json::from_slice(bytes).map_err(|_| "Invalid GitHub history response")?;
        Ok(rows
            .into_iter()
            .take(10)
            .filter_map(|row| {
                let sha = row["sha"].as_str().filter(|s| valid_sha(s))?;
                let commit = &row["commit"];
                let date = commit["committer"]["date"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| commit["author"]["date"].as_str())
                    .unwrap_or_default();
                let message = commit["message"]
                    .as_str()
                    .unwrap_or_default()
                    .lines()
                    .next()
                    .unwrap_or_default();
                Some(Revision {
                    sha: sha.into(),
                    date: date.into(),
                    message: message.into(),
                    version: String::new(),
                })
            })
            .collect())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn github_locations() {
            let sha = "f".repeat(40);
            for branch in ["main", "refs/heads/main"] {
                let loc = Location::parse(&format!(
                    "https://raw.githubusercontent.com/user/repo/{branch}/scripts/A%20%23.js"
                ))
                .unwrap();
                assert_eq!(
                    loc.api(),
                    "https://api.github.com/repos/user/repo/commits?sha=main&path=scripts%2FA+%23.js&per_page=10"
                );
                assert_eq!(
                    loc.raw(&sha).unwrap(),
                    format!("https://raw.githubusercontent.com/user/repo/{sha}/scripts/A%20%23.js")
                );
                assert!(loc.raw("../main").is_err());
            }
            for bad in [
                "https://example.org/a/b/c/d.js",
                "https://raw.githubusercontent.com/a/b/refs/heads/file.js",
                "https://raw.githubusercontent.com/a/b/main/scripts%2Fa.js",
                "https://raw.githubusercontent.com/a/b/main/a.txt",
            ] {
                assert!(Location::parse(bad).is_err())
            }
        }
        #[test]
        fn bounded_history() {
            let mut rows:Vec<_>=(0..12).map(|i|serde_json::json!({"sha":format!("{i:040x}"),"commit":{"message":"title\nmore","author":{"date":"2026-01-01"}}})).collect();
            let decode = |rows: &Vec<Value>| commits(&serde_json::to_vec(rows).unwrap()).unwrap();
            assert_eq!(decode(&rows).len(), 10);
            rows[0]["sha"] = "invalid".into();
            let parsed = decode(&rows);
            assert_eq!(parsed.len(), 9);
            assert_eq!(parsed[0].message, "title");
            assert_eq!(parsed[0].date, "2026-01-01");
            assert!(commits(b"{}").is_err());
        }
    }
}
