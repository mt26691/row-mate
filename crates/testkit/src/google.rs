use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::io::{BufRead, BufReader};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tandem_core::CloudService;

/// Scripts of this crate. `gcloud.py` says at its top how a test uses them.
const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/google");

/// A `gcloud` for one test, with accounts, projects and databases that do not exist, and a record of each call.
pub struct FakeGoogle {
    folder: PathBuf,
    api: Option<Child>,
    editing: Mutex<()>,
}

/// What goes wrong with a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GoogleCase {
    /// Until somebody switches it on, which nobody should.
    ApiOff,
    NoPermission,
    UnknownProject,
    /// `invalid_grant`.
    LoginExpired,
    /// The company wants its people to sign in again every few hours.
    LoginAgain,
    /// The API does not take the token.
    LoginRefused,
    TooManyRequests,
    Unavailable,
    /// Somebody in between answers, with a page that has the words of Google in it.
    Page,
    /// The token is there, and then nobody answers.
    NoNetwork,
    /// Nobody answers already when gcloud wants a token. Its words are those of a login that has expired.
    NoNetworkForLogin,
    /// The API takes the call and says nothing. The real gcloud gives up after 25 minutes, this one at once.
    SilentServer,
    /// Half an answer, and exit code 0.
    BrokenJson,
    NeverAnswers,
    /// Like `NeverAnswers`, and it has a child that goes on when only the parent is ended.
    LeavesAChild,
}

/// What the program had as its input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GoogleInput {
    /// `/dev/null`.
    Nothing,
    Closed,
    Pipe,
    File,
    Terminal,
}

pub struct GoogleCall {
    pub arguments: Vec<String>,
    /// As it arrived, also with the real gcloud.
    pub environment: BTreeMap<String, String>,
    pub input: GoogleInput,
    /// What it took from its input. Never known for the real gcloud.
    pub read: String,
    pub started: SystemTime,
    /// `None` while it runs, if somebody ended it, and always for the real gcloud.
    pub ended: Option<SystemTime>,
    pub exit_code: Option<i32>,
}

impl GoogleCase {
    /// Only a program that is made for it does this, whatever it was asked.
    fn is_of_the_program(self) -> bool {
        matches!(
            self,
            Self::BrokenJson | Self::NeverAnswers | Self::LeavesAChild
        )
    }
}

/// Written by `gcloud.py` when it starts and when it ends.
#[derive(Deserialize)]
struct Start {
    arguments: Vec<String>,
    environment: BTreeMap<String, String>,
    input: GoogleInput,
    started: f64,
}

#[derive(Default, Deserialize)]
struct End {
    code: Option<i32>,
    read: String,
    fault: Option<String>,
    ended: Option<f64>,
}

impl GoogleCall {
    fn read(start: &Path) -> Self {
        let end = start.with_extension("end");
        let end: End = if end.exists() {
            from_file(&end)
        } else {
            End::default()
        };
        let start: Start = from_file(start);
        if let Some(fault) = end.fault {
            panic!("{fault}. It was called with {:?}", start.arguments);
        }
        let time = |seconds| UNIX_EPOCH + Duration::from_secs_f64(seconds);
        Self {
            arguments: start.arguments,
            environment: start.environment,
            input: start.input,
            read: end.read,
            started: time(start.started),
            ended: end.ended.map(time),
            exit_code: end.code,
        }
    }

    /// Without options: `sql instances list`.
    pub fn command(&self) -> String {
        let words = self.arguments.iter().filter(|word| !word.starts_with('-'));
        words.cloned().collect::<Vec<_>>().join(" ")
    }

    /// The value in `--project=shop-prod`.
    pub fn option(&self, name: &str) -> Option<&str> {
        let mut values = self.arguments.iter().filter_map(|argument| {
            argument
                .strip_prefix("--")?
                .strip_prefix(name)?
                .strip_prefix('=')
        });
        values.next()
    }
}

/// Without the environment: that of a developer does not belong into the output of a test.
impl std::fmt::Debug for GoogleCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleCall")
            .field("arguments", &self.arguments)
            .field("input", &self.input)
            .field("read", &self.read)
            .field("exit_code", &self.exit_code)
            .finish_non_exhaustive()
    }
}

