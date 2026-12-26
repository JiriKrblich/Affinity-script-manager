#!/usr/bin/env bash
# Build on the target OS. Git Bash is supported on Windows.
set -euo pipefail
cd "$(dirname "$0")"

usage() {
  echo "Usage: ./build.sh [--plan] [dev|native|x64|arm64|universal|all] [--debug]" >&2
  exit 2
}

plan=false
if [[ ${1:-} == --plan ]]; then plan=true; shift; fi
arch=${1:-native}
if [[ $# -gt 0 ]]; then shift; fi
if [[ $arch == dev ]]; then
  cmd=(cargo tauri dev --no-watch --no-dev-server)
  if [[ $# == 2 && $1 == --config ]]; then cmd+=("$@"); elif [[ $# != 0 ]]; then usage; fi
  echo "${cmd[*]}"
  if ! $plan; then
    source scripts/build-inputs.sh
    exec "${cmd[@]}"
  fi
  exit 0
fi

extra=()
if [[ ${1:-} == --debug ]]; then extra+=(--debug); shift; fi
[[ $# == 0 ]] || usage

dmg_tool=""
host=$(rustc -vV | sed -n 's/^host: //p')
case "$host" in
  *-apple-darwin)
    platform=apple-darwin
    source scripts/dmg-python.sh
    if dmg_tool=$(dmg_python); then
      bundles=app
    else
      echo "Python 3.11+ with dmgbuild unavailable. Using Tauri DMG packaging." >&2
      bundles=app,dmg
    fi
    ;;
  *-pc-windows-msvc) platform=pc-windows-msvc; bundles=nsis ;;
  *-unknown-linux-gnu) platform=unknown-linux-gnu; bundles=appimage ;;
  *) echo "Unsupported build host: $host" >&2; exit 2 ;;
esac

build() {
  local target
  case "$1" in
    native) target=$host ;;
    x64) target=x86_64-$platform ;;
    arm64) target=aarch64-$platform ;;
    universal) [[ $platform == apple-darwin ]] || usage; target=universal-apple-darwin ;;
    *) usage ;;
  esac
  if [[ $platform == unknown-linux-gnu && $target != "$host" ]]; then
    echo "Build AppImage on a native $target Linux runner." >&2
    exit 2
  fi
  local cmd=(cargo tauri build --target "$target" --bundles "$bundles" --config src-tauri/tauri.release.conf.json)
  if [[ ${#extra[@]} -gt 0 ]]; then cmd+=("${extra[@]}"); fi
  cmd+=(-- --locked)
  printf '%s ' "${cmd[@]}"
  printf '\n'
  if ! $plan; then
    if [[ $platform == apple-darwin ]]; then
      export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
    fi
    "${cmd[@]}"
  fi
  if [[ -n $dmg_tool ]]; then
    local profile=release
    if [[ ${#extra[@]} -gt 0 ]]; then profile=debug; fi
    local root=${CARGO_TARGET_DIR:-target}
    echo "Package DMG for $target ($profile)"
    if ! $plan; then
      "$dmg_tool" scripts/macos-dmg.py "$root/$target/$profile/bundle" "${target%%-*}"
    fi
  fi
}

if ! $plan; then source scripts/build-inputs.sh; fi

if [[ $arch == all ]]; then
  case "$platform" in
    apple-darwin) build x64; build arm64; build universal ;;
    pc-windows-msvc) build x64; build arm64 ;;
    unknown-linux-gnu) build native ;;
  esac
else
  build "$arch"
fi
