//! What a human typed a second ago is there after `kill -9`, and an agent that they revoked is not, in the real store
//! behind the real runtime.
#![cfg(test)]

use std::io::{BufRead, BufReader, Write, stdout};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use tandem_policy::Gate;
use tandem_runtime::{Answers, Ids, Parts, Runtime, Workers, new_token};
use tandem_store::Store;
use tandem_testkit::core::{
    Actor, AgentMode, AgentsState, ClientId, Command as Told, Effect, Environment, NoRun,
    PostgresConfig, Reply, Revision, Secret, Side, SourceChange, SourceConfig, SourceId,
    StorageState, StoreError, StoredWorkspace, Tab, TabId, TlsMode, TokenHash, Within, Workspace,
};
use tandem_testkit::{FakeConnector, Watch};

const FOLDER: &str = "TANDEM_KEPT_TEST";
/// For more than a few kills, such as `TANDEM_KILLS=200`.
const KILLS: &str = "TANDEM_KILLS";
const TYPED: &str = "typed ";
const SECOND: Duration = Duration::from_secs(1);

/// The state after this many keys. All of its parts say how many, so a mixture of two states is not equal to any.
fn after(keys: u32) -> StoredWorkspace {
    let words = (1..=keys).map(|key| format!("{key} "));
    let tab = |id: u32, text: String| Tab {
        id: TabId::new(id.into()),
        source: SourceId::new(1),
        title: Some(format!("tab {id}").into()),
        from_text: None,
        side: Side::Left,
        text: text.as_str().into(),
        revision: Revision::new(keys.into()),
        run: None,
        no_run: NoRun::Restarted,
        opened_by: None,
    };
    // One that grows, and others that come and go. So many that saving takes long enough to be hit by a kill.
    let mut tabs = vec![tab(1, words.collect())];
    tabs.extend((0..40 + keys % 4).map(|more| tab(10 + more, format!("{more} of {keys}"))));
    let mut now = StoredWorkspace {
        tabs: tabs.into_iter().map(Arc::new).collect(),
        ..StoredWorkspace::default()
    };
    now.layout.sidebar.width = Within::new(200 + (keys % 100) as i32);
    now
}

fn keys(stored: &StoredWorkspace) -> u32 {
    let tab = stored.tabs.first();
    tab.map_or(0, |tab| tab.revision.number().try_into().unwrap())
}

/// A number below `limit`, other ones in each run.
fn chance(limit: u64) -> u64 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(0) % limit
}

fn runtime(workers: &Workers, store: Store, ids: Ids) -> (Runtime, Answers) {
    let parts = Parts {
        postgres: Arc::new(FakeConnector::new()),
        store: Arc::new(store),
        ids,
    };
    Runtime::start(workers.handle(), parts)
}

/// Starts as the app does, and goes on where it ended.
#[test]
#[ignore = "started by another test, which kills it"]
fn types_until_it_is_killed() {
    let folder = PathBuf::from(env::var_os(FOLDER).unwrap());
    let store = Store::open(&folder).unwrap();
    let stored = store.stored().unwrap();
    let ids = Ids::open(&folder, &stored).unwrap();
    let workers = Workers::start().unwrap();
    let (mut runtime, _answers) = runtime(&workers, store, ids);
    for key in keys(&stored.workspace) + 1..u32::MAX {
        runtime.carry_out(vec![Effect::SaveWorkspace(after(key).into())]);
        println!("{TYPED}{key}");
        stdout().flush().unwrap();
        // Mostly fast, and now and then a pause in which everything is saved.
        let pause = [0, 1, 20, 20, 20, 20, 20, 20, 50, 150, 700];
        thread::sleep(Duration::from_millis(pause[chance(11) as usize]));
    }
}

/// Hears every key, and when.
struct Typing {
    process: Child,
    heard: Receiver<(Instant, u32)>,
}

