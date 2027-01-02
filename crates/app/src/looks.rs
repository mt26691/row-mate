//! What the person has before them, told to the workspace for agents.
//!
//! A scrolled list passes a hundred rows, and the arrow keys as many cells. An agent asks for what somebody looks at, so
//! it is told when a movement has ended and not with each step of it.

use gpui_kit::{Context, Task};
use std::time::Duration;

/// Twice as long without a change, and it has ended.
const PAUSE: Duration = Duration::from_millis(100);

/// The owner keeps it, and says with [`Self::moved`] that something may be different.
pub(crate) struct Looks<T> {
    /// What it was at the last look.
    before: Option<T>,
    told: Option<T>,
    waits: Option<Task<()>>,
}

impl<T> Default for Looks<T> {
    fn default() -> Self {
        Self {
            before: None,
            told: None,
            waits: None,
        }
    }
}

/// How an owner is asked and told. It says with `tell` whether the workspace has taken it.
pub(crate) struct Ways<V: 'static, T> {
    pub slot: fn(&mut V) -> &mut Looks<T>,
    pub now: fn(&V, &Context<V>) -> T,
    pub tell: fn(&mut V, &T, &mut Context<V>) -> bool,
}

impl<V, T> Clone for Ways<V, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V, T> Copy for Ways<V, T> {}

impl<T: PartialEq + 'static> Looks<T> {
    /// Cheap, because this is called with every key and every picture.
    pub fn moved<V: 'static>(owner: &mut V, ways: Ways<V, T>, cx: &mut Context<V>) {
        if (ways.slot)(owner).waits.is_some() {
            return;
        }
        let waits = cx.spawn(async move |owner, cx| {
            loop {
                cx.background_executor().timer(PAUSE).await;
                let rests = owner.update(cx, |owner, cx| Self::rests(owner, ways, cx));
                // The owner is gone, or it has been told.
                if rests.unwrap_or(true) {
                    return;
                }
            }
        });
        (ways.slot)(owner).waits = Some(waits);
    }

    fn rests<V: 'static>(owner: &mut V, ways: Ways<V, T>, cx: &mut Context<V>) -> bool {
        let now = (ways.now)(owner, cx);
        let looks = (ways.slot)(owner);
        if looks.before.as_ref() != Some(&now) {
            looks.before = Some(now);
            return false;
        }
        looks.waits = None;
        if looks.told.as_ref() != Some(&now) {
            let is_taken = (ways.tell)(owner, &now, cx);
            (ways.slot)(owner).told = is_taken.then_some(now);
        }
        true
    }
}
