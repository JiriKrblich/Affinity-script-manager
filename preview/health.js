const path = require("node:path");
const { Client } = require("@modelcontextprotocol/sdk/client/index.js");
const {
  SSEClientTransport,
} = require("@modelcontextprotocol/sdk/client/sse.js");

// Only this fixed diagnostic can run via the preview bridge.
const script = `
const { Environment } = require('/environment.js');
const { Application } = require('/application.js');
console.log(JSON.stringify({ permissions: Environment.permissions,
  roots: Environment.fileSystemRoots, desktopPath: Application.userDesktopPath }));
`;

function parseHealth(result) {
  const output = result.content
    .filter((i) => i.type === "text")
    .map((i) => i.text)
    .join("\n")
    .trim();
  if (result.isError) throw new Error(output || "Permission query failed");
  const { permissions, roots, desktopPath } = JSON.parse(
    output.split(/\r?\n/).at(-1),
  );
  if (!permissions || typeof permissions !== "object" || !Array.isArray(roots))
    throw new Error("Incomplete permissions returned by Affinity");
  const desktop =
    permissions.fileSystem === false
      ? false
      : !desktopPath || permissions.fileSystem !== true
        ? null
        : roots.some((root) => {
            if (!root || !path.isAbsolute(root)) return false;
            const rel = path.relative(root, desktopPath);
            return (
              rel !== ".." &&
              !rel.startsWith(".." + path.sep) &&
              !path.isAbsolute(rel)
            );
          });
  return { permissions, roots, desktopPath, desktop };
}

async function checkHealth() {
  let error;
  for (const host of ["[::1]", "127.0.0.1"]) {
    const client = new Client({
      name: "script-manager-preview",
      version: "1.0.0",
    });
    const transport = new SSEClientTransport(
      new URL("http://" + host + ":6767/sse"),
    );
    let timer;
    try {
      await Promise.race([
        client.connect(transport),
        new Promise((_, reject) => {
          timer = setTimeout(
            () => reject(new Error("Connection timed out")),
            3500,
          );
        }),
      ]);
    } catch (e) {
      error = e.message;
      await transport.close().catch(() => {});
      continue;
    } finally {
      clearTimeout(timer);
    }
    const version = client.getServerVersion()?.version;
    try {
      await client.callTool(
        {
          name: "read_sdk_documentation_topic",
          arguments: { filename: "preamble" },
        },
        undefined,
        { timeout: 5000 },
      );
      const start = Date.now();
      const result = await client.callTool(
        { name: "execute_script", arguments: { script } },
        undefined,
        { timeout: 5000 },
      );
      return {
        connected: true,
        version,
        ms: Date.now() - start,
        ...parseHealth(result),
      };
    } catch (e) {
      return { connected: true, version, error: e.message };
    } finally {
      await client.close().catch(() => {});
    }
  }
  return { connected: false, error };
}
module.exports = { checkHealth, parseHealth };
