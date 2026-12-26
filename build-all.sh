#!/usr/bin/env bash
# Build the same committed tree on local machines/VMs. No push or release.
set -euo pipefail
cd "$(dirname "$0")"

# A runner receives a tar archive on stdin and returns one installer on stdout.
# Keep diagnostics (including build.sh output) on stderr.
worker=$(cat scripts/build-worker.sh)
case "${1:-}" in
  --plan|"") ;;
  *) echo "Usage: bash build-all.sh [--plan]" >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || exit 2
host=$(rustc -vV | sed -n 's/^host: //p')
revision=$(git rev-parse --verify HEAD)
version=$(git show "$revision:Cargo.toml" | sed -n 's/^version = "\([^"]*\)"/\1/p')
[[ $version =~ ^[0-9][0-9A-Za-z.+-]*$ ]] || exit 1
jobs=(macOS:x64:dmg macOS:arm64:dmg macOS:universal:dmg Windows:x64:exe Windows:arm64:exe Linux:x64:AppImage Linux:arm64:AppImage)
out="target/artifacts/${revision:0:12}"
matrix() {
  local job os arch ext key runner name
  for job in "${jobs[@]}"; do
    IFS=: read -r os arch ext <<< "$job"
    case "$os:$arch:$host" in
      macOS:*:*-apple-darwin|Windows:*:*-pc-windows-msvc|Linux:x64:x86_64-unknown-linux-gnu|Linux:arm64:aarch64-unknown-linux-gnu) runner=bash ;;
      *)
        case "$os:$arch" in
          macOS:*) key=ASM_MACOS ;;
          Windows:*) key=ASM_WINDOWS ;;
          Linux:x64) key=ASM_LINUX_X64 ;;
          Linux:arm64) key=ASM_LINUX_ARM64 ;;
        esac
        runner=${!key:-}
        if [[ -z $runner ]]; then
          if [[ $1 == plan ]]; then runner="set $key"
          else echo "Set $key to a local runner executable (see BUILDING.md)" >&2; exit 2; fi
        fi ;;
    esac
    name="Script-Manager-$version-$os-$arch.$ext"
    case $1 in
      plan) echo "$name  ($runner)" ;;
      check) command -v "$runner" >/dev/null || { echo "Missing runner $runner" >&2; exit 2; } ;;
      build)
        echo "Building $name" >&2
        "$runner" -c "$worker" asm "$os" "$arch" < "$tmp/source.tar" > "$tmp/$name"
        [[ -s "$tmp/$name" ]]
        if [[ $os == Linux ]]; then chmod +x "$tmp/$name"; fi ;;
    esac
  done
}
if [[ ${1:-} == --plan ]]; then matrix plan; exit 0; fi
matrix check
[[ -z $(git status --porcelain --untracked-files=normal) ]] || { echo "Commit changes first. Builds use git archive HEAD." >&2; exit 1; }
[[ ! -e $out ]] || { echo "$out already exists" >&2; exit 1; }
mkdir -p target/artifacts
tmp=$(mktemp -d target/artifacts/.build.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
git archive --format=tar "$revision" > "$tmp/source.tar"
matrix build
rm "$tmp/source.tar"
(
  cd "$tmp"
  if command -v sha256sum >/dev/null; then sha256sum Script-* > SHA256SUMS.txt
  else shasum -a 256 Script-* > SHA256SUMS.txt; fi
)
mv "$tmp" "$out"
echo "$out"
