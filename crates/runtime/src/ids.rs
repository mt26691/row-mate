use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tandem_core::{Actor, Command, CommandId, Envelope, Source};

/// Counts the starts of the program in this data folder.
const FILE: &str = "starts";

/// Every start has 2³² numbers for itself. That is one for every key press and every report for years.
const BITS_PER_START: u32 = 32;

/// Gives every command a number that no other has in the same data folder, and the time of now.
///
/// Everyone who sends commands needs a clone of the same one: the interface, the runtime, and later the agents. Any
/// thread may use it, and it never waits.
///
/// No clock is involved, because a clock can be set back. Instead a file counts the starts, and it is on the disk before
/// the first number is given out.
#[derive(Clone, Debug)]
pub struct Ids(Arc<AtomicU64>);

impl Ids {
    /// Reads and writes the disk. Call it once, while this process holds the data folder.
    ///
    /// `stored` are all sources of this folder. They show that the folder is not new if its count is missing, for
    /// example because someone copied only the database.
    pub fn open(folder: &Path, stored: &[Source]) -> io::Result<Self> {
        let counted = match fs::read_to_string(folder.join(FILE)) {
            Ok(text) => text.trim().parse().ok(),
            Err(error) if error.kind() == ErrorKind::NotFound && stored.is_empty() => Some(0),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) if error.kind() == ErrorKind::InvalidData => None,
            Err(error) => return Err(error),
        };
        let before = counted.unwrap_or_else(more_than_anyone_counted);
        let highest = stored.iter().map(|source| source.id.number()).max();
        let highest = (highest.unwrap_or(0) >> BITS_PER_START) as u32;
        let start = before
            .max(highest)
            .checked_add(1)
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "too many starts"))?;
        write(folder, start)?;
        Ok(Self::of_start(start))
    }

    /// For a session that stores nothing, because there is no data folder or it cannot be written, and for tests.
    pub fn unsaved() -> Self {
        Self::of_start(more_than_anyone_counted())
    }

    fn of_start(start: u32) -> Self {
        Self(Arc::new(AtomicU64::new(u64::from(start) << BITS_PER_START)))
    }

    pub fn next(&self) -> CommandId {
        CommandId::new(self.0.fetch_add(1, Ordering::Relaxed))
    }

    pub fn envelope(&self, actor: Actor, command: Command) -> Envelope {
        Envelope::new(self.next(), actor, SystemTime::now().into(), command)
    }
}

/// The seconds since 1970. Nobody starts a program that often.
fn more_than_anyone_counted() -> u32 {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH);
    seconds.map_or(1 << 31, |time| {
        time.as_secs().try_into().unwrap_or(u32::MAX - 1)
    })
}

/// Either the old number or the new one is there afterwards, also if the power goes off in between.
fn write(folder: &Path, start: u32) -> io::Result<()> {
    let new = folder.join(format!("{FILE}.new"));
    let mut file = File::create(&new)?;
    writeln!(file, "{start}")?;
    file.sync_all()?;
    fs::rename(new, folder.join(FILE))?;
    File::open(folder)?.sync_all()
}
