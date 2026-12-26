# Command line

[README](../README.md) · [Connect Affinity](setup.md#connect-affinity)

## Install the launcher

Open the installed app once to finish any library migration. In **App Settings → General**, click **Install CLI command**. The launcher points to this copy of Script Manager and uses its active library, custom scripts folder and Community repositories. You can close the app afterwards. Repeat the installation if you move the app or replace an AppImage at a different path.

- **macOS and Linux** — The launcher is `~/.local/bin/asm`. If your shell cannot find it, run `export PATH="$HOME/.local/bin:$PATH"`. Add that line to `~/.zshrc` or `~/.bashrc` to keep it for future terminals.
- **Windows** — The launcher is `%USERPROFILE%\.local\bin\asm.cmd`. Add `%USERPROFILE%\.local\bin` to your user **Path** and reopen the terminal. For the current PowerShell session, run `$env:Path = "$HOME\.local\bin;$env:Path"`.

## Import and list scripts

Start with a local import. These commands work with Affinity closed.

```sh
asm --help
asm install --help
asm install --local "My Script.js"
asm install --local "Example.afscript"
asm install --local "Collection.afscripts"
asm list --json
```

## Install and run scripts

With **Affinity running and MCP enabled**, omit `--local` to save a script and install it in Affinity. Installation does not run code. Only use `run` with scripts you trust.

```sh
asm status
asm install "My Script.js"
asm search "curvature"
asm install --community curvature-comb
asm run curvature-comb
```

Use the script key from search or a local filename from `asm list`. For `run`, a JavaScript file in the current directory takes precedence over a library match. If Affinity is unavailable during installation, the local copy is retained and the command reports the failure.

## Update or remove scripts

```sh
asm update --all --dry-run
asm update curvature-comb --local
asm update --all --local --yes
asm uninstall curvature-comb
```

Updates use the same Community matching and download checks as the desktop app. Replacements save the previous version as `<filename>.bak`. An existing Affinity copy is never overwritten automatically. Remove the old copy in Affinity before installing the updated file. **Uninstall moves only the local file to Trash**. MCP can only list scripts in the first Affinity category.

## Automation

- `--dry-run` previews changes without downloading script bodies, saving files, installing or running code. Community lookups still use the network.
- `--yes` confirms replacements and moving files to Trash. Without it, noninteractive commands and JSON mode refuse changes requiring confirmation.
- `--json` prints a JSON object with `results` or `error`. Exit codes are `0` for success, `1` for an operation failure and `2` for invalid arguments. Batch operations can partially succeed.

## Remove the launcher

To remove the launcher, delete only the `asm` or `asm.cmd` file created above. The app and library stay in place.
