//! The log: `tandem.log` in the data folder, or the terminal if there is no such folder.
//!
//! A thread of its own opens and writes it, so a slow disk never holds up the interface. Only the crates named in
//! [`KEPT`] get in, and the path of the home folder is a `~`.
//!
//! `TANDEM_LOG=trace` makes our own crates say more, and no other.

use crate::{data::without_home, say};
use std::{
    env,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};
use tracing::{Subscriber, level_filters::LevelFilter};
use tracing_subscriber::{
    filter::Targets, fmt::MakeWriter, layer::SubscriberExt, util::SubscriberInitExt,
};

/// By name and not only by level, because other crates log what they work on: `tokio-postgres` writes statements with
/// their values, and the kit's Markdown and HTML view writes the text it cannot show. A crate that is missing here is
/// silent, and a part of a crate overrides the crate.
const KEPT: [(&str, LevelFilter); 6] = [
    (OURS, LevelFilter::INFO),
    ("gpui", LevelFilter::WARN),
    ("gpui_base::text", LevelFilter::OFF),
    // They write the address of a link that somebody drags over the window, and it can have a password in it.
    (
        "gpui_platform_linux::linux::wayland::client",
        LevelFilter::OFF,
    ),
    ("gpui_platform_linux::linux::x11::client", LevelFilter::OFF),
    ("wgpu", LevelFilter::WARN),
];
const OURS: &str = "tandem";
/// How much our own crates say: `info` if nothing else is asked for, `debug` or `trace`.
const LEVEL: &str = "TANDEM_LOG";

/// Lines that may wait for the disk. If it is slower than that, lines are lost and counted.
const WAITING: usize = 1024;
/// On quitting, the disk gets this long for what is still waiting.
const LAST_LINES: Duration = Duration::from_millis(500);
/// At the next start, a file above this size becomes `tandem.log.1` and replaces the one before.
const LARGE: u64 = 5 * 1024 * 1024;

enum Entry {
    Line(Vec<u8>),
    Finish(SyncSender<()>),
}

/// Starts the log for the whole program, without waiting for the disk. Without the folder it goes to the terminal and
/// says why.
pub fn start(folder: Option<PathBuf>) -> Log {
    let log = Log::new(move || {
        let folder = folder.ok_or_else(|| io::Error::other("there is no data folder"));
        match folder.and_then(|folder| open(&folder)) {
            Ok(file) => Box::new(file),
            Err(problem) => {
                let mut terminal = io::stderr();
                let _ = writeln!(terminal, "Tandem has no log file: {problem}");
                Box::new(terminal)
            }
        }
    });
    let level = env::var(LEVEL).ok();
    let level = level.and_then(|level| level.parse().ok());
    // Fails only if something else in this program has started a log already, and then that one is in use.
    let _ = subscriber(log.clone(), kept(level.unwrap_or(LevelFilter::INFO))).try_init();
    log
}

fn subscriber(log: Log, kept: Targets) -> impl Subscriber + Send + Sync {
    let lines = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(log);
    tracing_subscriber::registry().with(kept).with(lines)
}

fn kept(ours: LevelFilter) -> Targets {
    Targets::new().with_targets(KEPT).with_target(OURS, ours)
}

/// `store` closes the folder to others if it was there before. The file is private in any case.
fn open(folder: &Path) -> io::Result<File> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let path = folder.join("tandem.log");
    if fs::metadata(&path).is_ok_and(|file| file.len() > LARGE) {
        fs::rename(&path, folder.join("tandem.log.1"))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
}

/// The way to the thread that writes.
#[derive(Clone)]
pub struct Log {
    entries: SyncSender<Entry>,
    lost: Arc<AtomicUsize>,
}

impl Log {
    fn new(open: impl FnOnce() -> Box<dyn Write + Send> + Send + 'static) -> Self {
        let (entries, waiting) = sync_channel(WAITING);
        let lost = Arc::new(AtomicUsize::new(0));
        let log = Self {
            entries,
            lost: lost.clone(),
        };
        // Without the thread every line counts as lost. The app is worth more than its log.
        let _ = thread::Builder::new()
            .name("log".into())
            .spawn(move || write(&waiting, &lost, open()));
        log
    }

    /// Waits until the lines so far are on the disk, but not forever.
    pub fn finish(&self) {
        let end = Instant::now() + LAST_LINES;
        let (done, finished) = sync_channel(1);
        let mut entry = Entry::Finish(done);
        while let Err(TrySendError::Full(back)) = self.entries.try_send(entry) {
            if Instant::now() > end {
                break;
            }
            entry = back;
            thread::sleep(Duration::from_millis(5));
        }
        let left = end.saturating_duration_since(Instant::now());
        if finished.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
            say("The last lines of the log could not be written in time.");
        }
    }
}

