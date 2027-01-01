//! One Tandem for each data folder: a second start asks the first to come forward, and ends.
//!
//! - `tandem.lock` says whether there is a first one. The system lets go of it when a process ends, however it ends.
//! - `tandem.sock` is where the first one is asked. Whoever gets the lock replaces what a crash has left of it.
//!
//! [`SHOW`] is all that anybody can ask for. Of anything else not more than its length is read, and nobody gets an
//! answer to it. The folder keeps other people out, and a process of another person is sent away in any case.

use crate::data;
use std::{
    borrow::Cow,
    fs::{self, File, OpenOptions, TryLockError},
    future::pending,
    hash::{BuildHasher, RandomState},
    io::{self, ErrorKind},
    os::unix::{
        fs::{OpenOptionsExt, symlink},
        net::SocketAddr,
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    runtime::Handle,
    sync::{Semaphore, mpsc, oneshot},
    task::spawn_blocking,
    time::{sleep, timeout},
};

const LOCK: &str = "tandem.lock";
const SOCKET: &str = "tandem.sock";

/// Both stay as they are in every version, because after an update the old one may still be open.
const SHOW: &[u8; 5] = b"show\n";
const SHOWN: &[u8; 6] = b"shown\n";

/// Longer than an ordinary end takes, see [`crate::end::End::reach`], so a start just after quitting is a first one.
/// Until then nothing is on the screen, so it cannot be much longer either.
const PATIENCE: Duration = Duration::from_secs(3);
/// Between two looks whether the other one answers or has ended.
const AGAIN: Duration = Duration::from_millis(50);
/// The window waits for a disk no longer than this. A start that takes longer does not ask anybody.
const DISK: Duration = Duration::from_millis(300);
/// For the few bytes of somebody who has connected.
const WORD: Duration = Duration::from_secs(1);
/// How many are listened to at once. The others wait in the queue of the system.
const GUESTS: usize = 16;

#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// Go on. Where the folder cannot tell, the lock of `store` still can.
    Nobody,
    /// The first one was asked and has done it, so there is nothing left to do here.
    Shown,
    /// There is a first one, and it does not answer.
    Silent,
}

/// Somebody waits for the window to come forward, and hears through this that it was asked to.
type Ask = oneshot::Sender<()>;

/// Blocks for [`PATIENCE`] at most, and only if there is another one. If there is none, this process is the first one
/// from now on, and what it is asked arrives at the receiver, see [`show`].
pub fn look(on: &Handle, folder: Option<PathBuf>) -> (Found, mpsc::Receiver<Ask>) {
    let (asks, asked) = mpsc::channel(GUESTS);
    let found = match folder {
        Some(folder) => on.block_on(find(folder, asks)),
        None => Found::Nobody,
    };
    (found, asked)
}

/// What `app` takes as `show`: returns when somebody has asked, and the next call lets them know that it was done.
pub fn show(mut asked: mpsc::Receiver<Ask>) -> impl AsyncFnMut() {
    let mut waiting: Vec<Ask> = Vec::new();
    async move || {
        for ask in waiting.drain(..) {
            // Whoever does not wait any more has said so to their person.
            let _ = ask.send(());
        }
        // All at once, so that ten starts do not bring it forward ten times.
        if asked.recv_many(&mut waiting, GUESTS).await == 0 {
            pending().await
        }
        tracing::info!("another start asks for the window");
    }
}

async fn find(folder: PathBuf, asks: mpsc::Sender<Ask>) -> Found {
    // If the disk takes longer than we wait, this still goes on, and the next start finds somebody who listens.
    let looking = spawn_blocking(move || {
        let place = Place::open(folder, asks)?;
        let first = place.take()?;
        io::Result::Ok((!first).then_some(place))
    });
    let place = match timeout(DISK, looking).await {
        Ok(Ok(Ok(Some(place)))) => place,
        Ok(Ok(Ok(None))) => return Found::Nobody,
        Ok(Ok(Err(error))) => return cannot_tell(&error),
        // A panic, and its place is in the log.
        Ok(Err(_)) => return Found::Nobody,
        Err(_) => {
            tracing::info!("the disk is slow, so nobody is asked");
            return Found::Nobody;
        }
    };
    let shown = async {
        // It may not listen yet, or not any more.
        while !place.ask().await.unwrap_or(false) {
            sleep(AGAIN).await;
        }
    };
    let ended = async {
        loop {
            match place.take() {
                Ok(true) => break Found::Nobody,
                Ok(false) => sleep(AGAIN).await,
                Err(error) => break cannot_tell(&error),
            }
        }
    };
    tokio::select! {
        () = shown => Found::Shown,
        found = ended => found,
        () = sleep(PATIENCE) => Found::Silent,
    }
}

