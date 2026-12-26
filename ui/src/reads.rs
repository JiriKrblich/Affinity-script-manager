use crate::{call, json, spawn_local};
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Reads {
    busy: RwSignal<bool>,
    generation: StoredValue<u64>,
    active: StoredValue<Option<Read>>,
}

#[derive(Clone, Copy)]
pub struct Read {
    owner: Reads,
    id: u64,
    ticket: Option<u32>,
}

fn cancel_native(ticket: u32) {
    spawn_local(async move {
        let _ = call::<()>("editor_cancel", json!({"ticket":ticket})).await;
    });
}

impl Reads {
    pub fn new(busy: RwSignal<bool>) -> Self {
        Self {
            busy,
            generation: StoredValue::new(0),
            active: StoredValue::new(None),
        }
    }

    pub fn start(self) -> Option<Read> {
        if self.busy.get_untracked() {
            return None;
        }
        let id = self.generation.get_value().wrapping_add(1);
        self.generation.set_value(id);
        let read = Read {
            owner: self,
            id,
            ticket: None,
        };
        self.active.set_value(Some(read));
        self.busy.set(true);
        Some(read)
    }

    pub fn cancel(self) {
        if let Some(read) = self.active.get_value() {
            read.finish();
            if let Some(ticket) = read.ticket {
                cancel_native(ticket);
            }
        }
    }
}

impl Read {
    pub fn current(self) -> bool {
        self.owner
            .active
            .get_value()
            .is_some_and(|read| read.id == self.id)
    }

    // Late responses must never unlock a subsequent save or run.
    pub fn finish(self) -> bool {
        if !self.current() {
            return false;
        }
        self.owner.active.set_value(None);
        self.owner.busy.set(false);
        true
    }

    pub async fn remote<T: serde::de::DeserializeOwned>(
        mut self,
        command: &str,
        mut args: serde_json::Value,
    ) -> Result<T, String> {
        if !self.current() {
            return Err("Request cancelled".into());
        }
        let ticket = call::<u32>("editor_begin", json!({})).await?;
        if !self.current() {
            cancel_native(ticket);
            return Err("Request cancelled".into());
        }
        self.ticket = Some(ticket);
        self.owner.active.set_value(Some(self));
        args["ticket"] = json!(ticket);
        call(command, args).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_reply_cannot_unlock_another_read_or_save() {
        let owner = Owner::new();
        owner.with(|| {
            let busy = RwSignal::new(false);
            let reads = Reads::new(busy);
            let first = reads.start().unwrap();
            assert!(reads.start().is_none());
            reads.cancel();
            assert!(!busy.get_untracked());
            let next = reads.start().unwrap();
            assert!(!first.finish());
            assert!(busy.get_untracked());
            assert!(next.finish());
            busy.set(true);
            reads.cancel();
            assert!(!next.finish());
            assert!(busy.get_untracked());
        });
    }
}
