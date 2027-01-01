//! Sources that files of other programs on this computer name.

use crate::{desk::Desk, parts::hidden::written_out};
use gpui_kit::{Context, Entity, Task};
use std::time::Duration;
use tandem_runtime::{FoundSource, IgnoredFile, IgnoredWhy};

use crate::strings::form as text;

/// A home folder on a server that is away can keep a read waiting for minutes.
const PATIENCE: Duration = Duration::from_secs(3);
/// Nobody looks through more in a menu, and each of them is drawn.
const MOST: usize = 200;

/// The start screen and the form look at the same one.
pub struct Found {
    desk: Entity<Desk>,
    /// No more than [`MOST`].
    sources: Vec<FoundSource>,
    /// How many there are.
    count: usize,
    ignored: Vec<IgnoredFile>,
    looking: Option<[Task<()>; 2]>,
    /// Nobody waits for it any more. What comes later is still shown.
    slow: bool,
}

impl Found {
    pub fn new(desk: Entity<Desk>, cx: &mut Context<Self>) -> Self {
        let mut found = Self {
            desk,
            sources: Vec::new(),
            count: 0,
            ignored: Vec::new(),
            looking: None,
            slow: false,
        };
        found.look(cx);
        found
    }

    /// Reads the files again. What was found before stays on the screen until then.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        let answer = self.desk.read(cx).runtime().find_sources();
        let looking = cx.spawn(async move |found, cx| {
            let answer = answer.await;
            // Otherwise the window is gone.
            let _ = found.update(cx, |found, cx| {
                found.count = answer.sources.len();
                found.sources = answer.sources;
                found.sources.truncate(MOST);
                for source in &mut found.sources {
                    source.name = written_out(&source.name);
                }
                found.ignored = answer.ignored;
                found.looking = None;
                cx.notify();
            });
        });
        let patience = cx.background_executor().timer(PATIENCE);
        let waiting = cx.spawn(async move |found, cx| {
            patience.await;
            let _ = found.update(cx, |found, cx| {
                found.slow = true;
                cx.notify();
            });
        });
        self.slow = false;
        self.looking = Some([looking, waiting]);
        cx.notify();
    }

    pub fn sources(&self) -> &[FoundSource] {
        &self.sources
    }

    /// Whether it is worth while to wait for more.
    pub fn is_looking(&self) -> bool {
        self.looking.is_some() && !self.slow
    }

    /// What is said about the files that exist and were not used, and about sources that are not listed.
    pub fn ignored(&self) -> impl Iterator<Item = text::Words> {
        let more = (self.count > MOST).then(|| text::first_of(MOST, self.count));
        let files = self.ignored.iter().map(|file| {
            let path = text::short(&file.path);
            match file.why {
                IgnoredWhy::OthersCanRead => text::others_can_read(&path),
                IgnoredWhy::NotReadable => text::not_readable(&path),
            }
        });
        more.into_iter().chain(files)
    }
}