/// Such as on a disk that holds no locks or no sockets.
fn cannot_tell(error: &io::Error) -> Found {
    tracing::warn!(kind = ?error.kind(), "nobody can ask for this window");
    Found::Nobody
}

struct Place {
    folder: PathBuf,
    lock: File,
    asks: mpsc::Sender<Ask>,
}

impl Place {
    fn open(folder: PathBuf, asks: mpsc::Sender<Ask>) -> io::Result<Self> {
        data::create(&folder)?;
        let lock = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(folder.join(LOCK))?;
        Ok(Self { folder, lock, asks })
    }

    /// True if this process is the first one. Then it listens from now on.
    fn take(&self) -> io::Result<bool> {
        match self.lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        // Nobody listens there any more, or they would have the lock.
        match fs::remove_file(self.folder.join(SOCKET)) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(Address::of(&self.folder)?.path())?;
        tokio::spawn(listen(listener, self.lock.try_clone()?, self.asks.clone()));
        Ok(true)
    }

    /// True if the first one has asked its window to come forward.
    async fn ask(&self) -> io::Result<bool> {
        let mut first = UnixStream::connect(Address::of(&self.folder)?.path()).await?;
        if !is_same_person(&first)? {
            return Ok(false);
        }
        first.write_all(SHOW).await?;
        let mut answer = [0; SHOWN.len()];
        first.read_exact(&mut answer).await?;
        Ok(answer == *SHOWN)
    }
}

/// Holds the lock as long as it listens, which is until the threads of this process end.
async fn listen(listener: UnixListener, _lock: File, asks: mpsc::Sender<Ask>) {
    let seats = Arc::new(Semaphore::new(GUESTS));
    while let Ok(seat) = seats.clone().acquire_owned().await {
        match listener.accept().await {
            Ok((guest, _)) => {
                let asks = asks.clone();
                tokio::spawn(async move {
                    if let Err(error) = serve(guest, &asks).await {
                        tracing::debug!(kind = ?error.kind(), "somebody left without the window");
                    }
                    drop(seat);
                });
            }
            Err(error) => {
                // Such as no free file handle, and then the next try fails at once as well.
                tracing::warn!(kind = ?error.kind(), "nobody can come in");
                sleep(WORD).await;
            }
        }
    }
}

async fn serve(mut guest: UnixStream, asks: &mpsc::Sender<Ask>) -> io::Result<()> {
    if !is_same_person(&guest)? {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let mut word = [0; SHOW.len()];
    timeout(WORD, guest.read_exact(&mut word)).await??;
    if word != *SHOW {
        return Err(ErrorKind::InvalidData.into());
    }
    let (ask, done) = oneshot::channel();
    if asks.send(ask).await.is_err() || done.await.is_err() {
        // There is no window any more. The other one gets no answer and waits until we are gone.
        return Err(ErrorKind::NotConnected.into());
    }
    guest.write_all(SHOWN).await
}

/// The system says who is at the other end, and nobody can choose that.
fn is_same_person(other: &UnixStream) -> io::Result<bool> {
    let (own, _) = UnixStream::pair()?;
    Ok(other.peer_cred()?.uid() == own.peer_cred()?.uid())
}

/// The way to the socket. The system takes about 100 bytes, and a folder may be deeper than that. Then the way leads
/// through a link in `/tmp`, which is there only as long as this.
struct Address<'a> {
    folder: Cow<'a, Path>,
}

impl<'a> Address<'a> {
    fn of(folder: &'a Path) -> io::Result<Self> {
        if SocketAddr::from_pathname(folder.join(SOCKET)).is_ok() {
            return Ok(Self {
                folder: folder.into(),
            });
        }
        // Not where the environment says, because that can be long too.
        let link = format!("/tmp/tandem-{:016x}", RandomState::new().hash_one(0));
        // Somebody else may have put something there: then this fails, and nothing of theirs is used.
        symlink(fs::canonicalize(folder)?, &link)?;
        Ok(Self {
            folder: PathBuf::from(link).into(),
        })
    }

