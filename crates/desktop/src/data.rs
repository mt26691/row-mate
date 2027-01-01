//! Where the app keeps its files, and how to keep quiet about it.

use std::{
    borrow::Cow,
    env,
    ffi::OsString,
    fs::DirBuilder,
    io,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// Another place for everything the app writes, so that a proof run never touches the files of the person.
const OVERRIDE: &str = "TANDEM_DATA_DIR";

/// Where the data is. Nothing is read or created here. Only a missing `HOME` leaves us without one.
pub fn folder() -> Option<PathBuf> {
    place(|name| env::var_os(name), cfg!(target_os = "macos"))
}

/// For whoever needs the folder before `store` does. One that was there before is closed to others by `store`, so what
/// is put into it has to be private by itself.
pub fn create(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

/// For everything that leaves the program as text. The path of the home folder holds the name of a person, and the
/// place of a panic in an outside crate is below it if they built the app themselves.
pub fn without_home(text: &[u8]) -> Cow<'_, [u8]> {
    static HOME: LazyLock<Option<PathBuf>> = LazyLock::new(env::home_dir);
    match &*HOME {
        Some(home) => hide(home, text),
        None => text.into(),
    }
}

fn hide<'a>(home: &Path, text: &'a [u8]) -> Cow<'a, [u8]> {
    let home = home.as_os_str().as_bytes();
    let home = home.strip_suffix(b"/").unwrap_or(home);
    // Somebody whose home is `/` has no name in it, and every path would match.
    if home.is_empty() {
        return text.into();
    }
    let mut hidden = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.windows(home.len()).position(|part| part == home) {
        hidden.extend_from_slice(&rest[..at]);
        hidden.push(b'~');
        rest = &rest[at + home.len()..];
    }
    if rest.len() == text.len() {
        return text.into();
    }
    hidden.extend_from_slice(rest);
    hidden.into()
}

fn place(variable: impl Fn(&str) -> Option<OsString>, mac: bool) -> Option<PathBuf> {
    let path = |name| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(folder) = path(OVERRIDE) {
        return Some(folder);
    }
    if mac {
        return Some(path("HOME")?.join("Library/Application Support/Tandem"));
    }
    // The specification says that a relative path is to be ignored.
    let data = path("XDG_DATA_HOME").filter(|data| data.is_absolute());
    Some(
        data.or_else(|| Some(path("HOME")?.join(".local/share")))?
            .join("tandem"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    type Variables<'a> = &'a [(&'a str, &'a str)];

    fn placed(variables: Variables<'_>, mac: bool) -> Option<PathBuf> {
        place(
            |name| {
                variables
                    .iter()
                    .find(|(known, _)| *known == name)
                    .map(|(_, value)| value.into())
            },
            mac,
        )
    }

    #[test]
    fn each_system_has_its_own_place_and_the_override_wins() {
        let home = ("HOME", "/home/user");
        let cases: [(Variables<'_>, bool, Option<&str>); 7] = [
            (&[], false, None),
            (&[("HOME", "")], true, None),
            (
                &[home],
                true,
                Some("/home/user/Library/Application Support/Tandem"),
            ),
            (&[home], false, Some("/home/user/.local/share/tandem")),
            (
                &[home, ("XDG_DATA_HOME", "/data")],
                false,
                Some("/data/tandem"),
            ),
            (
                &[home, ("XDG_DATA_HOME", "data")],
                false,
                Some("/home/user/.local/share/tandem"),
            ),
            (&[home, (OVERRIDE, "/proof")], true, Some("/proof")),
        ];
        for (variables, mac, expected) in cases {
            assert_eq!(
                placed(variables, mac),
                expected.map(PathBuf::from),
                "{variables:?}"
            );
        }
    }

    #[test]
    fn the_home_folder_is_not_in_what_leaves_the_program() {
        let cases = [
            (
                "/home/linh",
                "at /home/linh/.cargo/x.rs:1, /home/linh",
                "at ~/.cargo/x.rs:1, ~",
            ),
            ("/home/linh/", "/home/linh/x", "~/x"),
            ("/home/linh", "nothing of it", "nothing of it"),
            ("/", "/usr/lib", "/usr/lib"),
            ("", "/usr/lib", "/usr/lib"),
        ];
        for (home, text, expected) in cases {
            let hidden = hide(Path::new(home), text.as_bytes());
            assert_eq!(String::from_utf8_lossy(&hidden), expected, "{home}");
        }
    }
}
