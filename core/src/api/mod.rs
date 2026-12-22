#[cfg(not(target_arch = "wasm32"))]
pub mod store;
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
pub mod parser;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub module: String,
    pub name: String,
    pub class_name: String,
    pub method_name: String,
    pub kind: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub current_version: Option<String>,
    pub previous_version: Option<String>,
    pub changes: Vec<Change>,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Scan {
    pub scripts: Vec<(String, Vec<String>)>,
    pub failed: usize,
}
