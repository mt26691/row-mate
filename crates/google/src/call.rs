//! Starting a program, waiting for it, and ending everything that it has started.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::pin::pin;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process, kill_process_group, waitid,
};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, ChildStdout, Command};
use tokio::signal::unix::{SignalKind, signal};
use tokio::time::timeout;

/// Everything that a program sees of its surroundings. Nothing else of ours reaches it.
pub(crate) type Environment = BTreeMap<OsString, OsString>;

/// 2,000 projects are half a MiB.
const MOST_OUTPUT: u64 = 64 << 20;
/// gcloud says little beside its answer. Who makes it say more than this has something else in mind than we have.
const MOST_WORDS: u64 = 256 << 10;
/// Of a shell, which also says what its files print.
const MOST_OF_A_SHELL: u64 = 256 << 10;
/// For what is still in a pipe when its program has ended.
const REST: Duration = Duration::from_millis(500);

/// A program in a process group of its own, which it leads. Dropping this ends it.
///
/// A group is only known by a number. Once nobody is left in it, the system may give that number to the next program that
/// the person starts, and a signal from us would hit that one. While the leader is not waited for, its number stays taken,
/// also after its end. So signals are only sent before that, and `id` is `None` from then on.
struct Group {
    leader: Child,
    ending: Ending,
}

#[derive(Clone, Copy)]
enum Ending {
    /// For a program of Google. What it has started works for it alone.
    KillAll,
    /// For the shell of the person, whose files may start whatever they like in the same group. The leader goes, and the
    /// others get the signal that they also get when somebody closes a terminal. What is meant to outlive that does.
    HangUp,
}

impl Group {
    fn start(command: &mut Command, ending: Ending) -> io::Result<Self> {
        let leader = command.process_group(0).spawn()?;
        Ok(Self { leader, ending })
    }

    fn id(&self) -> Option<Pid> {
        Pid::from_raw(i32::try_from(self.leader.id()?).ok()?)
    }

    fn has_ended(&self) -> bool {
        let look = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
        match self.id() {
            Some(id) => !matches!(waitid(WaitId::Pid(id), look), Ok(None)),
            None => true,
        }
    }

    async fn until_ended(&self) -> io::Result<()> {
        // Before the first look, so that no end is missed between the two.
        let mut children = signal(SignalKind::child())?;
        while !self.has_ended() {
            children.recv().await;
        }
        Ok(())
    }

    /// Nobody is told whether it worked: a program that is gone already is as good.
    fn end(&self) {
        let Some(id) = self.id() else {
            return;
        };
        match self.ending {
            Ending::KillAll => {
                let _ = kill_process_group(id, Signal::KILL);
            }
            // Whatever it has left running is there because the person wants it.
            Ending::HangUp if self.has_ended() => {}
            Ending::HangUp => {
                let _ = kill_process_group(id, Signal::HUP);
                let _ = kill_process(id, Signal::KILL);
            }
        }
    }

