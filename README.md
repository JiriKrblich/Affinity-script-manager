# Script Manager for Affinity

Manage, edit and run scripts for Affinity. Version 2 uses Tauri 2 and Rust, with a Leptos interface compiled to WebAssembly.

![Cover photo with screenshot of Script Manager](readme/AffinityScriptManager_1.4.0_Overview.webp)

*Screenshot from version 1.x.*

## Install and launch

Look for a **2.x** build on the [Releases page](https://github.com/JiriKrblich/Affinity-script-manager/releases), including pre-releases. If only 1.x is available, [run version 2 from source](#run-from-source). Choose **arm64** for Apple Silicon or Windows/Linux on ARM, **x64** for Intel or AMD, or **universal** for either Mac architecture.

| Platform | Install | Launch |
| --- | --- | --- |
| macOS | Open the `.dmg` and drag **Script Manager for Affinity** into Applications. | Open it from Applications. Local builds use an ad hoc signature and are not notarized. If macOS blocks a build you trust, check **System Settings → Privacy & Security → Open Anyway** after the first launch attempt. |
| Windows | Run the `.exe` installer and choose the installation directory. The app installs for the current user and uses Microsoft Edge WebView2. | Open **Script Manager for Affinity** from Start. |
| Linux | Download the `.AppImage` and make it executable. | Run it from a terminal as shown below. |

On Linux, use the actual filename of your download. For example, from the download directory:

```sh
chmod +x Script-Manager-2.0.0-alpha.1-Linux-x64.AppImage
./Script-Manager-2.0.0-alpha.1-Linux-x64.AppImage
```

If FUSE is unavailable, try adding `--appimage-extract-and-run` to the launch command.

### First launch

1. Upgrading from 1.x? Quit the previous app first and see [Moving from Electron](#moving-from-electron). Your installation directory and scripts folder are separate.
2. Open **My Scripts** to check your library. Use **Add Script** to import a file or **Code Editor** to create one. Local editing works without Affinity.
3. To install or run scripts, start Affinity with MCP enabled and open **Affinity Status** in Script Manager. Check the [installation troubleshooting steps](#script-does-not-install-into-affinity) if needed. MCP only exposes the first Scripts category in the tested Affinity version.

## Command line

Open the installed app once to finish any library migration. In **App Settings → General**, click **Install CLI command**. The launcher points to this copy of Script Manager and uses its active library, custom scripts folder and Community repositories. You can close the app afterwards. Repeat the installation if you move the app or replace an AppImage at a different path.

- **macOS and Linux** — The launcher is `~/.local/bin/asm`. If your shell cannot find it, run `export PATH="$HOME/.local/bin:$PATH"`. Add that line to `~/.zshrc` or `~/.bashrc` to keep it for future terminals.
- **Windows** — The launcher is `%USERPROFILE%\.local\bin\asm.cmd`. Add `%USERPROFILE%\.local\bin` to your user **Path** and reopen the terminal. For the current PowerShell session, run `$env:Path = "$HOME\.local\bin;$env:Path"`.

Start with a local import. These commands work with Affinity closed.

```sh
asm --help
asm install --local "My Script.js"
asm install --local "Example.afscript"
asm install --local "Collection.afscripts"
asm list --json
```

With **Affinity running and MCP enabled**, omit `--local` to save a script and install it in Affinity. Installation does not run code. Only use `run` with scripts you trust.

```sh
asm status
asm install "My Script.js"
asm search "curvature"
asm install --community curvature-comb
asm run curvature-comb
```

Use the script key from search or a local filename from `asm list`. For `run`, a JavaScript file in the current directory takes precedence over a library match. If Affinity is unavailable during installation, the local copy is retained and the command reports the failure.

```sh
asm update --all --dry-run
asm update curvature-comb --local
asm update --all --local --yes
asm uninstall curvature-comb
```

Updates use the same Community matching and download checks as the desktop app. Replacements save the previous version as `<filename>.bak`. An existing Affinity copy is never overwritten automatically. Remove the old copy in Affinity before installing the updated file. **Uninstall moves only the local file to Trash**. MCP can only list scripts in the first Affinity category.

- `--dry-run` previews changes without downloading script bodies, saving files, installing or running code. Community lookups still use the network.
- `--yes` confirms replacements and moving files to Trash. Without it, noninteractive commands and JSON mode refuse changes requiring confirmation.
- `--json` prints a JSON object with `results` or `error`. Exit codes are `0` for success, `1` for an operation failure and `2` for invalid arguments. Batch operations can partially succeed.

To remove the launcher, delete only the `asm` or `asm.cmd` file created above. The app and library stay in place.

## Run from source

Install [Rust and the OS prerequisites](BUILDING.md) first. Use Bash (Git Bash on Windows). From a checkout of the version 2 branch, run the setup commands once:

```sh
rustup target add wasm32-unknown-unknown
cargo install tauri-cli --version '=2.13.1' --locked
cargo install trunk --version '=0.22.3' --locked
```

Start the app from the repository root with `bash build.sh dev`. This compiles the UI and opens the desktop window. Restart the command after editing sources. Development has a separate workspace but custom folders can still point to your original files.

## Build installers

```sh
bash build.sh native       # Installer for this computer
bash build.sh --plan all   # Show supported targets on this OS
bash build.sh all          # Build those targets
bash build-all.sh --plan   # Check the seven-package matrix
bash build-all.sh          # Requires configured builders for the other systems
```

Find native installers under `target/<target>/release/bundle/`. The [multi-platform build](BUILDING.md#build-all-seven-installers) collects three DMGs, two Windows installers, two AppImages and SHA-256 checksums in `target/artifacts/<commit>/`.

## Interface

The UI message catalogs are in `locales/` for English, Czech, Japanese, Simplified Chinese, Korean, German, French, and Spanish. On first launch, the app selects a supported system language; all others use English. Change the language later in **App Settings → General**. Catalog entries use `t("key")` and optional `{placeholder}` values, with English fallback for missing translations.

## Features

* **My Scripts:** Your local `.js` library, stored in the default user data folder or a folder you choose and shown with name, description, size, and last-modified time. Three tabs:
  * **Local** — select a script to inspect its details. Use the star to mark a favorite and **Install** to add the script to Affinity. The details panel includes rename, export and trash actions.
  * **Watched** — scripts from extra folders you add in App Settings. Install them into Affinity from this tab; the Tauri build compares edits to uniquely named installed scripts with the source in Affinity. If the copies differ, remove the old script in Affinity before confirming reinstallation. The current library API has no dedicated replace operation.
  * **Just in Affinity** — scripts that live in Affinity but aren't in your local library, with **Download to My Scripts** and **Download to folder**.
* **App Settings:** Open or change the main scripts folder, restore its default location, add or remove watched folders, and manage community repositories. When changing the main folder, choose whether to move existing scripts and how to handle each duplicate filename. Files left in the old location remain accessible through a watched folder.
* **Affinity Status:** Check the live MCP connection, permissions available to scripts run through MCP, and allowed file system folders. The page highlights whether Affinity allows access to your Desktop; saved scripts can have different individual permissions.
* **Bridge diagnostics:** The Affinity Status page shows the live MCP connection, server version, round-trip latency, and a log of connection checks.
* **Unverified scripts:** Affinity can omit scripts outside the first category. Check every category in the Scripts panel before installing. Choose **Check in Affinity** in the local script details to look up the title from its metadata and then its filename, each with and without `.js`. The app skips repeated names and stops at the first match or unexpected error. The lookup only reads the library. A match updates the status until the next library refresh. A script can remain hidden from both the list and direct lookup, so an unverified status does not mean the script is absent.
* **Watch Mode:** The Tauri build refreshes the list on disk changes and compares edits to installed scripts. It never writes to Affinity in the background.
* **Community Scripts:** Browse scripts from any GitHub-hosted registry. Image previews, a **Featured** carousel, filter by category and library status, sort, and mark favorites. The action button shows **Install**, **In library**, or **Update** when a newer version is available. Save-only mode downloads without installing.
* **SDK documentation:** Browse Affinity's SDK topics, search their full text, and download a versioned Markdown export. Once a full SDK copy has been prepared by search or export, it remains available locally when Affinity's MCP bridge is offline.
* **Script history:** In a GitHub-hosted community script's details, open **Version history** to view its 10 most recent file revisions. Save any revision as a separate copy, install it if the script is not local yet, or downgrade the local script after creating a backup. Downgrading does not replace an existing copy inside Affinity. History follows the current file path, so revisions before a file rename or move may not appear.
* **Run without install:** Open a community script's details (or the Code Editor) and run it in Affinity right away to see the console output *and* a rendered preview — before adding it to your library.
* **Share to the community:** Prepare a GitHub issue from a local or Affinity script. The app copies the issue body to your clipboard and opens GitHub in your browser. Review the content, paste it and submit it yourself.
* **Shared favorites:** Favorites are unified across My Scripts and Community — star a script in one place and it's marked in the other.
* **Built-in Code Editor:** The Rust editor supports JavaScript highlighting, search with `Cmd/Ctrl+F`, automatic indentation, block indentation with Tab and Shift+Tab, line comments with `Cmd/Ctrl+/`, and saving with `Cmd/Ctrl+S`. **Run** uses the current buffer, including unsaved edits. New scripts start with a metadata header.
* **In-App Documentation & SDK Search:** Fetch the Affinity SDK documentation from the MCP server and read it in a clean Markdown reader, and search SDK hints without leaving the app. The API changes panel saves versioned JSLib snapshots and compares method signatures after an Affinity update; an optional scan highlights scripts that may call changed methods.
* **Updates panel & badges:** When community repos ship newer versions of scripts you have locally, they're grouped in an **Updates available** panel (with per-script and *Update all* actions) and flagged with a badge.
* **Auto-Update Checker:** The app checks GitHub Releases on launch. When a newer version is available, the top bar shows an update button. Click the version number in the footer to check manually.
* **Drag & Drop:** Drag one or more `.js`, `.afscript` or `.afscripts` files anywhere onto the window. A full-window overlay appears, and after dropping you choose **Just save to My Scripts** or **Save & install**.
* **Metadata Header Parsing:** Import a `.js` file and the app reads its header comment to pre-fill the script's name and description.
* **Export to Disk:** Save any script from your local library to an arbitrary location via the native save dialog.

---


## Moving from Electron

1. Save any open scripts and quit the older Script Manager. Keep its profile as a backup. The old version can automatically send edits in shared folders to Affinity.
2. Launch the new app. On a fresh installation it automatically imports the first Electron profile with scripts in its active main folder, checking **Script Manager for Affinity** before **affinity-script-manager**. If neither has local scripts, it looks for configured main or watched folders, including offline drives. If both libraries are empty and no folders are configured, it looks for favorites or added repositories, then saved preferences. It imports one profile without merging profiles. A previous Tauri selection, saved settings or local scripts take priority.
3. Check **My Scripts → Local** and **Watched**. Reconnect any offline drives before editing. The first import copies the default library, configuration and available documentation snapshots. The default `MyScripts` folder uses the imported copy even if it was a watched folder. External folders stay linked, so edits there affect the original files.

Language, favorites, repositories and indentation come from the old configuration. Without a compatible `workspace-v1.json` export, the preview uses defaults for appearance, startup page, views, editor font size, wrapping and file sorting. An existing export must be in the old profile before the first launch.

## How to Use

**Adding scripts from disk:** Use **Add Script** in the top bar or drop files onto the window. Supported inputs include JavaScript (`.js`), single Affinity scripts (`.afscript`) and collections (`.afscripts`). For collections, select the scripts to import. **Save** creates editable local `.js` copies. **Save & install** also sends each successfully saved script to Affinity via MCP. Existing local files are skipped. Inspect scripts from unfamiliar sources before installing.

**Affinity import scope:** The importer reads Affinity 3 Zstandard archives containing ordinary JavaScript scripts. It preserves the source and adds a title and description header. Collection folders, native permissions, trust settings and UUIDs are not transferred. Modules and other archive formats are unsupported. Limits per archive are 16 MiB compressed, 32 MiB decompressed and 1,000 scripts. Original files are left untouched.

**Finding or changing the scripts folder:** Click **Open folder** in My Scripts, or go to **App Settings** to change the main folder and add watched folders. The main folder receives new and downloaded scripts. A watched folder is listed separately and is not used as the destination for new scripts.

**Managing community repositories:** Open **App Settings → Community repositories**, or click **Manage repositories** in Community to jump there. Add a GitHub repository URL or remove a custom repository from the list.

**Installing a script into Affinity:** In **My Scripts → Local**, select the script, choose **Install** and review the confirmation. The status changes to **Installed** when the script appears in the connected Affinity library.

**Downloading from Affinity:** Open **My Scripts → Just in Affinity** to see scripts that live in Affinity but not in your library, and click the download icon to pull one into **My Scripts** (or save it to a folder).

**Editing a script:** Click the pencil icon on the script row, or open **Code Editor** and pick a script. Save with `Cmd+S` / `Ctrl+S`. In Tauri, look for the Affinity update action in My Scripts when the saved source differs. Remove the old copy in Affinity before confirming installation. If you edit the file externally, click **Reload from disk** before **Run** to use its latest contents. Reload asks before discarding unsaved editor changes.

**Editor indentation:** In **App Settings → Code editor**, choose tabs or spaces and a tab width from 1 to 8. The choice applies when you next open a script; existing code is not reformatted. App Settings also has separate **Script folders** and **Community repositories** categories.

**Writing a new script:** Go to **Code Editor** and click **New Script**. A blank buffer opens with a pre-filled metadata header. Give it a name, write your code, then save.

**Community scripts:** Open the **Community** tab. Browse by category, use the library status filter (**All**, **In library**, **Not in library**, **Updates available**), or search (`⌘K`). Click **Install** to save to your library and push to Affinity at once, or the save icon to download only. Click a card to open its details, where you can **Run without install** to preview what a script does before adding it.

**Sharing your script:** Click the **Share** (GitHub) action on any local or Affinity script, or **Submit Script** in the Community tab. The app copies a ready-to-submit contribution to your clipboard and opens a GitHub issue — paste it in and submit.

**Bridge status:** Open **Affinity Status** in the sidebar for the Affinity MCP connection details, latency, permissions, and event log.

**Reading the docs / searching the SDK:** Click **Documentation** in the sidebar to list SDK topics, then open one to load and read it as Markdown. Opened topics are cached while the Affinity version stays the same. Use the search bar to query SDK hints directly.

**Checking API changes:** The Documentation screen saves nine core JSLib modules from the connected Affinity version. After a newer version is seen, it compares method signatures with the previous snapshot, including parameter order, and offers a scan of scripts installed in Affinity. Scan results indicate possible impact only; unchanged signatures can still hide behavioral changes, and indirect calls may not be found. Up to three version snapshots are kept in the app's user data folder.

---

## How to Format Your Scripts (Metadata Header)

To make your scripts compatible with the Affinity Script Manager, include a metadata block at the very beginning of your `.js` file. When a user imports your script, the app automatically parses this header and fills in the title and description.

### The Format

Use a standard JavaScript block comment (`/** ... */`) at the **very top** of your file:

```javascript
/**
 * name: Auto Exporter
 * description: Automatically exports all selected layers as PNG files.
 * version: 1.0.0
 * author: Your Name
 */

// --- Your code starts here ---
function exportLayers() {
    // ...
}
```

### Supported Tags

| Tag | Required | Description |
|---|---|---|
| `name` | ✅ | The title of your script as it appears in the library. |
| `description` | Recommended | A short 1–2 sentence explanation of what the script does. |
| `version` | Optional | Current version, e.g. `1.0.0`. Used for update detection. |
| `author` | Optional | Your name or GitHub handle. |

### Parser Rules

- The `/**` must be on the first line of the file (blank lines before it are fine; no code before it).
- One tag per line.
- Tag names must be lowercase (`name:`, not `Name:`).

---

## Adding Custom Repositories

The Affinity Script Manager is completely decentralized. You can add any creator's GitHub repository to access their scripts alongside the default ones.

### How to add a repository

1. Open the **Community** tab.
2. Click the **Repositories** button in the top-right corner.
3. Paste a standard GitHub URL (e.g. `https://github.com/username/repository-name`).
4. Click **Add Repo**.

The app converts the URL to a raw `registry.json` link automatically and fetches the scripts immediately.

---

### For Creators: Publishing Your Own Repository

1. Create a new **public** repository on GitHub.
2. Upload your `.js` scripts.
3. Create a file named `registry.json` in the root of the repository on the main branch.
4. Format it like this:

```json
{
  "scripts": [
    {
      "id": "my-awesome-script",
      "name": "My Awesome Script",
      "description": "Does something amazing with layers.",
      "version": "1.0.0",
      "author": "Your Name",
      "contributors": ["Contributor One", "Contributor Two"],
      "category": "Layers",
      "image": "previews/my-awesome-script.webp",
      "url": "https://your-website.com",
      "email": "you@example.com",
      "download_url": "https://raw.githubusercontent.com/username/repo/main/my-script.js"
    }
  ]
}
```

> Make sure `download_url` points to the **raw** version of your `.js` file.
> The optional `image` can be a full URL or a path relative to `registry.json`; previews are shown in a fixed 16:9 frame.

**Optional fields:**

| Field | Description |
|---|---|
| `contributors` | A list of additional contributor names, shown in the detail view. |
| `category` | Groups the script under a category tab in the Community tab. |
| `image` | Preview image (full URL or path relative to `registry.json`). |
| `url` | A website/link, shown as a clickable button in the script's detail view. |
| `email` | A contact email, shown as a clickable `mailto:` button in the detail view. |

Once your `registry.json` is in place, anyone can paste your GitHub link into the app and install your scripts with a single click.

### Featuring scripts (`featured.json`)

To highlight scripts in the **Featured** carousel at the top of the Community tab, add an optional `featured.json` next to your `registry.json`, listing the `id`s to feature:

```json
{ "featured": ["my-awesome-script", "another-script"] }
```

A bare array (`["my-awesome-script"]`) also works. Scripts without a matching entry simply aren't featured — `featured.json` is entirely optional.

---

## Troubleshooting

### Script does not install into Affinity

If a script does not appear in Affinity after clicking **Install**, check the following:

1. **Make sure MCP is enabled in Affinity.**  
   Affinity Script Manager communicates with Affinity through the local MCP bridge. If MCP is disabled or does not have the required permissions, the app cannot push scripts into Affinity.

2. **Allow MCP to save scripts/workflows to the Scripts panel.**  
   In Affinity settings, check the MCP/AI assistant permissions and make sure the bridge is allowed to save scripts to Affinity.

3. **Open the Scripts panel in Affinity.**  
   Go to **Window → General → Scripts**.

4. **Create at least one category in the Scripts panel.**  
   Affinity needs a category in the Scripts panel before scripts can be installed there.  
   In the Scripts panel, use **Create New Category** and create any category, for example `My Scripts`.

5. **Try installing again.**  
   Return to Affinity Script Manager and choose **Install** next to your script again. The script should now appear in Affinity's Scripts panel.

---

## Disclaimer

This project is not affiliated with Affinity or Canva. Affinity is a trademark of Canva.
