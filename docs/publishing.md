# Sharing scripts and publishing a catalog

[README](../README.md) · [Community in the app](user-guide.md#community) · [Community repository](https://github.com/JiriKrblich/Affinity-Community-Scripts)

## Share a script

Choose the GitHub action on a local or Affinity script, or **Submit Script** in Community. Script Manager copies the contribution text to your clipboard and opens a GitHub issue. Paste the text, review the code and details for anything private, then submit it yourself.

## Script metadata

A header is optional. To fill in the script details automatically, place a `/** ... */` comment before any code in the JavaScript file. Leading whitespace is allowed. Use one field per line. Field names are case-insensitive.

```javascript
/**
 * name: Auto Exporter
 * description: Export selected layers as PNG files.
 * version: 1.0.0
 * author: Your Name
 */

// Your script starts here.
```

| Field | How Script Manager uses it |
| --- | --- |
| `name` | Library title. Defaults to the filename without `.js`. |
| `description` | Short explanation shown in the library and details panel. |
| `version` | Helps detect available updates. Keep it in sync with the catalog version. |
| `author` | Your name or GitHub handle. |

## Add a repository

Open **App Settings → Community repositories** or **Manage repositories** in Community. Paste the creator’s GitHub repository URL and click **Add**. Use only sources you trust.

A URL such as `https://github.com/OWNER/REPO` loads `registry.json` from the root of the `main` branch. For another branch or directory, paste the full HTTPS URL of the JSON file on `raw.githubusercontent.com`. Remove custom repositories from the same settings page.

## Publish your own catalog

1. Create a public GitHub repository. Add your JavaScript files and preview images.
2. Create `registry.json` in the root of the `main` branch. Replace `OWNER` and `REPO` below with your GitHub account and repository name.
3. [Add the repository](#add-a-repository) in Script Manager and check your entry in Community before sharing the URL.

```json
{
  "scripts": [
    {
      "id": "auto-exporter",
      "name": "Auto Exporter",
      "description": "Export selected layers as PNG files.",
      "version": "1.0.0",
      "author": "Your Name",
      "contributors": "Contributor One, Contributor Two",
      "category": "Layers",
      "image": "previews/auto-exporter.webp",
      "url": "https://example.com",
      "email": "you@example.com",
      "download_url": "https://raw.githubusercontent.com/OWNER/REPO/main/auto-exporter.js"
    }
  ]
}
```

Give each entry a unique, nonempty `id`. The `download_url` must point directly to a raw `.js` file over HTTPS on `raw.githubusercontent.com`. A GitHub file viewer link will not work.

| Optional field | Format |
| --- | --- |
| `contributors` | A single string with additional names. |
| `category` | A label for the Community category filter. |
| `image` | A path relative to the registry or a raw GitHub HTTPS URL. Use a 16:9 preview. |
| `url` | An HTTPS link to the project website. |
| `email` | A public contact address. |

### Feature a script

Place an optional `featured.json` beside `registry.json`. Use matching script IDs for the Featured carousel.

```json
{ "featured": ["auto-exporter"] }
```

A plain array such as `["auto-exporter"]` also works. Unknown IDs are ignored.
