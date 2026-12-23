// A ticket is issued before dispatch so cancellation also covers work
// queued behind the previous snapshot, even if it has not started yet.
#[derive(Default)]
pub struct Jobs(tokio::sync::watch::Sender<u32>);

impl Jobs {
    pub fn begin(&self) -> u32 {
        let mut ticket = 0;
        self.0.send_modify(|current| {
            *current = current.wrapping_add(1).max(1);
            ticket = *current;
        });
        ticket
    }

    pub fn cancel(&self, ticket: u32) {
        self.0.send_if_modified(|current| {
            if *current != ticket {
                return false;
            }
            *current = current.wrapping_add(1).max(1);
            true
        });
    }

    pub async fn run<T>(
        &self,
        ticket: u32,
        job: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let mut changes = self.0.subscribe();
        if ticket == 0 || *changes.borrow_and_update() != ticket {
            return Err("Request cancelled".into());
        }
        tokio::select! {
            biased;
            _ = changes.changed() => Err("Request cancelled".into()),
            result = job => result,
        }
    }
}

impl Jobs {
    // Calls made as part of running a script outlive editor navigation.
    pub async fn editor<T>(
        &self,
        ticket: Option<u32>,
        job: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        match ticket {
            Some(id) => self.run(id, job).await,
            None => job.await,
        }
    }
}

#[tauri::command]
pub fn editor_begin(state: tauri::State<'_, Jobs>) -> u32 {
    state.begin()
}

#[tauri::command]
pub fn editor_cancel(state: tauri::State<'_, Jobs>, ticket: u32) {
    state.cancel(ticket);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn navigation_only_interrupts_the_target_editor_read() {
        let editor = Jobs::default();
        let docs = Jobs::default();
        let doc = docs.begin();
        let first = editor.begin();
        let mut read = Box::pin(editor.editor::<()>(Some(first), std::future::pending()));
        assert!(futures_util::poll!(&mut read).is_pending());
        editor.cancel(first);
        assert!(matches!(
            futures_util::poll!(&mut read),
            std::task::Poll::Ready(Err(_))
        ));
        let next = editor.begin();
        editor.cancel(first);
        assert_eq!(editor.editor(Some(next), async { Ok(1) }).await, Ok(1));
        assert_eq!(editor.editor(None, async { Ok(2) }).await, Ok(2));
        assert_eq!(docs.run(doc, async { Ok(3) }).await, Ok(3));
    }
}
