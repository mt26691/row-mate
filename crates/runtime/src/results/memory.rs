//! How much the results take, and who has looked at which. The interface and the runtime share this without a lock.

use std::collections::HashSet;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use arrow::array::{Array, ArrayRef};
use tandem_core::RunId;
use tokio::sync::Notify;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender, error::SendError};

use super::Batch;
use super::grown::Grown;
use crate::guard::blocking;

/// What all results together may take, unless somebody sets another number: 512 MB.
pub const MEMORY_CAP: usize = 512 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct Memory {
    pub cap: AtomicUsize,
    /// Everything that is not freed yet, also what was evicted and is still held by somebody.
    used: AtomicUsize,
    /// The part of `used` that the runtime has let go. It is free as soon as the interface lets go too.
    leaving: AtomicUsize,
    /// Counts all looks at results. A higher number is a later look.
    looks: AtomicU64,
    /// The run whose result is on the screen, as far as we know.
    shown: AtomicU64,
    /// Something was freed.
    pub freed: Notify,
    garbage: UnboundedSender<Garbage>,
}

impl Memory {
    /// The other end goes to [`sweep`].
    pub fn new(cap: usize) -> (Arc<Self>, UnboundedReceiver<Garbage>) {
        let (garbage, swept) = mpsc::unbounded_channel();
        let memory = Self {
            cap: AtomicUsize::new(cap),
            used: AtomicUsize::new(0),
            leaving: AtomicUsize::new(0),
            looks: AtomicU64::new(0),
            shown: AtomicU64::new(0),
            freed: Notify::new(),
            garbage,
        };
        (Arc::new(memory), swept)
    }

    pub fn used(&self) -> usize {
        self.used.load(Relaxed)
    }

    pub fn leaving(&self) -> usize {
        self.leaving.load(Relaxed)
    }

    /// The number of a look that happens now.
    pub fn look(&self) -> u64 {
        self.looks.fetch_add(1, Relaxed)
    }

    pub fn show(&self, run: RunId) {
        self.shown.store(run.number(), Relaxed);
    }

    pub fn shown(&self) -> RunId {
        RunId::new(self.shown.load(Relaxed))
    }

    /// For one caller at a time, see [`Store`](super::store::Store).
    pub fn take(&self, bytes: usize) {
        self.used.fetch_add(bytes, Relaxed);
    }

    /// Nobody is meant to see these bytes any more.
    pub fn leave(&self, bytes: usize) {
        self.leaving.fetch_add(bytes, Relaxed);
    }

    /// Takes rows away from whoever held them last. To free a million of them takes longer than a frame, and that can be
    /// the interface.
    pub fn throw_away(&self, garbage: Garbage) {
        if let Err(SendError(garbage)) = self.garbage.send(garbage) {
            // The runtime is gone, and the app is about to be.
            drop(garbage);
        }
    }
}

/// Rows that nobody has any more.
pub(crate) struct Garbage {
    pub batches: Grown<Batch>,
    pub bytes: usize,
    pub leaving: bool,
    pub memory: Arc<Memory>,
}

impl Drop for Garbage {
    fn drop(&mut self) {
        drop(mem::take(&mut self.batches));
        // In this order, a run that looks in between waits for a moment instead of evicting one too many.
        self.memory.used.fetch_sub(self.bytes, Relaxed);
        if self.leaving {
            self.memory.leaving.fetch_sub(self.bytes, Relaxed);
        }
        self.memory.freed.notify_waiters();
    }
}

/// Ends with tokio.
pub(crate) async fn sweep(mut garbage: UnboundedReceiver<Garbage>) {
    let mut freed = 0;
    while let Some(mut garbage) = garbage.recv().await {
        freed += garbage.bytes;
        let is_much = freed >= MUCH;
        if is_much {
            freed = 0;
        }
        let _ = blocking(move || {
            drop(mem::take(&mut garbage.batches));
            if is_much {
                give_back();
            }
            // Only now somebody else gets the room.
            drop(garbage);
        })
        .await;
    }
}

/// So much has to be freed before it is given back. While that happens, no other thread can allocate for some
/// milliseconds, and the interface is one of them.
const MUCH: usize = 32 * 1024 * 1024;

/// The allocator of Linux keeps what was freed, for each thread on its own. After a few results the process would hold
/// several times the cap (`tests/resident.rs`).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_back() {
    // SAFETY: this is how glibc declares it. It takes no pointer, and any thread may call it at any time.
    unsafe extern "C" {
        safe fn malloc_trim(keep: usize) -> std::ffi::c_int;
    }
    malloc_trim(0);
}

/// Nobody has measured yet whether macOS needs this too.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn give_back() {}

/// The size of batches as the allocator sees them, and not only of their values: a batch of one narrow row takes about
/// thirty times as much as its values.
#[derive(Default)]
pub(crate) struct Scale {
    /// The buffers of the last batch that was kept.
    last: HashSet<usize>,
}

impl Scale {
    /// Returns the bytes, and the buffers for [`Self::keep`].
    ///
    /// A buffer counts in full, however small the piece of it is that the batch shows. If the batch before had a piece
    /// of the same one, it was counted there. One that comes back later counts again, which is too much and not too
    /// little.
    pub fn weigh(&self, columns: &[ArrayRef]) -> (usize, HashSet<usize>) {
        let mut buffers = HashSet::new();
        let mut bytes = block(size_of_val(columns));
        for column in columns {
            let array = column.get_array_memory_size() - column.get_buffer_memory_size();
            bytes += block(COUNTERS + array);
            let data = column.to_data();
            let nulls = data.nulls().map(|nulls| nulls.buffer());
            for buffer in data.buffers().iter().chain(nulls) {
                let place = buffer.data_ptr().as_ptr() as usize;
                if buffers.insert(place) && !self.last.contains(&place) {
                    bytes += block(COUNTERS + BUFFER) + block(buffer.capacity());
                }
            }
        }
        (bytes, buffers)
    }

    pub fn keep(&mut self, buffers: HashSet<usize>) {
        self.last = buffers;
    }
}

/// The two counters of an `Arc`.
const COUNTERS: usize = 2 * size_of::<usize>();

/// `arrow_buffer::Bytes` of version 60.3.0, which is private.
const BUFFER: usize = 40;

/// What the allocator of Linux takes for so many bytes. That of macOS takes a little less.
pub(super) fn block(bytes: usize) -> usize {
    match bytes {
        0 => 0,
        bytes => (bytes + size_of::<usize>()).next_multiple_of(16).max(32),
    }
}
