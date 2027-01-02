//! Where the running app is found, and what it says about its port.
//!
//! It is asked and not looked up in a file. What a crash leaves behind would name a port that somebody else may have by
//! now, and they would get the token.

use std::{
    env,
    ffi::OsString,
    io::{self, ErrorKind},
    num::NonZeroU16,
    path::{Path, PathBuf, absolute},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

use crate::refusal::Refusal;

/// What `single` in the crate `desktop` listens on, and the word for which it says the port. Both stay as they are in
/// every version, because one of the two programs can be older.
const SOCKET: &str = "tandem.sock";
const PORT: &[u8; 5] = b"port\n";
/// Instead of an opening.
const NONE: &str = "none\n";

/// More than the longest answer has.
const MOST: u64 = 64;

/// An app that works answers within a few milliseconds. It lets go of somebody who connects and says nothing after one
/// second, so it can take a little longer if there are many of them.†
pub const PATIENCE: Duration = Duration::from_secs(3);

/// A port that is open for agents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub port: NonZeroU16,
    /// Another one each time that Tandem opens a port, also if it is the same port, and also after a restart.
    mark: String,
}

/// `None` only if there is no `HOME`. Then the app has no folder either.
#[derive(Debug)]
pub struct Place(Option<PathBuf>);

impl Place {
    pub fn new() -> Self {
        let folder = folder(|name| env::var_os(name), cfg!(target_os = "macos"));
        // See `ask`, which goes there. A relative way would lead elsewhere the second time.
        Self(folder.and_then(|folder| absolute(folder).ok()))
    }

    /// Where agents can call at this moment.
    pub async fn opening(&self) -> Result<Opening, Refusal> {
        let folder = self.0.as_ref().ok_or(Refusal::CLOSED)?;
        match timeout(PATIENCE, ask(folder)).await {
            Ok(Ok(answer)) if answer == NONE => Err(Refusal::TAKES_NO_CALLS),
            // It is just ending, or it is older than this word.
            Ok(Ok(answer)) => Opening::read(&answer).ok_or(Refusal::SILENT),
            Ok(Err(error)) => Err(match error.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => Refusal::CLOSED,
                ErrorKind::PermissionDenied => Refusal::KEPT_OUT,
                _ => Refusal::SILENT,
            }),
            Err(_) => Err(Refusal::SILENT),
        }
    }
}

async fn ask(folder: &Path) -> io::Result<String> {
    // The system takes about 100 bytes as the way to a socket, and a folder may be deeper than that. From inside of it
    // the way is short. Nothing else in this program uses a relative one.
    env::set_current_dir(folder)?;
    let mut app = UnixStream::connect(SOCKET).await?;
    if !is_same_person(&app)? {
        return Err(ErrorKind::NotFound.into());
    }
    app.write_all(PORT).await?;
    let mut answer = String::new();
    app.take(MOST).read_to_string(&mut answer).await?;
    Ok(answer)
}

impl Opening {
    /// Such as `7433 0f3a9c52d4e1b687`. Only with the end of the line, or some of it may be missing.
    fn read(answer: &str) -> Option<Self> {
        let (port, mark) = answer.strip_suffix('\n')?.split_once(' ')?;
        let is_mark = mark
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase());
        (is_mark && !mark.is_empty()).then_some(Self {
            port: port.parse().ok()?,
            mark: mark.to_owned(),
        })
    }
}

/// The system says who is at the other end, and nobody can choose that.
fn is_same_person(other: &UnixStream) -> io::Result<bool> {
    let (own, _) = UnixStream::pair()?;
    Ok(other.peer_cred()?.uid() == own.peer_cred()?.uid())
}

/// The same as `data::folder` in the crate `desktop`, which this one cannot use without the whole app.
fn folder(variable: impl Fn(&str) -> Option<OsString>, mac: bool) -> Option<PathBuf> {
    let path = |name| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(folder) = path("TANDEM_DATA_DIR") {
        return Some(folder);
    }
    if mac {
        return Some(path("HOME")?.join("Library/Application Support/Tandem"));
    }
    let data = path("XDG_DATA_HOME").filter(|data| data.is_absolute());
    Some(
        data.or_else(|| Some(path("HOME")?.join(".local/share")))?
            .join("tandem"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    type Case = (
        &'static [(&'static str, &'static str)],
        bool,
        Option<&'static str>,
    );

    /// If one of these changes, `data::place` in the crate `desktop` has to change too, or the app is never found.
    #[test]
    fn the_folder_is_the_one_of_the_app() {
        let cases: [Case; 9] = [
            (&[("HOME", "/h")], false, Some("/h/.local/share/tandem")),
            (
                &[("HOME", "/h")],
                true,
                Some("/h/Library/Application Support/Tandem"),
            ),
            (
                &[("HOME", "/h"), ("XDG_DATA_HOME", "/x")],
                false,
                Some("/x/tandem"),
            ),
            (
                &[("HOME", "/h"), ("XDG_DATA_HOME", "x")],
                false,
                Some("/h/.local/share/tandem"),
            ),
            (
                &[("HOME", "/h"), ("XDG_DATA_HOME", "/x")],
                true,
                Some("/h/Library/Application Support/Tandem"),
            ),
            (
                &[("HOME", "/h"), ("TANDEM_DATA_DIR", "/t")],
                true,
                Some("/t"),
            ),
            (
                &[("HOME", "/h"), ("TANDEM_DATA_DIR", "")],
                false,
                Some("/h/.local/share/tandem"),
            ),
            (&[("HOME", "")], false, None),
            (&[], true, None),
        ];
        for (variables, mac, expected) in cases {
            let variable = |name: &str| {
                let found = variables.iter().find(|(known, _)| *known == name);
                found.map(|(_, value)| value.into())
            };
            assert_eq!(
                folder(variable, mac).as_deref(),
                expected.map(Path::new),
                "{variables:?}"
            );
        }
    }
}
