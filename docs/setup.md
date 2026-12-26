# Installation and setup

[README](../README.md) · [User guide](user-guide.md) · [Troubleshooting](#troubleshooting)

## Choose a download

Open [GitHub Releases](https://github.com/JiriKrblich/Affinity-script-manager/releases), find the 2.x release you want and expand **Assets**. Choose **arm64** for Apple silicon or an ARM-based Windows or Linux computer. Choose **x64** for Intel or AMD. A **universal** Mac build, when available, works on both Mac architectures.

### macOS

Open the `.dmg`, drag **Script Manager for Affinity** into **Applications**, then launch it from there. Local builds use an ad hoc signature and are not notarized. If macOS blocks a build, verify its source before considering **System Settings → Privacy & Security → Open Anyway**.

### Windows

Run the `.exe` installer and choose the installation directory. The app installs for the current user and uses Microsoft Edge WebView2. Launch **Script Manager for Affinity** from Start.

### Linux

In the download directory, substitute the actual filename in both commands.

```sh
chmod +x "Script-Manager-VERSION-Linux-x64.AppImage"
./Script-Manager-VERSION-Linux-x64.AppImage
```

If FUSE is unavailable, append `--appimage-extract-and-run` to the launch command.

## Moving from Electron

1. Save your changes, quit v1 and keep a backup of its profile. The old app can automatically send edits in shared folders to Affinity. If you have a `workspace-v1.json` export, leave it beside the old configuration **before the first launch**.
2. Open v2. An unused workspace automatically imports one v1 profile. Existing v2 settings, a previous profile selection or local scripts take priority.
3. Check **My Scripts → Local** and **Watched**. Reconnect any offline drives before editing. The default `MyScripts` folder is copied. **External folders stay linked**, so editing those files changes the originals.

The app imports configuration, language, favorites, repositories, indentation and available documentation snapshots. Without a compatible workspace export, appearance, startup page, views, editor font size, wrapping and file sorting use their defaults.

<details>
<summary>How does v2 choose a profile?</summary>

The importer checks **Script Manager for Affinity** and then **affinity-script-manager**. It first looks for scripts in the active main folder. If neither profile has scripts, it looks for configured main or watched folders (including offline drives), then favorites or added repositories, then saved preferences. It does not merge profiles.

</details>

## Connect Affinity

1. Start Affinity and enable the local MCP server. Allow the MCP bridge to save scripts to the Scripts panel.
2. In Affinity, open **Window → General → Scripts**. If the panel has no categories, choose **Create New Category** and give it a name.
3. In Script Manager, open **Affinity Status**. Check the connection and permissions, then select a local script in **My Scripts** and choose **Install**.

## Troubleshooting

### Script does not install into Affinity

Check the [connection steps](#connect-affinity), especially the save permission and the Scripts category. **Affinity Status** shows the server version, latency, recent connection checks and allowed folders. Scripts run over MCP can have different permissions from scripts saved in Affinity.

### A script is missing or marked Unverified

Affinity may list only the first category over MCP. Check all categories in the Scripts panel before installing another copy. Select the local script and choose **Check in Affinity** to look up its title and filename, with and without `.js`. This check only reads the library. A match updates the status until the next refresh. An unsuccessful lookup does not prove that the script is absent.

### An edit is missing in Affinity

Saving a file updates the copy on disk. Script Manager checks for differences but never sends edits to Affinity in the background. Follow the [update steps](user-guide.md#update-an-installed-script) to replace a copy.

Still stuck? [Report an issue](https://github.com/JiriKrblich/Affinity-script-manager/issues) with your OS, Affinity and Script Manager versions, the steps you took and any error message.
