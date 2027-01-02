//! What a program finds on this computer, and what the shell of the person adds to it.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::call::{Environment, ask_shell};

/// The computer as Tandem sees it. Tests make one of their own.
#[derive(Clone)]
pub struct Machine {
    /// With which Tandem was started. From the Dock of a Mac, that has next to nothing of what the person has set.
    pub environment: BTreeMap<OsString, OsString>,
    /// Somebody started Tandem in a terminal. Then their shell has already said everything.
    pub in_terminal: bool,
    /// The shell in which the person types `gcloud`.
    pub shell: PathBuf,
    /// Where gcloud usually is, if the shell does not know it.
    pub folders: Vec<PathBuf>,
    /// How long the shell may take to start. It is asked once.
    pub shell_takes: Duration,
    /// How long gcloud may take to say its version. The first time after a start of the computer it is slow.
    pub version_takes: Duration,
    /// How long gcloud may take for a list.
    pub list_takes: Duration,
}

impl Machine {
    /// This one.
    pub fn this() -> Self {
        let environment: Environment = std::env::vars_os().collect();
        let home = environment.get(OsStr::new("HOME")).map(PathBuf::from);
        // Never a folder such as Downloads or Documents: a Mac then asks the person whether Tandem may look into it.
        let folders = if cfg!(target_os = "macos") {
            vec!["/opt/homebrew/bin", "/usr/local/bin"]
        } else {
            vec!["/usr/bin", "/usr/local/bin", "/snap/bin"]
        };
        let folders = folders.into_iter().map(PathBuf::from);
        let of_home = home.map(|home| home.join("google-cloud-sdk/bin"));
        let named = environment.get(OsStr::new("SHELL")).map(PathBuf::from);
        let usual = ["/bin/zsh", "/bin/bash"].map(PathBuf::from);
        let mut shells = named.into_iter().chain(usual);
        Self {
            in_terminal: File::open("/dev/tty").is_ok(),
            shell: shells
                .find(|shell| shell.is_absolute() && shell.is_file())
                .unwrap_or("/bin/sh".into()),
            folders: folders.chain(of_home).collect(),
            shell_takes: Duration::from_secs(3),
            version_takes: Duration::from_secs(30),
            list_takes: Duration::from_secs(60),
            environment,
        }
    }

    /// What the login shell has, or `None` if it does not say it in time.
    pub(crate) async fn ask_shell(&self) -> Option<Environment> {
        if self.in_terminal {
            return Some(self.environment.clone());
        }
        // Interactive too, because the installer of gcloud adds its folder to `.zshrc`, which zsh only reads then. That is
        // also where greetings and questions are. So the answer stands between two marks, and the shell has no input.
        // Programs and not words of the shell, because fish and others have their own.
        let say = format!("/bin/echo {BEGIN}; /usr/bin/env; /bin/echo {END}");
        let is_c_shell = self.shell.file_name().is_some_and(|name| {
            let name = name.as_bytes();
            name == b"csh" || name == b"tcsh"
        });
        // Theirs takes `-l` only if it is alone.
        let arguments: &[&str] = match is_c_shell {
            true => &["-i", "-c", &say],
            false => &["-i", "-l", "-c", &say],
        };
        let whole = |said: &[u8]| between_the_marks(said).is_some();
        let takes = self.shell_takes;
        let said = ask_shell(&self.shell, arguments, &self.environment, takes, whole).await?;
        Some(variables(between_the_marks(&said)?))
    }