impl Write for Log {
    /// Never waits. `tracing-subscriber` hands over one whole line at a time.
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        if self.entries.try_send(Entry::Line(line.to_vec())).is_err() {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Log {
    type Writer = Self;

    fn make_writer(&self) -> Self {
        self.clone()
    }
}

/// A full disk ends neither the thread nor the app: later lines may fit again.
fn write(waiting: &Receiver<Entry>, lost: &AtomicUsize, mut out: Box<dyn Write + Send>) {
    for entry in waiting {
        let lost = lost.swap(0, Ordering::Relaxed);
        if lost > 0 {
            let _ = writeln!(out, "{lost} lines are missing here, the disk was too slow");
        }
        match entry {
            Entry::Line(line) => {
                let _ = out.write_all(&without_home(&line));
            }
            Entry::Finish(done) => {
                let _ = out.flush();
                let _ = done.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::PermissionsExt,
        process::Command,
        sync::{Mutex, MutexGuard},
    };
    use tandem_connector_postgres::{PostgresConnector, sources::Places};
    use tandem_testkit::{
        Database,
        connector_api::{Connector, Secret, SourceConfig},
    };

    /// A disk that can be held up.
    #[derive(Clone, Default)]
    struct Disk(Arc<Mutex<Vec<u8>>>);

    impl Disk {
        fn hold(&self) -> MutexGuard<'_, Vec<u8>> {
            self.0.lock().unwrap()
        }

        fn log(&self) -> Log {
            let disk = self.clone();
            Log::new(move || Box::new(disk))
        }

        fn text(&self) -> String {
            String::from_utf8(self.hold().clone()).unwrap()
        }
    }

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.hold().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_disk_that_hangs_holds_up_nobody_and_the_gap_is_written_down() {
        let disk = Disk::default();
        let log = disk.log();
        let started = Instant::now();
        tracing::subscriber::with_default(subscriber(log.clone(), kept(LevelFilter::INFO)), || {
            let hanging = disk.hold();
            for line in 0..WAITING * 2 {
                tracing::info!(line);
            }
            log.finish();
            assert!(
                started.elapsed() < LAST_LINES * 2,
                "{:?}",
                started.elapsed()
            );
            drop(hanging);

            log.finish();
            tracing::info!("the disk is back");
            log.finish();
        });
        let text = disk.text();
        assert!(text.contains("lines are missing here"), "{text}");
        assert!(text.contains("the disk is back"));
    }

    #[test]
    fn what_other_crates_say_about_data_stays_out() {
        let disk = Disk::default();
        let log = disk.log();
        tracing::subscriber::with_default(subscriber(log.clone(), kept(LevelFilter::INFO)), || {
            tracing::debug!(target: "tokio_postgres::query", "executing select MARKER");
            tracing::error!(target: "tokio_postgres::connection", "MARKER");
            tracing::error!(target: "a_crate_nobody_has_thought_about", "MARKER");
            tracing::warn!(target: "gpui_base::text::format::markdown", "unsupported: MARKER");
            tracing::error!(target: "gpui_platform_linux::linux::x11::client", "a link: MARKER");
            tracing::error!(target: "gpui_platform_linux::linux::wayland::client", "a link: MARKER");
            tracing::debug!(target: "tandem_runtime::run", "MARKER");
            tracing::warn!(target: "gpui::window", "slow frame");
            tracing::info!(target: "tandem_runtime::run", run = 7, "finished");
        });
        log.finish();
        let text = disk.text();
        assert!(!text.contains("MARKER"), "{text}");
        assert!(
            text.contains("slow frame") && text.contains("finished run=7"),
            "{text}"
        );
    }

    #[test]
    fn the_file_is_private_and_does_not_grow_without_end() {
        let folder = std::env::temp_dir().join(format!("tandem-log-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let file = open(&folder).unwrap();
        file.set_len(LARGE + 1).unwrap();
        let mode = file.metadata().unwrap().permissions().mode();
        let next = open(&folder).unwrap().metadata().unwrap().len();
        let kept = fs::metadata(folder.join("tandem.log.1")).unwrap().len();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((mode & 0o777, next, kept), (0o600, 0, LARGE + 1));
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_an_error_and_not_a_silent_log() {
        // Nobody can create a folder below this, root neither.
        assert!(open(Path::new("/dev/null/data")).is_err());
    }

    const MARKER: &str = "tandem_marker";
    const LET_IN: &str = "TANDEM_TEST_LET_IN";

    /// At the most talkative level, with a real server. Everything of this process is in its output, also what is
    /// printed past the log.
    #[test]
    fn nothing_of_what_servers_are_told_is_in_the_log_unless_a_crate_is_let_in() {
        let output = |let_in: &str| {
            let child = Command::new(env::current_exe().unwrap())
                .args(["--ignored", "--exact", "--nocapture"])
                .arg("log::tests::talk_to_a_server")
                .env(LET_IN, let_in)
                .output()
                .unwrap();
            let said = [child.stdout, child.stderr].concat();
            let said = String::from_utf8(said).unwrap();
            assert!(child.status.success(), "{said}");
            // Otherwise this process logs nowhere, and nothing is proven.
            assert!(said.contains("not connected"), "{said}");
            said
        };
        let said = output("");
        assert!(!said.contains(MARKER), "{said}");
        // A crate that somebody lets in by mistake is noticed by the line above.
        assert!(output("tokio_postgres").contains(MARKER));
    }

    #[tokio::test]
    #[ignore = "started by nothing_of_what_servers_are_told_is_in_the_log_unless_a_crate_is_let_in"]
    async fn talk_to_a_server() {
        let log = Log::new(|| Box::new(io::stderr()));
        let filter = match env::var(LET_IN).unwrap() {
            none if none.is_empty() => kept(LevelFilter::TRACE),
            name => kept(LevelFilter::TRACE).with_target(name, LevelFilter::TRACE),
        };
        subscriber(log.clone(), filter).try_init().unwrap();

        let database = Database::on(18).await;
        database.execute(&format!("SELECT '{MARKER}'")).await;
        let postgres = PostgresConnector::new(Places::of_this_machine());
        let password = Some(Secret::new(MARKER));
        let SourceConfig::Postgres(mut config) = database.login().config;
        config.schema = Some(MARKER.into());
        let to = SourceConfig::Postgres(config.clone());
        postgres.connect(&to, password.as_ref()).await.unwrap();
        for wrong in [&mut config.database, &mut config.role, &mut config.host] {
            *wrong = MARKER.into();
        }
        let to = SourceConfig::Postgres(config);
        assert!(postgres.connect(&to, password.as_ref()).await.is_err());
        log.finish();
    }
}