impl FakeGoogle {
    #[expect(
        clippy::new_without_default,
        reason = "it makes a folder and starts a program"
    )]
    pub fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("tandem-google-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        // What a test with the same process id left behind when somebody ended it.
        let _ = fs::remove_dir_all(&folder);
        for part in ["", "bin", "calls"] {
            // Only for this user, because the environment of each call is written here.
            let created = fs::DirBuilder::new().mode(0o700).create(folder.join(part));
            created.expect("a folder for the fake gcloud");
        }
        // By another process. If this one held the file open for writing while another test starts a program, that program
        // would hold it too, and for a moment nobody could start the fake: "text file busy".
        let mut copy = Command::new("cp");
        for script in ["gcloud.py", "world.py"] {
            copy.arg(Path::new(SCRIPTS).join(script));
        }
        let copied = copy.arg(folder.join("bin")).status().expect("cp");
        assert!(copied.success(), "the scripts in {SCRIPTS} are missing");
        fs::rename(folder.join("bin/gcloud.py"), folder.join("bin/gcloud")).expect("gcloud");
        fs::write(
            folder.join("world.json"),
            include_str!("../google/world.json"),
        )
        .expect("world.json");
        Self {
            folder,
            api: None,
            editing: Mutex::default(),
        }
    }

    /// The real gcloud, in front of a stand-in for Google's API that tells the same as the fake. It has an invented login in
    /// a configuration of its own, and does not start if one of its endpoints is not on this machine.
    pub fn with_real_gcloud(program: &Path) -> Self {
        let mut google = Self::new();
        let mut api = Command::new("python3")
            .arg(Path::new(SCRIPTS).join("api.py"))
            .arg(&google.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 for the stand-in of Google's API");
        let mut port = String::new();
        let output = api.stdout.take().expect("it is a pipe");
        google.api = Some(api);
        BufReader::new(output)
            .read_line(&mut port)
            .expect("the port");
        let port: u16 = port.trim().parse().expect("the port of the stand-in");
        let here = format!("http://127.0.0.1:{port}/");
        let of_api = "CLOUDSDK_API_ENDPOINT_OVERRIDES";
        let real = json!({ "program": program, "endpoints": {
            "CLOUDSDK_AUTH_TOKEN_HOST": format!("{here}token/"),
            format!("{of_api}_ALLOYDB"): here,
            format!("{of_api}_SQL"): here,
            format!("{of_api}_CLOUDRESOURCEMANAGER"): here,
            format!("{of_api}_SERVICEUSAGE"): here,
            format!("{of_api}_IAMCREDENTIALS"): here,
        }});
        fs::write(google.folder.join("real.json"), real.to_string()).expect("real.json");
        google
    }

    /// To be started like any other gcloud. Its folder holds nothing else that can be started.
    pub fn program(&self) -> PathBuf {
        self.folder.join("bin/gcloud")
    }

    /// From now on, for each command that starts with these words. Without words it is for all that ask Google.
    pub fn play(&self, command: &str, case: GoogleCase) {
        self.play_if(Value::Null, command, case);
    }

    /// The same, for one project only.
    pub fn play_in(&self, project: &str, command: &str, case: GoogleCase) {
        self.play_if(project.into(), command, case);
    }

    fn play_if(&self, project: Value, command: &str, case: GoogleCase) {
        let local = ["auth", "config", "version", "--version"];
        let is_local = local.iter().any(|word| command.starts_with(word));
        let groups = ["", "projects", "alloydb", "sql"];
        let known = groups.contains(&command.split(' ').next().unwrap_or_default());
        let projects_for_one = !project.is_null() && command.starts_with("projects");
        assert!(
            known || is_local,
            "the fake gcloud has no command that starts with `{command}`"
        );
        assert!(
            !is_local || case.is_of_the_program(),
            "`{command}` asks nobody, so {case:?} cannot happen to it"
        );
        assert!(
            !projects_for_one,
            "the list of projects is for none of them"
        );
        assert!(
            self.api.is_none() || !case.is_of_the_program(),
            "the real gcloud cannot be made to play {case:?}"
        );
        self.change(|world| {
            let cases = world["cases"].as_array_mut().expect("a list");
            cases.push(json!({ "command": command, "project": project, "name": case }));
        });
    }

    /// Ends every case, but not what was changed.
    pub fn works_again(&self) {
        self.change(|world| world["cases"] = json!([]));
    }

    /// A region that says nothing when somebody asks for a list.
    pub fn silence(&self, service: CloudService, region: &str) {
        let service = service_name(service);
        self.change(|world| {
            let silent = world["silent"][service].as_array_mut();
            silent.expect("a list").push(region.into());
        });
    }

    /// Projects without a database, after the others: `many-0000` and so on.
    pub fn add_projects(&self, count: usize) {
        self.change(|world| {
            for number in 0..count {
                let name = json!({ "name": format!("Project {number}") });
                world["projects"][format!("many-{number:04}")] = name;
            }
        });
    }

    /// Changes what exists. `world.json` shows how it looks.
    pub fn change(&self, change: impl FnOnce(&mut Value)) {
        let _editing = self.editing.lock().unwrap_or_else(PoisonError::into_inner);
        let path = self.folder.join("world.json");
        let text = fs::read_to_string(&path).expect("world.json");
        let mut world = serde_json::from_str(&text).expect("world.json");
        change(&mut world);
        // Whole or not at all, because a gcloud may be reading it.
        let new = self.folder.join("world.json.new");
        fs::write(&new, world.to_string()).expect("world.json");
        fs::rename(new, path).expect("world.json");
    }

    /// Each call so far, the oldest first. Panics if one was for something that the fake does not know.
    pub fn calls(&self) -> Vec<GoogleCall> {
        let mut starts = self.records(".start");
        starts.sort();
        starts.iter().map(|start| GoogleCall::read(start)).collect()
    }

    /// How many programs are still there: each gcloud, and each child of one.
    pub fn running(&self) -> usize {
        let locks = self.records(".lock");
        let held = locks.iter().filter(|lock| {
            let file = File::open(lock).expect("a lock");
            // Shared, so that two that look at the same time do not see each other.
            match file.try_lock_shared() {
                Ok(()) => false,
                Err(TryLockError::WouldBlock) => true,
                Err(TryLockError::Error(error)) => panic!("cannot look at {lock:?}: {error}"),
            }
        });
        held.count()
    }

    /// Waits until so many programs run. By the real clock, also where a test has stopped that of tokio.
    pub async fn until_running(&self, count: usize, within: Duration) -> Result<(), String> {
        let start = Instant::now();
        loop {
            let running = self.running();
            if running == count {
                return Ok(());
            }
            if start.elapsed() > within {
                return Err(format!("after {within:?} {running} run and not {count}"));
            }
            std::thread::sleep(Duration::from_millis(5));
            tokio::task::yield_now().await;
        }
    }

    /// `shop-prod alloydb.googleapis.com` for each API that a call has switched on.
    pub fn switched_on(&self) -> Vec<String> {
        self.lines_of("switched_on")
    }

    /// As whom Google was asked, for each request the name behind its token. `nobody` if it had none.
    pub fn askers(&self) -> Vec<String> {
        self.lines_of("askers")
    }

    /// A login of somebody else, in a file that gcloud takes for `auth/credential_file_override` if `is_whole`, and for
    /// `auth/access_token_file` if not.
    pub fn login_of(&self, name: &str, is_whole: bool) -> PathBuf {
        let token = format!("invented-for-{name}");
        let text = match is_whole {
            true => json!({ "type": "authorized_user", "client_id": "invented", "client_secret": "invented",
                "refresh_token": token })
            .to_string(),
            false => token,
        };
        let file = self.folder.join(format!("login-{is_whole}"));
        fs::write(&file, text).expect("a login");
        file
    }

    fn lines_of(&self, file: &str) -> Vec<String> {
        let text = fs::read_to_string(self.folder.join(file)).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    fn records(&self, ending: &str) -> Vec<PathBuf> {
        let files = fs::read_dir(self.folder.join("calls")).expect("the records");
        let files = files.map(|file| file.expect("a record").path());
        files
            .filter(|path| path.to_string_lossy().ends_with(ending))
            .collect()
    }
}

impl Drop for FakeGoogle {
    fn drop(&mut self) {
        if let Some(mut api) = self.api.take() {
            // It ends when its input does.
            drop(api.stdin.take());
            let _ = api.wait();
        }
        // A gcloud that is still there ends when it misses its folder. One that is just ending may put a file into it.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.folder).is_ok() || !self.folder.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn service_name(service: CloudService) -> &'static str {
    match service {
        CloudService::AlloyDb => "alloydb",
        CloudService::CloudSql => "sql",
    }
}

fn from_file<T: DeserializeOwned>(path: &Path) -> T {
    let text = fs::read_to_string(path).expect("a record of the fake gcloud");
    serde_json::from_str(&text).expect("a record of the fake gcloud")
}
