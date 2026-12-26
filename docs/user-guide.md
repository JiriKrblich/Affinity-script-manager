# Using Script Manager

[README](../README.md) · [Installation](setup.md) · [Community](#community) · [Code editor](#code-editor) · [Troubleshooting](setup.md#troubleshooting)

## My Scripts

Select a script to see its preview, description, version and file details. Use the star to mark a favorite. Matching scripts share their favorite status across My Scripts and Community.

![My Scripts with Curvature Comb selected and its update action visible](images/library.png)

| Tab | What appears here | What you can do |
| --- | --- | --- |
| **Local** | Files in your main scripts folder | Edit, install, rename, export or move a file to Trash. |
| **Watched** | Files in additional folders | Install a script or check whether a saved edit differs from Affinity’s copy. |
| **Just in Affinity** | Scripts visible in Affinity but missing from your local library | Download a copy to your library or choose another folder. |

### Import a file or collection

Choose **Add Script** or drop files onto the window. Select the scripts you want from a collection. The app reads the [metadata header](publishing.md#script-metadata) to fill in the name and description.

- **Just save to My Scripts** creates editable local `.js` copies. Existing files are skipped.
- **Save & install** also sends each successfully saved script to [connected Affinity](setup.md#connect-affinity).

To inspect unfamiliar code, save it locally and review it before running it.

<details>
<summary>Supported Affinity archives and limits</summary>

The importer accepts Affinity 3 Zstandard archives containing ordinary JavaScript scripts, either a single `.afscript` or a collection in `.afscripts`. It keeps the original archive intact and adds a title and description header to the extracted code.

Collection folders, native permissions, trust settings and UUIDs do not transfer. Modules and other archive formats are unsupported. Limits per archive are 16 MiB compressed, 32 MiB decompressed and 1,000 scripts.

</details>

### Change folders

Click **Open folder** to locate the main folder. In **App Settings → Script folders**, you can change or restore it and add watched folders. New and downloaded scripts go to the main folder.

When changing the main folder, choose whether to move existing scripts and how to handle duplicate names. Files left behind can be accessed through a watched folder.

## Community

Search by name or author, filter by category or library status, and sort by download count. Open a card for details and available actions.

![Community catalog with featured scripts, category filter and script cards](images/community.png)

- **Download** saves a local copy for review. **Install** also adds it to Affinity.
- **Run without install** executes code in Affinity and can modify a document. Use it only with trusted scripts.
- **Version history** shows up to ten recent GitHub file revisions. Save a separate copy or back up your local file before downgrading. Earlier revisions may be missing after a rename or move.
- **Manage repositories** lets you [add another catalog or share your work](publishing.md).

## Update an installed script

1. For a newer Community version, open **Updates** and choose **Update** or **Update all**. For your own changes, save the file locally.
2. Check **My Scripts** for differences. Script Manager compares uniquely matched scripts with Affinity’s copies. A local update or downgrade does not automatically replace an installed copy.
3. If Affinity already has the script, back up any changes you want to keep. Remove the old copy in Affinity, then confirm installation of the revised file in Script Manager.

To update **Script Manager itself**, click the version in the footer to check GitHub Releases. The app also checks on launch.

## Code editor

Choose **Code Editor → New Script** to start with a metadata header. To edit an existing file, choose the pencil icon or **Edit in Code Editor** in its details.

![Built-in editor with a script open and controls for saving, running and reloading](images/editor.png)

**Run uses the current editor contents, including unsaved edits.** If another editor changed the file, choose **Reload from disk** first. The app asks before discarding unsaved changes.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Save | `⌘ S` | `Ctrl S` |
| Find | `⌘ F` | `Ctrl F` |
| Toggle line comments | `⌘ /` | `Ctrl /` |
| Indent or outdent | `Tab` or `Shift Tab` | `Tab` or `Shift Tab` |

### Choose an external editor

Open **App Settings → Code editor → Choose app** and select an installed application. Local scripts open directly from your library. Scripts stored only in Affinity use the built-in editor until you download a copy. Choose **Use built-in editor** to switch back.

![Code editor settings with Sublime Text selected for local scripts](images/editor-settings.png)

The built-in editor supports spaces or tabs with a width of 1–8. Indentation changes apply the next time you open a script and leave existing code intact.

## SDK documentation and API changes

Open **Documentation** while connected to Affinity to read SDK topics, search full text or export versioned Markdown. Topics are cached for the current Affinity version. After a search or export prepares a full copy, it remains available offline.

After an Affinity update, compare method signatures across nine JSLib modules and scan installed scripts for possible impacts. The app retains up to three snapshots. The scan can miss indirect calls and changes in behavior that keep the same signature.

## Appearance and language

In **App Settings → General**, choose a theme, startup view and language. The app starts in a supported system language or falls back to English. Available languages are English, Czech, German, French, Spanish, Japanese, Korean and Simplified Chinese.
