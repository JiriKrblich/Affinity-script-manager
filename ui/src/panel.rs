use crate::call;
pub use asm_core::ipc::Panel;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy)]
pub struct Request {
    panel: Panel,
    active: RwSignal<Option<u32>>,
}

impl Request {
    pub fn new(panel: Panel) -> Self {
        let request = Self {
            panel,
            active: RwSignal::new(None),
        };
        on_cleanup(move || {
            if let Some(ticket) = request.active.try_get_untracked().flatten() {
                request.cancel(ticket);
            }
        });
        request
    }

    fn cancel(self, ticket: u32) {
        spawn_local(async move {
            let _ = call::<()>("panel_cancel", json!({"panel":self.panel,"ticket":ticket})).await;
        });
    }

    pub async fn begin(self) -> Result<u32, String> {
        if self.active.is_disposed() {
            return Err("Request cancelled".into());
        }
        let ticket = call::<u32>("panel_begin", json!({"panel":self.panel})).await?;
        // The panel may have closed while its native ticket was in transit.
        if self.active.is_disposed() {
            self.cancel(ticket);
            return Err("Request cancelled".into());
        }
        self.active.set(Some(ticket));
        Ok(ticket)
    }

    pub async fn run<T: serde::de::DeserializeOwned>(
        self,
        command: &str,
        mut args: serde_json::Value,
    ) -> Result<T, String> {
        let ticket = self.begin().await?;
        args["ticket"] = json!(ticket);
        let result = call(command, args).await;
        if self.active.try_get_untracked() == Some(Some(ticket)) {
            self.active.set(None);
        }
        result
    }
}
