use std::{fs, io};

pub(crate) struct ExclusiveLock(fs::File);

impl Drop for ExclusiveLock {
    fn drop(&mut self) {
        // A concurrent process launch can briefly inherit a duplicate handle.
        // Release the lock at the end of the mutation even if that copy lives on.
        let _ = self.0.unlock();
    }
}

impl ExclusiveLock {
    pub(crate) fn acquire(file: fs::File, busy: &'static str) -> io::Result<Self> {
        file.try_lock().map_err(|error| match error {
            fs::TryLockError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, busy),
            fs::TryLockError::Error(e) => e,
        })?;
        Ok(Self(file))
    }
    #[cfg(all(test, unix))]
    pub(crate) fn duplicate(&self) -> io::Result<fs::File> {
        self.0.try_clone()
    }
}
