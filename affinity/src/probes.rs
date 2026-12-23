//! Fixed, read-only payloads for Affinity's execute_script MCP tool.
//! Affinity evaluates these after the SDK preamble. They are never evaluated
//! in the manager or its WebView. Keep user input out of these queries.

// MCP serverInfo.version describes the bridge, not Application.shortVersion.
pub(super) const VERSION: &str =
    "const { Application } = require('/application.js'); console.log(Application.shortVersion);";

// render_spread requires a document_session_uuid even for the active document.
pub(super) const DOCUMENT_ID: &str = "const { Document } = require('/document'); console.log(Document.current ? Document.current.sessionUuid : '');";

// These are the MCP script permissions, not those of saved library scripts.
pub(super) const ACCESS: &str = "const { Environment } = require('/environment.js'); const { Application } = require('/application.js'); console.log(JSON.stringify({ permissions: Environment.permissions, roots: Environment.fileSystemRoots, desktopPath: Application.userDesktopPath }));";