    fn path(&self) -> PathBuf {
        self.folder.join(SOCKET)
    }
}

impl Drop for Address<'_> {
    fn drop(&mut self) {
        if let Cow::Owned(link) = &self.folder {
            let _ = fs::remove_file(link);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Folder;
    use std::{
        io::{Read, Write},
        iter,
        os::unix::net::{UnixListener as Listener, UnixStream as Guest},
        process::Command,
        sync::Mutex,
        thread,
        time::Instant,
    };
    use tandem_runtime::Workers;

    /// A start of the app, with threads of its own. Dropping it is the end of that process, as far as the folder knows.
    struct Start {
        workers: Workers,
        found: Found,
        asked: Option<mpsc::Receiver<Ask>>,
        took: Duration,
    }

    impl Start {
        fn on(folder: &Path) -> Self {
            let workers = Workers::start().unwrap();
            let started = Instant::now();
            let (found, asked) = look(workers.handle(), Some(folder.to_owned()));
            Self {
                workers,
                found,
                asked: Some(asked),
                took: started.elapsed(),
            }
        }

        /// From now on its window comes forward when somebody asks, and this counts how often.
        fn opens_its_window(&mut self) -> Arc<Mutex<usize>> {
            let count = Arc::new(Mutex::new(0));
            let (on, asked) = (self.workers.handle().clone(), self.asked.take().unwrap());
            thread::spawn({
                let count = count.clone();
                move || {
                    on.block_on(async {
                        let mut show = show(asked);
                        loop {
                            show().await;
                            *count.lock().unwrap() += 1;
                        }
                    })
                }
            });
            count
        }
    }

    #[test]
    fn the_first_one_is_asked_however_often_somebody_starts() {
        let folder = Folder::new("often");
        let mut first = Start::on(&folder);
        assert_eq!(first.found, Found::Nobody);
        let shown = first.opens_its_window();
        for times in 1..=3 {
            let next = Start::on(&folder);
            assert_eq!(next.found, Found::Shown);
            assert!(next.took < PATIENCE / 2, "{:?}", next.took);
            assert_eq!(*shown.lock().unwrap(), times);
        }
    }

    #[test]
    fn of_many_at_the_same_moment_one_goes_on() {
        let folder = Folder::new("many");
        let starts: Vec<_> = thread::scope(|scope| {
            let starts: Vec<_> = iter::repeat_with(|| {
                scope.spawn(|| {
                    let mut start = Start::on(&folder);
                    if start.found == Found::Nobody {
                        start.opens_its_window();
                    }
                    start
                })
            })
            .take(8)
            .collect();
            starts
                .into_iter()
                .map(|start| start.join().unwrap())
                .collect()
        });
        let found = |this: Found| starts.iter().filter(|start| start.found == this).count();
        assert_eq!((found(Found::Nobody), found(Found::Shown)), (1, 7));
    }

    #[test]
    fn one_that_is_still_starting_answers_when_its_window_is_there() {
        let folder = Folder::new("starting");
        let mut first = Start::on(&folder);
        thread::scope(|scope| {
            let second = scope.spawn(|| Start::on(&folder));
            thread::sleep(AGAIN * 10);
            assert!(
                !second.is_finished(),
                "it cannot know that there will be a window"
            );
            first.opens_its_window();
            assert_eq!(second.join().unwrap().found, Found::Shown);
        });
    }

    #[test]
    fn one_that_is_ending_is_followed_by_the_next() {
        let folder = Folder::new("ending");
        let mut first = Start::on(&folder);
        // Its window is gone, and it still has something to finish.
        drop(first.asked.take());
        let second = thread::scope(|scope| {
            let second = scope.spawn(|| Start::on(&folder));
            thread::sleep(AGAIN * 10);
            assert!(!second.is_finished(), "two would have one folder");
            drop(first);
            second.join().unwrap()
        });
        assert_eq!(second.found, Found::Nobody);
        assert_eq!(
            Start::on(&folder).found,
            Found::Silent,
            "the second has the folder now"
        );
    }

    #[test]
    fn one_that_hangs_is_given_up() {
        let folder = Folder::new("hangs");
        let _first = Start::on(&folder);
        let second = Start::on(&folder);
        assert_eq!(second.found, Found::Silent);
        assert!(second.took < PATIENCE * 2, "{:?}", second.took);
    }

    /// The lock went with the process. Its socket stays, and nobody listens there.
    #[test]
    fn what_a_crash_leaves_is_replaced() {
        let folder = Folder::new("crash");
        fs::create_dir(&*folder).unwrap();
        fs::write(folder.join(LOCK), "").unwrap();
        drop(Listener::bind(folder.join(SOCKET)).unwrap());
        let mut first = Start::on(&folder);
        assert_eq!(first.found, Found::Nobody);
        first.opens_its_window();
        assert_eq!(Start::on(&folder).found, Found::Shown);
    }

    #[test]
    fn a_path_that_is_too_long_for_a_socket_works_and_leaves_no_link() {
        let folder = Folder::new("long");
        let deep = folder.join("d".repeat(120)).join("a folder");
        assert!(
            Listener::bind(deep.join(SOCKET)).is_err(),
            "not long enough"
        );
        let mut first = Start::on(&deep);
        assert_eq!(first.found, Found::Nobody);
        first.opens_its_window();
        assert_eq!(Start::on(&deep).found, Found::Shown);

        let links = fs::read_dir("/tmp").unwrap();
        let left = links.filter_map(|entry| fs::read_link(entry.unwrap().path()).ok());
        let real = fs::canonicalize(&deep).unwrap();
        assert!(left.into_iter().all(|to| to != real), "a link is left");
    }

    #[test]
    fn two_folders_are_two_tandems() {
        let (one, other) = (Folder::new("one"), Folder::new("other"));
        let mut first = Start::on(&one);
        let shown = first.opens_its_window();
        assert_eq!(Start::on(&other).found, Found::Nobody);
        assert_eq!(*shown.lock().unwrap(), 0);
    }

    #[test]
    fn nonsense_does_nothing_and_keeps_nobody_out() {
        let folder = Folder::new("nonsense");
        let mut first = Start::on(&folder);
        let shown = first.opens_its_window();
        let connect = || Guest::connect(folder.join(SOCKET)).unwrap();

        let long = b"quit\n".repeat(100_000);
        for nonsense in [
            &b"\n"[..],
            b"SHOW\n",
            b"show",
            b"hide\n",
            b"\0\0\0\0\0",
            &long,
        ] {
            let mut guest = connect();
            // It is refused before it has written everything.
            let _ = guest.write_all(nonsense);
            guest.shutdown(std::net::Shutdown::Write).ok();
            let mut answer = Vec::new();
            let _ = guest.read_to_end(&mut answer);
            assert_eq!(answer, b"", "{:?}", &nonsense[..nonsense.len().min(9)]);
        }
        assert_eq!(*shown.lock().unwrap(), 0);

        // These connect and say nothing, and all seats are theirs for a moment.
        let _silent: Vec<_> = iter::repeat_with(connect).take(GUESTS * 2).collect();
        assert_eq!(Start::on(&folder).found, Found::Shown);
        assert_eq!(*shown.lock().unwrap(), 1);
    }

    /// Opening a pipe to write waits for somebody who reads, as with a disk that has to wake up.
    #[test]
    fn a_slow_disk_holds_up_no_window_and_the_next_start_is_heard() {
        let folder = Folder::new("slow");
        fs::create_dir(&*folder).unwrap();
        let slow = folder.join(LOCK);
        assert!(
            Command::new("mkfifo")
                .arg(&slow)
                .status()
                .unwrap()
                .success()
        );
        let mut first = Start::on(&folder);
        assert_eq!(first.found, Found::Nobody);
        assert!(first.took < DISK * 3, "{:?}", first.took);
        first.opens_its_window();

        let _awake = File::open(&slow).unwrap();
        let waiting = Instant::now();
        while !folder.join(SOCKET).exists() {
            assert!(waiting.elapsed() < PATIENCE, "it does not listen");
            thread::sleep(AGAIN);
        }
        assert_eq!(Start::on(&folder).found, Found::Shown);
    }

    #[test]
    fn where_nothing_can_be_written_it_is_left_to_the_store() {
        let start = Start::on(Path::new("/dev/null/data"));
        assert_eq!(start.found, Found::Nobody);
        let (found, _) = look(start.workers.handle(), None);
        assert_eq!(found, Found::Nobody);
    }
}
