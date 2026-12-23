# Building the Tauri 2 preview

Run commands from the repository root. The Rust workspace uses Trunk to compile the Leptos UI to WebAssembly. Node and npm are unnecessary for this build. Trunk and wasm-bindgen generate the loader and WebView bindings. User scripts remain JavaScript files interpreted by Affinity.

Use stable Rust with Cargo, the native development tools for your OS and a Bash shell (Git Bash on Windows). On macOS install Xcode command line tools. On Windows use the MSVC Rust toolchain, Visual Studio C++ tools for the target architectures and WebView2. For Ubuntu 24.04 see the package list in [the packaging workflow](.github/workflows/tauri-packages.yml).

```sh
rustup target add wasm32-unknown-unknown
cargo install tauri-cli --version '=2.13.1' --locked
cargo install trunk --version '=0.22.3' --locked
cargo tauri dev --no-watch --no-dev-server
```

Keep `--no-dev-server` so Tauri loads the embedded page. The navigation policy rejects the CLI’s default HTTP development server. Restart the command after changing UI sources. If your IDE still uses `npm start`, that temporary shortcut now launches the same Tauri command. Set the IDE run action to `cargo tauri dev --no-watch --no-dev-server` before the npm files are retired. During the transition, `npm run start:electron` opens the old reference app. Quit it before editing shared files in Tauri.

Development uses the separate identifier `com.jirikrblich.affinityscriptmanager.dev`. Installer builds via `build.sh` retain the original desktop identifier `com.example.affinityscriptmanager`. Test with a separate user account before replacing an existing installation. The first launch automatically imports an Electron library or configured folders into an unused Tauri workspace. Existing workspaces can import manually through Settings. Custom script directories remain linked.

## Electron workspace export

This optional step applies only to the transitional Electron source at commit `d8c2b32`. Quit the old application first. In a separate checkout of that revision with its Electron dependencies installed, run `npm run start -- --export-workspace` under the same OS account. The exporter writes `workspace-v1.json` to that Electron profile and exits without starting Affinity synchronization. Verify that the export is in the profile you intend to import before the first Tauri launch or manual switch. Development and packaged Electron builds may use different directories. Exporting from another profile does not recover the packaged app's preferences.

## Testing a local profile import

Quit Electron so its files stay stable. Set `ASM_LEGACY_SDK_ROOT` to the full path of an Electron user data directory. The test scans its parent for both supported profile names. It copies each available profile into a temporary directory, compares file contents, switches back to the temporary Tauri profile and reopens the imported copy. Only the temporary profiles receive writes. The test does not run scripts or start Affinity.

```sh
cargo test --locked -p affinity-script-manager installed_profiles_round_trip_without_starting_electron -- --ignored --nocapture
```

## Verification

```sh
cargo fmt --all --check
(cd ui && trunk build --release)
cargo test --locked -p asm-ui
cargo test --locked --workspace --exclude asm-ui
cargo test --locked -p affinity-script-manager --test packaging -- --include-ignored
cargo clippy --locked -p asm-ui --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --workspace --exclude asm-ui --all-targets -- -D warnings
```

The packaging workflow uses Git sparse checkout to build from the Rust workspace, UI, shared assets and test scripts alone. It excludes the old Electron renderer, Node manifests and dependencies. The checkout patterns are in [tauri-packages.yml](.github/workflows/tauri-packages.yml). After Trunk finishes, the packaging tests check the generated bindings, WebAssembly and three stylesheets against the SHA-384 values in the generated HTML. This catches missing or modified assets. It does not authenticate the HTML or replace platform signing. Other ignored tests require local fixtures, network access or a running Affinity instance.

## Release version

Set `workspace.package.version` in the root Cargo.toml and refresh Cargo.lock. Both the UI and the native package inherit this version. Use a matching stable GitHub tag such as `v2.0.0` for public releases. The app compares stable versions and opens the repository’s latest release page after confirmation. It does not construct an installer URL or parse filenames. Attach the DMG, NSIS installers and AppImages with distinct platform and architecture names. Existing Electron clients also open the release page.

## Installers

Run `bash build.sh --plan all` for the host-specific command list. Install missing Rust targets with `rustup target add` first.

| Host | Command | Output |
| --- | --- | --- |
| macOS | `bash build.sh universal` | Universal app and DMG. Requires both `aarch64-apple-darwin` and `x86_64-apple-darwin`. |
| macOS | `bash build.sh x64` or `bash build.sh arm64` | Single-architecture app and DMG |
| Windows | `bash build.sh x64` or `bash build.sh arm64` | Per-user NSIS installer |
| Linux | `bash build.sh native` | AppImage for the host architecture. Use a separate machine or runner per architecture. |

Find bundles under `target/<target>/release/bundle/`. The optional `--debug` flag after the architecture selects a debug native binary. The packaging workflow is manual and stores test artifacts for seven days. It does not publish releases.

For local macOS checks use an ad hoc identity (`APPLE_SIGNING_IDENTITY=-`) without notarization credentials. Public distribution still requires Developer ID signing, notarization and verification on a separate Mac. The Tauri build enables the hardened runtime and uses no Electron-specific runtime entitlements.

