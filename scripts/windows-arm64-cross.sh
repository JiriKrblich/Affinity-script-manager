#!/usr/bin/env bash
# Experimental Linux -> Windows ARM64 build. Native Windows builds use build.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
target=aarch64-pc-windows-gnullvm
export CC_aarch64_pc_windows_gnullvm=aarch64-w64-mingw32-clang
export AR_aarch64_pc_windows_gnullvm=llvm-ar
export CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER=aarch64-w64-mingw32-clang
export CARGO_TARGET_DIR="$PWD/target"
release="$CARGO_TARGET_DIR/$target/release"
for tool in aarch64-w64-mingw32-clang llvm-ar llvm-objdump makensis 7z; do
  command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }
done
source scripts/build-inputs.sh
config=src-tauri/tauri.release.conf.json
cargo tauri build --target "$target" --no-bundle --config "$config" -- --locked
# Tauri 2.11.1's bundler automatically copies the DLL for -gnu only.
# -gnullvm dynamically links it too. Stage it beside the EXE at install time.
test -f "$release/WebView2Loader.dll"
cargo tauri bundle --target "$target" --bundles nsis --config "$config" \
  --config '{"bundle":{"resources":{"../target/aarch64-pc-windows-gnullvm/release/WebView2Loader.dll":"WebView2Loader.dll"}}}'
packages=("$release"/bundle/nsis/*_arm64-setup.exe)
[[ ${#packages[@]} == 1 && -f "${packages[0]}" ]] || exit 1
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
7z x -o"$scratch" "${packages[0]}" affinity-script-manager.exe WebView2Loader.dll >/dev/null
cmp "$release/WebView2Loader.dll" "$scratch/WebView2Loader.dll"
for file in affinity-script-manager.exe WebView2Loader.dll; do
  llvm-objdump -f "$scratch/$file" | grep -i 'architecture: aarch64'
done
