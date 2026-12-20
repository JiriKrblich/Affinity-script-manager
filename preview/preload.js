const { contextBridge, ipcRenderer } = require("electron");
contextBridge.exposeInMainWorld("preview", {
  load: () => ipcRenderer.invoke("preview:load"),
  checkAffinity: () => ipcRenderer.invoke("preview:health"),
});