impl Typing {
    fn start(folder: &Path) -> Self {
        let mut process = Command::new(env::current_exe().unwrap())
            .args(["--exact", "--ignored", "--nocapture"])
            .arg("types_until_it_is_killed")
            .env(FOLDER, folder)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        let (tell, heard) = channel();
        thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Some((_, key)) = line.split_once(TYPED) {
                    let _ = tell.send((Instant::now(), key.parse().unwrap()));
                }
            }
        });
        Self { process, heard }
    }

    /// With `SIGKILL`. Returns when that was, and every key that was typed.
    fn kill(mut self) -> (Instant, Vec<(Instant, u32)>) {
        self.process.kill().unwrap();
        let killed = Instant::now();
        self.process.wait().unwrap();
        (killed, self.heard.iter().collect())
    }
}

/// Returns what was kept, and the age of the oldest key that was lost.
///
/// A save takes only a moment, so a kill at any time hardly ever meets one. `aimed` waits for the first one.
fn kill_once(folder: &Path, known: u32, aimed: bool) -> (u32, Duration) {
    let typing = Typing::start(folder);
    let mut first = None;
    if aimed {
        first = Some(typing.heard.recv().unwrap());
        thread::sleep(Duration::from_millis(500) + Duration::from_micros(chance(30_000)));
    } else {
        thread::sleep(Duration::from_millis(chance(3_000)));
    }
    let (killed, mut typed) = typing.kill();
    typed.extend(first);

    // `Store::open` refuses whatever is damaged.
    let store = Store::open(folder).unwrap();
    let stored = store.stored().unwrap().workspace;
    let kept = keys(&stored);
    assert!(stored == after(kept) || kept == 0, "a mixture of states");
    assert!(kept >= known, "older than after the kill before");
    let lost = typed.iter().filter(|(_, key)| *key > kept);
    let oldest = lost.map(|(at, _)| killed.saturating_duration_since(*at));
    (kept, oldest.max().unwrap_or_default())
}

#[test]
fn text_that_is_a_second_old_survives_a_kill_at_any_moment() {
    let kills = env::var(KILLS).map_or(24, |kills| kills.parse().unwrap());
    // Several folders at once, because most of the time each of them waits.
    let folders = 4;
    let oldest = thread::scope(|scope| {
        let runs: Vec<_> = (0..folders)
            .map(|number| {
                scope.spawn(move || {
                    let name = format!("tandem-kept-{}-{number}", process::id());
                    let folder = env::temp_dir().join(name);
                    let (mut kept, mut oldest) = (0, Duration::ZERO);
                    for kill in 0..kills / folders {
                        let (now, lost) = kill_once(&folder, kept, kill % 2 == 0);
                        assert!(lost < SECOND, "a key was lost after {lost:?}");
                        (kept, oldest) = (now, oldest.max(lost));
                    }
                    assert!(kept > 0, "nothing was ever saved");
                    fs::remove_dir_all(&folder).unwrap();
                    oldest
                })
            })
            .collect();
        let runs = runs.into_iter().map(|run| run.join().unwrap());
        runs.max().unwrap()
    });
    println!("{kills} kills, and no key was lost that was older than {oldest:?}");
}

/// On a disk that only the child sees, and which is gone with it. Needs no administrator.
#[cfg(target_os = "linux")]
#[test]
fn a_disk_in_trouble_is_told_and_so_is_its_end_and_nothing_is_lost() {
    let folder = env::temp_dir().join(format!("tandem-kept-{}-disk", process::id()));
    fs::create_dir(&folder).unwrap();
    let mount = format!("mount -t tmpfs -o size=1m,mode=700 tmpfs \"${FOLDER}\"");
    let child = Command::new("unshare")
        .args(["--map-root-user", "--mount", "sh", "-ec"])
        .arg(format!(
            "{mount}\nexec \"$0\" --exact --ignored --nocapture \"$1\""
        ))
        .arg(env::current_exe().unwrap())
        .arg("works_on_a_disk_in_trouble")
        .env(FOLDER, &folder)
        .status()
        .unwrap();
    fs::remove_dir(&folder).unwrap();
    assert!(child.success());
}