    /// Ends what is left, and only then gives the number back.
    async fn close(mut self) -> Option<ExitStatus> {
        self.end();
        timeout(REST, self.leader.wait()).await.ok()?.ok()
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

/// What a program said before it ended by itself.
pub(crate) struct Ended {
    /// `None` if a signal has ended it, and not one of ours.
    pub(crate) code: Option<i32>,
    /// `None` if it was too much to be an answer.
    pub(crate) output: Option<Vec<u8>>,
    pub(crate) words: String,
    /// There was more of them. So nobody can say what was not in them.
    pub(crate) words_are_cut: bool,
}

pub(crate) enum Failed {
    NotStarted(io::Error),
    /// It took longer than it may, and was ended.
    Silent,
}

/// Runs a program to its end. When this returns or is dropped, nothing of its group runs any more.
pub(crate) async fn run(
    program: &Path,
    arguments: &[String],
    environment: &Environment,
    limit: Duration,
) -> Result<Ended, Failed> {
    let mut command = command(program, environment);
    command
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut group = Group::start(&mut command, Ending::KillAll).map_err(Failed::NotStarted)?;
    let (output, words) = (group.leader.stdout.take(), group.leader.stderr.take());
    let (mut kept_output, mut kept_words) = (Vec::new(), Vec::new());
    let ended = timeout(limit, async {
        let mut reading = pin!(async {
            tokio::join!(
                keep(output, MOST_OUTPUT, &mut kept_output),
                keep(words, MOST_WORDS, &mut kept_words),
            )
        });
        tokio::select! {
            _ = &mut reading => group.until_ended().await,
            ended = group.until_ended() => {
                // A child that is still there keeps the pipes open, and nobody waits for it any more.
                group.end();
                let _ = timeout(REST, reading).await;
                ended
            }
        }
    })
    .await;
    let status = group.close().await;
    ended
        .map_err(|_| Failed::Silent)?
        .map_err(Failed::NotStarted)?;
    let is_whole = kept_output.len() as u64 <= MOST_OUTPUT;
    let words_are_cut = kept_words.len() as u64 > MOST_WORDS;
    Ok(Ended {
        code: status.and_then(|status| status.code()),
        output: is_whole.then_some(kept_output),
        words: String::from_utf8_lossy(&kept_words).into_owned(),
        words_are_cut,
    })
}

fn command(program: &Path, environment: &Environment) -> Command {
    let mut command = Command::new(program);
    command.env_clear().envs(environment).stdin(Stdio::null());
    // Not where Tandem was started: that can be a disk that the person wants to eject.
    let home = environment.get(OsStr::new("HOME")).map(Path::new);
    command.current_dir(home.filter(|home| home.is_dir()).unwrap_or(Path::new("/")));
    command
}

/// Keeps the beginning, and one byte more than that if there is more. The rest is read too, or the program would stop.
async fn keep(pipe: Option<impl AsyncRead + Unpin>, most: u64, kept: &mut Vec<u8>) {
    let Some(mut pipe) = pipe else {
        return;
    };
    // An error here means that there is nothing more to read. Whether the answer is whole, its reader finds out.
    let _ = (&mut pipe).take(most + 1).read_to_end(kept).await;
    let _ = tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await;
}

/// Lets a shell of the person say something, and returns what it has printed up to `enough`. The shell may hang before
/// or after that.
pub(crate) async fn ask_shell(
    shell: &Path,
    arguments: &[&str],
    environment: &Environment,
    limit: Duration,
    enough: impl Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let mut command = command(shell, environment);
    command
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut group = Group::start(&mut command, Ending::HangUp).ok()?;
    let output = group.leader.stdout.take()?;
    let said = timeout(limit, until(output, enough)).await.ok().flatten();
    if said.is_some() {
        // Most shells end by themselves now, and that is the better way: some save their history then.
        let _ = timeout(REST, group.until_ended()).await;
    }
    group.close().await;
    said
}

/// Not to the end of the pipe: what the shell has left running can keep it open.
async fn until(mut pipe: ChildStdout, enough: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    let mut said = Vec::new();
    while !enough(&said) {
        let read = (&mut pipe).take(MOST_OF_A_SHELL).read_buf(&mut said).await;
        if !matches!(read, Ok(1..)) || said.len() as u64 > MOST_OF_A_SHELL {
            return None;
        }
    }
    Some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Then its number can be that of a program of the person. Here it is that of a group that goes on, which stands for
    /// such a one.
    #[tokio::test]
    async fn nobody_gets_a_signal_once_the_leader_was_waited_for() {
        let environment = std::env::vars_os().collect();
        for ending in [Ending::KillAll, Ending::HangUp] {
            let mut command = command(Path::new("/bin/sh"), &environment);
            command.args(["-c", "sleep 600 > /dev/null & echo $!"]);
            command.stdout(Stdio::piped());
            let mut group = Group::start(&mut command, ending).unwrap();
            let mut theirs = String::new();
            let mut output = group.leader.stdout.take().unwrap();
            output.read_to_string(&mut theirs).await.unwrap();
            group.leader.wait().await.unwrap();
            drop(group);

            // A signal would have arrived long before.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let id = theirs.trim();
            let look = std::process::Command::new("/bin/ps")
                .args(["-o", "stat=", "-p", id])
                .output();
            let state = String::from_utf8(look.unwrap().stdout).unwrap();
            let _ = kill_process(Pid::from_raw(id.parse().unwrap()).unwrap(), Signal::KILL);
            // One that has ended stays in the list as `Z` until somebody has asked for its end.
            assert!(state.starts_with('S'), "it is gone: {state:?}");
        }
    }
}
