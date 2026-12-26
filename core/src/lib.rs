const _: Option<&str> = option_env!("ASM_CORE_INPUTS");

#[cfg(not(target_arch = "wasm32"))]
pub mod archive;
pub mod language;

pub mod api;
pub mod community;
#[cfg(not(target_arch = "wasm32"))]
pub mod directory_id;
pub mod docs;
pub mod editor;
pub mod health;
pub mod highlight;
pub mod import;
#[cfg(not(target_arch = "wasm32"))]
pub mod index;
pub mod ipc;
#[cfg(not(target_arch = "wasm32"))]
pub mod legacy;
#[cfg(not(target_arch = "wasm32"))]
pub mod library;
pub mod listing;
#[cfg(not(target_arch = "wasm32"))]
mod lock;
pub mod metadata;
pub mod preferences;
#[cfg(not(target_arch = "wasm32"))]
pub mod profile;
pub mod reconcile;
pub mod relocation;
pub mod review;
pub mod watched;