    /// For every program of Google. `shells` is what the login shell has.
    pub(crate) fn for_google(&self, shells: Option<&Environment>) -> Environment {
        let mut environment = self.environment.clone();
        // What the person has set for gcloud in the files of their shell holds for Tandem too, or it would have another
        // configuration than the terminal. What Tandem was started with comes first.
        for (name, value) in shells.into_iter().flatten() {
            if is_for_google(name) && !environment.contains_key(name) {
                environment.insert(name.clone(), value.clone());
            }
        }
        for name in WINS_OVER_THE_ACCOUNT {
            environment.remove(OsStr::new(name));
        }
        for (name, value) in ALWAYS {
            environment.insert(name.into(), value.into());
        }
        // gcloud looks here for its Python. The short `PATH` from the Dock leads to Apple's, which may be no more than a
        // question whether to install one.
        let mut folders = Vec::new();
        let ours = Some(&self.environment);
        for known in [shells, ours].into_iter().flatten() {
            folders.extend(path_of(known));
        }
        folders.extend(self.folders.iter().cloned());
        let mut once = Vec::new();
        for folder in folders {
            if !once.contains(&folder) {
                once.push(folder);
            }
        }
        if let Ok(path) = std::env::join_paths(once) {
            environment.insert("PATH".into(), path);
        }
        environment
    }
}

const BEGIN: &str = "tandem-begins-here";
const END: &str = "tandem-ends-here";

/// These win over the account that we name, so the answer would be somebody else's. And no token passes through Tandem.
const WINS_OVER_THE_ACCOUNT: [&str; 3] = [
    "CLOUDSDK_AUTH_ACCESS_TOKEN",
    "CLOUDSDK_AUTH_ACCESS_TOKEN_FILE",
    "CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE",
];

/// `knowledge/facts/gcp-databases.md` says what each one is for. They hold for one call and win over the configuration of
/// the person, which stays as it is.
const ALWAYS: [(&str, &str); 8] = [
    ("CLOUDSDK_CORE_DISABLE_PROMPTS", "1"),
    ("CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API", "0"),
    ("CLOUDSDK_CORE_DISABLE_FILE_LOGGING", "1"),
    ("CLOUDSDK_CORE_DISABLE_USAGE_REPORTING", "1"),
    ("CLOUDSDK_COMPONENT_MANAGER_DISABLE_UPDATE_CHECK", "1"),
    // A silent region is a warning. Who has set gcloud to show errors only would never hear of it.
    ("CLOUDSDK_CORE_VERBOSITY", "warning"),
    ("CLOUDSDK_CORE_USER_OUTPUT_ENABLED", "true"),
    ("CLOUDSDK_CORE_CONSOLE_LOG_FORMAT", "standard"),
];

fn is_for_google(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    let of_the_network = [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "REQUESTS_CA_BUNDLE",
        "CURL_CA_BUNDLE",
    ];
    name.starts_with("CLOUDSDK_") || of_the_network.contains(&&*name.to_uppercase())
}

/// The folders in `PATH`, without those that depend on where somebody stands.
pub(crate) fn path_of(environment: &Environment) -> Vec<PathBuf> {
    let path = environment.get(OsStr::new("PATH"));
    let folders = path.into_iter().flat_map(std::env::split_paths);
    folders.filter(|folder| folder.is_absolute()).collect()
}

/// The last ones, because a shell that shows what it runs prints the marks before.
fn between_the_marks(said: &[u8]) -> Option<&[u8]> {
    let end = find_last(said, format!("\n{END}\n").as_bytes())?;
    let begin = format!("{BEGIN}\n");
    let start = find_last(&said[..end], begin.as_bytes())?;
    Some(&said[start + begin.len()..end])
}

fn find_last(text: &[u8], part: &[u8]) -> Option<usize> {
    text.windows(part.len()).rposition(|window| window == part)
}

/// One in each line. The further lines of a longer value look like nothing or like a name that nobody asks for.
fn variables(lines: &[u8]) -> Environment {
    let lines = lines.split(|byte| *byte == b'\n');
    let pairs = lines.filter_map(|line| {
        let at = line.iter().position(|byte| *byte == b'=')?;
        let (name, value) = (&line[..at], &line[at + 1..]);
        Some((
            OsString::from_vec(name.to_vec()),
            OsString::from_vec(value.to_vec()),
        ))
    });
    // The first one counts.
    let mut variables = Environment::new();
    for (name, value) in pairs {
        variables.entry(name).or_insert(value);
    }
    variables
}

/// Whether somebody could start this file.
pub(crate) fn is_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file)
        .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}