#[test]
#[ignore = "started by another test, on a disk of 1 MB"]
fn works_on_a_disk_in_trouble() {
    let disk = PathBuf::from(env::var_os(FOLDER).unwrap());
    let data = disk.join("data");
    let remount = |how: &str| {
        let mut mount = Command::new("mount");
        mount.args(["-o", &format!("remount,{how}")]).arg(&disk);
        assert!(mount.status().unwrap().success());
    };
    drop(Store::open(&data).unwrap());
    remount("ro");

    let store = Store::open_leniently(&data).unwrap();
    let workers = Workers::start().unwrap();
    let (mut runtime, mut answers) = runtime(&workers, store, Ids::unsaved());
    let mut told = || {
        let start = Instant::now();
        loop {
            match answers.try_next().map(|envelope| envelope.command) {
                Some(Told::StorageChanged(state)) => return (state, start.elapsed()),
                Some(other) => panic!("{other:?}"),
                None => thread::sleep(Duration::from_millis(5)),
            }
            assert!(start.elapsed() < 20 * SECOND, "nothing was told");
        }
    };
    // Before the first key.
    let not_writable = StorageState::NotSaved(StoreError::NotWritable);
    assert_eq!(told().0, not_writable);
    runtime.carry_out(vec![Effect::SaveWorkspace(after(1).into())]);
    remount("rw");
    // By itself, without another key.
    let (state, took) = told();
    assert_eq!(state, StorageState::Works);
    assert!(took < 7 * SECOND, "{took:?}");

    for round in 1..=2 {
        let filler = disk.join("filler");
        let mut file = fs::File::create(&filler).unwrap();
        while file.write_all(&[0; 4096]).is_ok() {}
        let typed = after(round * 10_000);
        runtime.carry_out(vec![Effect::SaveWorkspace(typed.into())]);
        assert_eq!(told().0, StorageState::NotSaved(StoreError::DiskFull));
        drop(file);
        fs::remove_file(&filler).unwrap();
        // Now the human does not want to wait.
        drop(runtime.save_again());
        let (state, took) = told();
        assert_eq!(state, StorageState::Works);
        assert!(took < 3 * SECOND, "{took:?}");
    }
    runtime.carry_out(vec![Effect::SaveWorkspace(after(20_001).into())]);
    workers.finish(&runtime.closer());
    let store = Store::open(&data).unwrap();
    assert!(store.stored().unwrap().workspace == after(20_001));
}

/// The interface hands over a state after each key, and may not notice what that costs the disk.
#[test]
fn a_key_does_not_wait_for_a_large_tab_that_is_being_saved() {
    let folder = env::temp_dir().join(format!("tandem-kept-{}-large", process::id()));
    let store = Store::open(&folder).unwrap();
    let workers = Workers::start().unwrap();
    let (mut runtime, _answers) = runtime(&workers, store, Ids::unsaved());
    let text = "SELECT 'a line of a query that is as long as others';\n".repeat(100_000);
    let mut tab = Tab::clone(&after(1).tabs[0]);
    tab.text = text.as_str().into();
    let mut took: Vec<Duration> = (0..200)
        .map(|_| {
            tab.revision = tab.revision.next();
            let mut now = after(0);
            now.tabs = vec![tab.clone().into()];
            thread::sleep(Duration::from_millis(10));
            let watch = Watch::start();
            runtime.carry_out(vec![Effect::SaveWorkspace(now.into())]);
            watch.elapsed()
        })
        .collect();
    workers.finish(&runtime.closer());
    took.sort();
    let (middle, longest) = (took[100], took[199]);
    println!("a key with 5 MB: {middle:?}, at most {longest:?}");
    // Not the longest one, because this machine has other work too.
    assert!(middle < Duration::from_millis(1), "{middle:?}");
    let stored = Store::open(&folder).unwrap().stored().unwrap();
    assert!(stored.workspace.tabs == [Arc::new(tab)]);
    fs::remove_dir_all(&folder).unwrap();
}

/// A start of the app without its window: it applies commands, hands on what comes of them, and lets agents see it.
struct App {
    workspace: Workspace,
    runtime: Runtime,
    answers: Answers,
    ids: Ids,
    workers: Workers,
}

