use std::array;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::memory::block;

/// A list that only ever grows. Reading it takes no lock, so it never waits for whoever adds to it.
///
/// Nothing in it moves: the list is made of pieces, each twice as long as the one before, and a new piece is made when
/// the last one is full.
pub(crate) struct Grown<T> {
    pieces: [OnceLock<Box<[OnceLock<T>]>>; usize::BITS as usize],
    /// Raised after the entry is in its place, so whoever sees the number finds the entry.
    len: AtomicUsize,
}

impl<T> Grown<T> {
    pub fn len(&self) -> usize {
        self.len.load(Ordering::Acquire)
    }

    pub fn get(&self, at: usize) -> Option<&T> {
        let (piece, place) = position(at)?;
        self.pieces[piece].get()?.get(place)?.get()
    }

    /// The bytes that the next entry needs for the list itself. Mostly none, because there is a place for it already.
    pub fn next_piece(&self) -> usize {
        match position(self.len.load(Ordering::Relaxed)) {
            Some((piece, 0)) => block(size_of::<OnceLock<T>>() << piece),
            _ => 0,
        }
    }

    /// For one caller at a time. Of two at once, one entry would be lost.
    pub fn push(&self, entry: T) {
        let at = self.len.load(Ordering::Relaxed);
        let Some((piece, place)) = position(at) else {
            return;
        };
        let piece =
            self.pieces[piece].get_or_init(|| (0..1 << piece).map(|_| OnceLock::new()).collect());
        let _ = piece[place].set(entry);
        self.len.store(at + 1, Ordering::Release);
    }
}

impl<T> Default for Grown<T> {
    fn default() -> Self {
        Self {
            pieces: array::from_fn(|_| OnceLock::new()),
            len: AtomicUsize::new(0),
        }
    }
}

/// Piece 0 holds entry 0, piece 1 the entries 1 and 2, piece 2 those from 3 to 6.
fn position(at: usize) -> Option<(usize, usize)> {
    let number = at.checked_add(1)?;
    let piece = number.ilog2() as usize;
    Some((piece, number - (1 << piece)))
}
