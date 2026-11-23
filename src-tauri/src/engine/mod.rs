pub mod hls;
pub mod http;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::job::PartState;
use crate::net::DlError;

/// Where an engine reads and writes the progress of one source.
pub trait PartSink: Send + Sync + 'static {
    fn snapshot(&self) -> Option<PartState>;
    fn update(&self, f: &mut dyn FnMut(&mut Option<PartState>));
}

/// Limits the parallel connections of one download and lowers the limit to what the server allows.
///
/// Many file hosts accept only a few connections from one IP address. A request that fails while
/// other requests of the same download still get data does not count as a failed attempt. Its
/// connection slot is removed, and the request waits until another request ends and frees a slot.
pub struct ConnLimit {
    slots: Arc<Semaphore>,
    limit: AtomicUsize,
    progress: AtomicU64,
}

impl ConnLimit {
    pub fn new(connections: usize) -> Self {
        let n = connections.max(1);
        Self {
            slots: Arc::new(Semaphore::new(n)),
            limit: AtomicUsize::new(n),
            progress: AtomicU64::new(0),
        }
    }

    /// Waits for a free connection slot.
    pub async fn acquire(
        &self,
        cancel: &CancellationToken,
    ) -> Result<OwnedSemaphorePermit, DlError> {
        tokio::select! {
            _ = cancel.cancelled() => Err(DlError::cancelled()),
            p = self.slots.clone().acquire_owned() => {
                Ok(p.expect("the connection semaphore is never closed"))
            }
        }
    }

    /// Records that a request received data.
    pub fn record_progress(&self) {
        self.progress.fetch_add(1, Ordering::Relaxed);
    }

    /// A mark to compare with `progressed_since` later.
    pub fn mark(&self) -> u64 {
        self.progress.load(Ordering::Relaxed)
    }

    /// True when some request received data after `mark` was taken.
    pub fn progressed_since(&self, mark: u64) -> bool {
        self.mark() != mark
    }

    /// Removes the slot of `permit` for good. Returns the permit when it is the last slot.
    pub fn shrink(&self, permit: OwnedSemaphorePermit) -> Option<OwnedSemaphorePermit> {
        let lowered = self
            .limit
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |l| {
                (l > 1).then(|| l - 1)
            })
            .is_ok();
        if lowered {
            permit.forget();
            None
        } else {
            Some(permit)
        }
    }

    #[cfg(test)]
    pub fn limit(&self) -> usize {
        self.limit.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
pub mod testing {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub struct MemorySink(pub Mutex<Option<PartState>>);

    impl PartSink for MemorySink {
        fn snapshot(&self) -> Option<PartState> {
            self.0.lock().unwrap().clone()
        }

        fn update(&self, f: &mut dyn FnMut(&mut Option<PartState>)) {
            f(&mut self.0.lock().unwrap());
        }
    }
}
