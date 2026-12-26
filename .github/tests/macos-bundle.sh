#!/usr/bin/env bash
# Inspect an isolated copy of the exact app a user would drag out of the DMG.
set -euo pipefail

target=${1:?Pass the macOS Rust target}
case "$target" in
  x86_64-apple-darwin) expected=(x86_64) ;;
  aarch64-apple-darwin) expected=(arm64) ;;
  universal-apple-darwin) expected=(arm64 x86_64) ;;
  *) echo "Unsupported macOS target: $target" >&2; exit 2 ;;
esac
bundle="${CARGO_TARGET_DIR:-target}/$target/release/bundle"
version=$(cargo metadata --locked --offline --format-version 1 --no-deps |
  python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "affinity-script-manager"))')
name="Script Manager for Affinity"
images=("$bundle/dmg/${name}_${version}_"*.dmg)
[[ ${#images[@]} == 1 && -f "${images[0]}" ]] || { echo "Expected one $target DMG for $version" >&2; exit 1; }
image=${images[0]}
hdiutil verify "$image" >/dev/null

mount=$(mktemp -d)
installed=$(mktemp -d)
attached=false
cleanup() {
  if $attached; then hdiutil detach "$mount" >/dev/null || return 1; fi
  rmdir "$mount"
  # Remove only the local copy. Never recurse through the mounted volume.
  python3 -c 'import shutil,sys; shutil.rmtree(sys.argv[1])' "$installed"
}
trap cleanup EXIT
app="$installed/$name.app"
previous=${ASM_PREVIOUS_MAC_APP:-}
launch=${ASM_TEST_MAC_LAUNCH:-none}
case "$launch" in
  none|native|all) ;;
  *) echo "Expected ASM_TEST_MAC_LAUNCH=none, native or all" >&2; exit 2 ;;
esac
architectures=()
for arch in "${expected[@]}"; do
  if [[ $launch == all || ( $launch == native && $arch == "$(uname -m)" ) ]]; then
    architectures+=("$arch")
  fi
done
if [[ ${#architectures[@]} -gt 0 ]]; then
  home=$(mktemp -d "$installed/launch.XXXXXX")
fi
if [[ -n $previous ]]; then
  # Mimic replacing a complete .app, never merging Electron's Frameworks
  # and Resources into the new bundle. Operate only on a temporary copy.
  mkdir "$installed/backup"
  signed=false
  if codesign --display "$previous" >/dev/null 2>&1; then
    codesign --verify --deep --strict "$previous"
    signed=true
  else
    echo "No readable signature on the Electron fixture. Comparing its restored files without launching it." >&2
  fi
  ditto "$previous" "$app"
  old_info="$app/Contents/Info.plist"
  old_version=$(plutil -extract CFBundleShortVersionString raw -o - "$old_info")
  [[ $(plutil -extract CFBundleIdentifier raw -o - "$old_info") == com.example.affinityscriptmanager ]]
  [[ -f "$app/Contents/Resources/app.asar" && "$old_version" != "$version" ]]
  if [[ ${#architectures[@]} -gt 0 ]]; then
    python3 .github/tests/macos-launch.py "$app" "$home" before
  fi
  mv "$app" "$installed/backup/"
fi

hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$mount" "$image" >/dev/null
attached=true
source scripts/dmg-python.sh
if python=$(dmg_python); then
  cmp assets/DMG_Background.jpg "$mount/.background.jpg"
  "$python" - "$mount/.DS_Store" <<'PYTHON'
import sys
from ds_store import DSStore

with DSStore.open(sys.argv[1], "r") as store:
    view = store["."]["icvp"]
    if view["backgroundType"] != 2 or not view.get("backgroundImageAlias"):
        raise SystemExit("Missing Finder background image")
    size = view["iconSize"]
    if size != 90:
        raise SystemExit(f"Unexpected Finder icon size: {size}")
PYTHON
else
  cmp assets/DMG_Background.jpg "$mount/.background/DMG_Background.jpg"
fi
[[ $(readlink "$mount/Applications") == /Applications ]] || { echo "Missing Applications shortcut" >&2; exit 1; }
ditto "$mount/$name.app" "$app"
hdiutil detach "$mount" >/dev/null
attached=false

info="$app/Contents/Info.plist"
check_key() {
  local actual
  actual=$(plutil -extract "$1" raw -o - "$info")
  [[ $actual == "$2" ]] || { echo "Unexpected $1: $actual" >&2; exit 1; }
}
check_key CFBundleIdentifier com.example.affinityscriptmanager
check_key CFBundleShortVersionString "$version"
check_key CFBundleDisplayName "$name"
check_key CFBundleIconFile icon.icns
check_key CFBundleExecutable affinity-script-manager
cmp src-tauri/icons/icon.icns "$app/Contents/Resources/icon.icns"
binary="$app/Contents/MacOS/affinity-script-manager"
[[ -x $binary ]]
cmp "$bundle/macos/$name.app/Contents/MacOS/affinity-script-manager" "$binary"
actual=$(lipo -archs "$binary" | tr ' ' '\n' | LC_ALL=C sort | xargs)
[[ "$actual" == "${expected[*]}" ]] || { echo "Unexpected CPU architectures: $actual" >&2; exit 1; }
codesign --verify --all-architectures --deep --strict "$app"
for arch in "${expected[@]}"; do
  signature=$(codesign --display --arch "$arch" -vv "$app" 2>&1)
  [[ $signature == *'Identifier=com.example.affinityscriptmanager'* && $signature == *'runtime)'* ]] ||
    { echo "Missing app identifier or hardened runtime for $arch" >&2; exit 1; }
  codesign --display --arch "$arch" --entitlements - "$app" >"$installed/entitlements.plist"
  if [[ -s "$installed/entitlements.plist" ]]; then
    python3 -c 'import plistlib,sys
with open(sys.argv[1],"rb") as f:
    keys = plistlib.load(f)
for key in ("allow-jit","allow-unsigned-executable-memory","disable-library-validation"):
    if keys.get("com.apple.security.cs."+key):
        sys.exit("Unexpected Electron exception: "+key)' "$installed/entitlements.plist"
  fi
done
unexpected=$(find "$app" \( -iname '*Electron*' -o -iname '*.asar' -o -name node_modules -o -name '*.js' -o -name '*.node' \) -print)
[[ -z $unexpected ]] || { echo "Unexpected runtime files: $unexpected" >&2; exit 1; }
echo "Verified $target DMG, copied app, icon, identity, version, architecture and local signature."

if [[ ${#architectures[@]} -gt 0 ]]; then
  for arch in "${architectures[@]}"; do
    launch_home=$home
    if [[ $arch != "${architectures[0]}" ]]; then
      launch_home=$(mktemp -d "$installed/launch.XXXXXX")
    fi
    python3 .github/tests/macos-launch.py "$app" "$launch_home" "$arch"
  done
fi

if [[ -n $previous ]]; then
  mv "$app" "$installed/preview.app"
  mv "$installed/backup/$name.app" "$app"
  if $signed; then codesign --verify --deep --strict "$app"; fi
  check_key CFBundleShortVersionString "$old_version"
  diff --no-dereference -qr "$previous" "$app"
  [[ ! -e "$app/Contents/MacOS/affinity-script-manager" ]]
  if [[ ${#architectures[@]} -gt 0 ]]; then
    python3 .github/tests/macos-launch.py "$app" "$home" after
  fi
  echo "Replaced a temporary copy of Electron $old_version with Tauri $version and restored the original bundle."
fi
