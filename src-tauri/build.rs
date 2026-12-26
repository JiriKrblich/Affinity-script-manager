fn main() {
    println!("cargo:rerun-if-env-changed=ASM_NATIVE_INPUTS");
    tauri_build::build()
}
