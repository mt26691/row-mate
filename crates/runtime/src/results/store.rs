//! Keeps the rows of all runs under one cap, and decides which ones have to go.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use arrow::array::{Array, ArrayRef};
use tandem_connector_api::RowBatch;
use tandem_core::{Command, RunId};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, timeout_at};

use super::memory::{Memory, Scale};
use super::{Batch, Rows};
use crate::answers::Reply;

/// How long a run waits for the interface to let go of an evicted result. It does so when it paints the next time.
const LETTING_GO: Duration = Duration::from_secs(2);

pub(crate) struct Store {
    memory: Arc<Memory>,
    kept: Mutex<HashMap<RunId, Kept>>,
    evicted: UnboundedSender<RunId>,
}

struct Kept {
    rows: Arc<Rows>,
    /// The workspace knows that the run is over. Until then it can load more, and is never evicted.
    over: bool,
}

/// Whether some more bytes can be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    Taken,
    /// Once everything is freed that nobody may see any more.
    Soon,
    No,
}

impl Store {
    /// Hears through the channel which runs lost their rows, see [`report`].
    pub fn new(memory: Arc<Memory>, evicted: UnboundedSender<RunId>) -> Self {
        Self {
            memory,
            kept: Mutex::default(),
            evicted,
        }
    }

    pub fn keep(&self, rows: Arc<Rows>) {
        let over = false;
        self.kept().insert(rows.run, Kept { rows, over });
    }

    /// Call it after the workspace was told, so that it never hears of an eviction first.
    pub fn over(&self, run: RunId) {
        if let Some(kept) = self.kept().get_mut(&run) {
            kept.over = true;
        }
    }

    pub fn drop_result(&self, run: RunId) {
        if let Some(kept) = self.kept().remove(&run) {
            kept.rows.leave();
        }
    }

    /// Evicts what has to go for these bytes, the one that was viewed least recently first, and no more than that. If
    /// it would not be enough, nothing is evicted.
    fn make_room(&self, rows: &Rows, bytes: usize) -> Room {
        let memory = &self.memory;
        let mut all = self.kept();
        let wanted = memory.used().saturating_add(bytes);
        let too_many = wanted.saturating_sub(memory.cap.load(Relaxed));
        if too_many == 0 {
            rows.take(bytes);
            return Room::Taken;
        }
        let mut missing = too_many.saturating_sub(memory.leaving());
        if missing > 0 {
            let shown = memory.shown();
            let mut can_go: Vec<_> = all
                .values()
                .filter(|kept| kept.over && kept.rows.run != shown && kept.rows.bytes() > 0)
                .map(|kept| (kept.rows.last_look(), kept.rows.bytes(), kept.rows.run))
                .collect();
            if can_go.iter().map(|(_, bytes, _)| bytes).sum::<usize>() < missing {
                return Room::No;
            }
            can_go.sort_unstable();
            for (_, bytes, run) in can_go {
                if missing == 0 {
                    break;
                }
                missing = missing.saturating_sub(bytes);
                if let Some(kept) = all.remove(&run) {
                    tracing::info!(%run, bytes, "a result was evicted");
                    kept.rows.leave();
                    let _ = self.evicted.send(run);
                }
            }
        }
        Room::Soon
    }

    /// A thread that panicked while it held this can have left nothing half done.
    fn kept(&self) -> MutexGuard<'_, HashMap<RunId, Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Tells the workspace, and waits while the interface is behind.
pub(crate) async fn report(mut evicted: UnboundedReceiver<RunId>, reply: Reply) {
    while let Some(run) = evicted.recv().await {
        reply.send(Command::ResultEvicted { run }).await;
    }
}

/// The only one who adds rows to a result.
pub(crate) struct Writer {
    store: Arc<Store>,
    rows: Arc<Rows>,
    scale: Scale,
    count: usize,
}

/// A batch that has arrived and is not in the result yet.
pub(crate) struct Parcel {
    columns: Box<[ArrayRef]>,
    rows: usize,
    bytes: usize,
    buffers: HashSet<usize>,
    wait_until: Instant,
}

impl Parcel {
    /// Whoever waits for room for it gets the answer now.
    pub fn hurry(&mut self) {
        self.wait_until = Instant::now();
    }
}

impl Writer {
    pub fn new(store: Arc<Store>, rows: Arc<Rows>) -> Self {
        Self {
            store,
            rows,
            scale: Scale::default(),
            count: 0,
        }
    }

    /// For a batch that was accepted. Lets go of its schema, which is often larger than a small batch.
    pub fn pack(&self, batch: RowBatch) -> Parcel {
        let (_, mut columns, rows) = batch.into_records().into_parts();
        // Whoever builds an array reserves more than it needs in the end.
        columns.iter_mut().for_each(Array::shrink_to_fit);
        let (bytes, buffers) = match rows {
            0 => (0, HashSet::new()),
            _ => self.scale.weigh(&columns),
        };
        Parcel {
            columns: columns.into(),
            rows,
            bytes,
            buffers,
            wait_until: Instant::now() + LETTING_GO,
        }
    }

    /// Whether the parcel can be added. If so, its room is taken. Can be dropped and asked again.
    pub async fn room_for(&self, parcel: &Parcel) -> bool {
        loop {
            // Before the question, because nothing that is freed from here on is missed.
            let freed = self.store.memory.freed.notified();
            match self.ask(parcel) {
                Room::Taken => return true,
                Room::No => return false,
                Room::Soon => {}
            }
            if timeout_at(parcel.wait_until, freed).await.is_err() {
                return false;
            }
        }
    }

    /// The same for a run that cannot wait, because it is over.
    pub fn has_room_for(&self, parcel: &Parcel) -> bool {
        self.ask(parcel) == Room::Taken
    }

    fn ask(&self, parcel: &Parcel) -> Room {
        if parcel.rows == 0 {
            return Room::Taken;
        }
        let list = self.rows.batches.next_piece();
        self.store.make_room(&self.rows, parcel.bytes + list)
    }

    /// Only after there was room for it.
    pub fn add(&mut self, parcel: Parcel) {
        if parcel.rows > 0 {
            let start = self.count;
            self.count += parcel.rows;
            self.scale.keep(parcel.buffers);
            self.rows.batches.push(Batch {
                start,
                end: self.count,
                columns: parcel.columns,
            });
        }
    }

    pub fn count(&self) -> u64 {
        self.count as u64
    }
}