impl App {
    fn start(folder: &Path) -> Self {
        let store = Store::open(folder).unwrap();
        let stored = store.stored().unwrap();
        let ids = Ids::open(folder, &stored).unwrap();
        let workers = Workers::start().unwrap();
        let (runtime, answers) = runtime(&workers, store, ids.clone());
        let workspace = Workspace::new(stored);
        runtime.publish(workspace.snapshot());
        Self {
            workspace,
            runtime,
            answers,
            ids,
            workers,
        }
    }

    fn press(&mut self, command: Told) -> Reply {
        let envelope = self.ids.envelope(Actor::Human, command);
        let applied = self.workspace.apply(envelope, &Gate).unwrap();
        self.runtime.carry_out(applied.effects);
        self.runtime.publish(self.workspace.snapshot());
        applied.reply
    }

    /// Also the source of a policy has to be there before the policy can be.
    fn listen_until_the_source_is_saved(&mut self) {
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < 20 * SECOND, "the source was not saved");
            let Some(envelope) = self.answers.try_next() else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            let change = SourceChange::Saved(true);
            let is_it = matches!(&envelope.command, Told::SourceChanged { change: its, .. } if *its == change);
            let applied = self.workspace.apply(envelope, &Gate).unwrap();
            self.runtime.carry_out(applied.effects);
            if is_it {
                return;
            }
        }
    }

    fn who_has(&self, token: &Secret) -> Option<ClientId> {
        let visitor = self.runtime.agent_view().identify(token).ok()?;
        Some(visitor.client())
    }

    /// Saves what is not saved yet.
    fn end(self) {
        self.workers.finish(&self.runtime.closer());
    }
}

fn all_files(folder: &Path) -> Vec<u8> {
    let files = fs::read_dir(folder).unwrap();
    let files = files
        .map(|file| file.unwrap().path())
        .filter(|file| file.is_file());
    files.flat_map(|file| fs::read(file).unwrap()).collect()
}

fn has(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|one| one == part)
}

#[test]
fn an_agent_is_known_after_a_restart_by_a_token_that_no_file_has_until_it_is_revoked() {
    let folder = env::temp_dir().join(format!("tandem-kept-{}-agents", process::id()));
    let mut app = App::start(&folder);
    assert_eq!(app.workspace.agents_state(), AgentsState::Allowed);
    let add = Told::AddSource {
        name: "orders".into(),
        environment: Environment::Staging,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "db.example.com".to_owned(),
            port: 5432,
            database: "shop".to_owned(),
            role: "reader".to_owned(),
            schema: None,
            tls: TlsMode::Off,
            authority: None,
            instance: None,
        }),
        password: None,
        group: None,
    };
    let Reply::SourceAdded(source) = app.press(add) else {
        panic!("a source gets a number")
    };
    app.listen_until_the_source_is_saved();
    let connect = |app: &mut App| -> (ClientId, Secret, TokenHash) {
        let (token, hash) = new_token().unwrap();
        let name = "an agent".into();
        match app.press(Told::AddClient { name, token: hash }) {
            Reply::ClientAdded(client) => (client, token, hash),
            other => panic!("{other:?}"),
        }
    };
    let (revoked, old, old_hash) = connect(&mut app);
    let (stays, token, hash) = connect(&mut app);
    let (mode, for_production) = (AgentMode::Draft, false);
    app.press(Told::SetAgentMode {
        source,
        mode,
        for_production,
    });
    app.end();

    let mut app = App::start(&folder);
    assert_eq!(app.who_has(&old), Some(revoked));
    assert_eq!(app.who_has(&token), Some(stays));
    assert_eq!(app.workspace.agent_mode(source), AgentMode::Draft);

    app.press(Told::ClientRevoked { client: revoked });
    assert_eq!(app.who_has(&old), None, "it was revoked a moment ago");
    app.end();
    let app = App::start(&folder);
    assert_eq!(app.who_has(&old), None);
    assert_eq!(app.who_has(&token), Some(stays));
    app.end();

    let files = all_files(&folder);
    assert!(has(&files, hash.bytes()), "the search finds what is there");
    assert!(!has(&files, old_hash.bytes()));
    for secret in [&token, &old] {
        // Without the part that every token has in front.
        let digits = &secret.expose().as_bytes()[4..];
        assert!(!has(&files, digits));
    }
    fs::remove_dir_all(&folder).unwrap();
}
