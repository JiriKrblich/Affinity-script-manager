# Archives can restore older mtimes into a shared Cargo target directory.
# Cargo tracks these values through option_env! in the two workspace libraries.
asm_inputs() {
  local digest=(sha256sum)
  if ! command -v sha256sum >/dev/null; then digest=(shasum -a 256); fi
  find "$@" -type f ! -name '._*' -exec "${digest[@]}" {} + |
    LC_ALL=C sort | "${digest[@]}" | cut -d ' ' -f 1
}

ASM_CORE_INPUTS=$(asm_inputs Cargo.toml Cargo.lock core/Cargo.toml core/src locales \
  community-checksums.json ui/Cargo.toml ui/src ui/index.html ui/editor.css assets styles.css workspace.css)
ASM_NATIVE_INPUTS=$(asm_inputs Cargo.toml Cargo.lock affinity/Cargo.toml affinity/src \
  src-tauri/Cargo.toml src-tauri/src src-tauri/build.rs src-tauri/icons src-tauri/*.json)
export ASM_CORE_INPUTS ASM_NATIVE_INPUTS
