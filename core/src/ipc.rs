//! Shared error format for native commands and the WASM client.
use serde::{Deserialize, Serialize};

/// Independent read-only requests tied to a mounted panel.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Panel {
    Api,
    Health,
    History,
    Statistics,
    Metadata,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum CommandError {
    Affinity(String),
    Profile(String),
    Worker(String),
    Busy(String),
    Missing(String),
    PermissionDenied(String),
    AlreadyExists(String),
    InvalidInput(String),
    Catalog(String),
    Network(String),
    Import(String),
    Sharing(String),
    Documentation(String),
    Storage(String),
}

impl CommandError {
    pub fn message(self) -> String {
        match self {
            Self::Affinity(s)
            | Self::Profile(s)
            | Self::Worker(s)
            | Self::Busy(s)
            | Self::Missing(s)
            | Self::PermissionDenied(s)
            | Self::AlreadyExists(s)
            | Self::InvalidInput(s)
            | Self::Catalog(s)
            | Self::Network(s)
            | Self::Import(s)
            | Self::Sharing(s)
            | Self::Documentation(s)
            | Self::Storage(s) => s,
        }
    }
}

impl From<std::io::Error> for CommandError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        let kind = match error.kind() {
            ErrorKind::WouldBlock => Self::Busy,
            ErrorKind::NotFound => Self::Missing,
            ErrorKind::PermissionDenied => Self::PermissionDenied,
            ErrorKind::AlreadyExists => Self::AlreadyExists,
            ErrorKind::InvalidInput | ErrorKind::InvalidData => Self::InvalidInput,
            _ => Self::Storage,
        };
        kind(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn native_error_roundtrip_preserves_kind_and_detail() {
        for (kind, tag) in [
            (ErrorKind::WouldBlock, "busy"),
            (ErrorKind::NotFound, "missing"),
            (ErrorKind::PermissionDenied, "permissionDenied"),
            (ErrorKind::AlreadyExists, "alreadyExists"),
            (ErrorKind::InvalidInput, "invalidInput"),
            (ErrorKind::Other, "storage"),
        ] {
            let error = CommandError::from(Error::new(kind, "Grid.js"));
            let wire = serde_json::to_value(&error).unwrap();
            assert_eq!(wire, serde_json::json!({"kind":tag,"message":"Grid.js"}));
            let decoded: CommandError = serde_json::from_value(wire).unwrap();
            assert_eq!(decoded, error);
            assert_eq!(decoded.message(), "Grid.js");
        }
    }
}
