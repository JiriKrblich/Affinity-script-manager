const { app, BrowserWindow, ipcMain, shell } = require("electron");
const path = require("node:path");
app.setName("Script Manager Preview");
app.setPath(
  "userData",
  path.join(app.getPath("appData"), "Script Manager Preview"),
);
app.whenReady().then(() => {
  const resources = require("./resources.json");
  const catalogPromise = require("./catalog")(
    path.resolve(__dirname, "../../Affinity-Community-Scripts"),
  );
  ipcMain.handle("preview:load", async () => ({
    catalog: await catalogPromise,
    resources,
  }));

  const win = new BrowserWindow({
    width: 1320,
    height: 860,
    minWidth: 960,
    minHeight: 640,
    title: "Script Manager · Design Preview",
    backgroundColor: "#15171b",
    movable: true,
    ...(process.platform === "darwin" && {
      titleBarStyle: "hiddenInset",
      trafficLightPosition: { x: 18, y: 19 },
    }),
    webPreferences: {
      preload: path.join(__dirname, "preload.js"),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
    },
  });
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (resources.some((resource) => resource.url === url))
      shell.openExternal(url).catch(console.error);
    return { action: "deny" };
  });
  win.webContents.on("will-navigate", (e) => e.preventDefault());
  const hash = ["links", "settings", "community", "status"].find((name) =>
    process.argv.includes("--" + name),
  );
  win.loadFile(path.join(__dirname, "index.html"), { hash: hash || "" });
});
app.on("window-all-closed", () => app.quit());

let pendingHealth;
ipcMain.handle("preview:health", () => {
  pendingHealth ??= require("./health")
    .checkHealth()
    .finally(() => {
      pendingHealth = null;
    });
  return pendingHealth;
});