The macOS job builds Intel, Apple Silicon and universal DMGs on one runner. To repeat the checks locally after `bash build.sh all`, run

```sh
for target in x86_64-apple-darwin aarch64-apple-darwin universal-apple-darwin; do
  bash .github/tests/macos-bundle.sh "$target"
done
```

The check mounts each image read-only, copies the app to a temporary directory, detaches the image and verifies the copy. It checks the bundle identifier, version, icon, CPU architectures, hardened runtime, signature and absence of Electron runtime files. By default the local check leaves the app closed. Set `ASM_TEST_MAC_LAUNCH=native` to launch copies that match the host architecture, as in the packaging workflow. Set `ASM_TEST_MAC_LAUNCH=all` on Apple Silicon with Rosetta to exercise each slice, including both launches of the universal app. The test starts the executable from the copied bundle with a temporary home, waits for WebView requests to initialize the script folder and settings, then stops the process. It leaves Applications untouched. This does not test Gatekeeper on a quarantined download or establish notarization.

To test replacing an Electron bundle and restoring it at the same path, pass the previous application as a fixture. The script works on temporary copies, checks the restored directory tree without following framework symlinks, and verifies the previous signature when present. With launch checks enabled, use a trusted previous bundle that runs on the host. The test opens that copy before and after the replacement with a temporary Electron user data directory. It verifies the Chromium profile lock, the original script bytes and the restored bundle. The separate profile import test covers copying existing data.

```sh
ASM_TEST_MAC_LAUNCH=native ASM_PREVIOUS_MAC_APP="$PWD/dist/mac-arm64/Script Manager for Affinity.app" \
  bash .github/tests/macos-bundle.sh universal-apple-darwin
```

Both Linux runners open the AppImage in extraction mode under Xvfb with a temporary profile and an isolated network namespace. The test runs as the runner user. Under Xvfb, GTK and XTest drag a JavaScript file and both Affinity archive types into the window three times, cancelling the last drop with Escape. AT-SPI checks selection, duplicate summaries, preservation of local edits and originals, the disconnected status and an editable JavaScript field. The test also stops a private IPv4 MCP server, checks the disconnected state, and loads a different library from an IPv6 server on the same port. The drag test checks that the unsaved draft and the original file survive this interruption. Run this drag test only in a private Xvfb session because it moves the pointer. The second launch verifies a live mount when the runner can access `/dev/fuse`. Otherwise it repeats extraction mode so the restart and migration checks still run. The restart test also creates an Electron-shaped profile under the temporary XDG configuration directory, imports it through Settings, restarts on the imported copy and switches back to the original Tauri profile. It does not require Electron. Desktop integration and GPU acceleration require a separate check.

Windows x64 and ARM64 use separate hosted runners. Each job checks the Rust host, installs its NSIS package into a unique directory containing spaces, verifies the installed PE architecture and opens Code Editor through Windows UI Automation. The test checks the dark theme and disabled glass on first launch. It focuses the appearance controls via UI Automation, changes the dark tone with the keyboard, enables Liquid Glass and selects light mode. After repair it restarts directly into the editor, verifies the name, contents and unchanged file hash of a Unicode script, then switches back to dark mode and checks that the saved tone survived. Before the second launch the test moves the installed executable aside and runs a same-version NSIS repair with no destination argument. It checks the original custom path and compares the executable, preferences and script hashes. The silent installation test is restricted to disposable GitHub-hosted runners. The same Windows job downloads the matching Electron 1.4.2 release, verifies its pinned SHA-256 digest and extracts the packaged application using 7-Zip. It starts the old executable with its default profile location, adds a Unicode script after shutdown, runs the native profile migration and rollback test in a temporary directory, then reopens Electron and verifies the original script. This covers data migration. Replacing the installed Electron executable with Tauri and rolling back the installation still need separate testing.

### Experimental Windows ARM64 cross-build

On Linux with Tauri CLI 2.13.1, Trunk 0.22.3, NSIS, 7-Zip and the UCRT LLVM-MinGW tools on PATH, install the Rust targets and run the cross-build from the repository root.

```sh
rustup target add wasm32-unknown-unknown aarch64-pc-windows-gnullvm
bash scripts/windows-arm64-cross.sh
```

The script separates compilation from packaging so it can include the ARM64 WebView2 loader generated during compilation. It extracts the NSIS payload to verify both PE architectures and compares the packaged DLL with the build output. Use a clean target directory for this check. The unsigned installer still needs testing on Windows. The native Windows workflow uses MSVC and a statically linked loader.

### Affinity MCP probes

The Rust client keeps three fixed read-only requests in `affinity/src/probes.rs`.
Affinity runs their payloads through `execute_script` to report the application
version, MCP permissions and current document UUID. The MCP server version
describes the bridge. Preview rendering requires the document UUID.
After building the UI, run `cargo test -p affinity-script-manager --test packaging -- --include-ignored`
to check that these payloads stay out of HTML, generated bindings and WASM.
