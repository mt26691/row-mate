//! Where the app keeps its files.

use std::{
    env,
    ffi::OsString,
    fs::DirBuilder,
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// Another place for everything the app writes, so that a proof run never touches the files of the person.
const OVERRIDE: &str = "TANDEM_DATA_DIR";

/// The data folder, created on first use and readable only by its owner.
pub fn folder() -> io::Result<PathBuf> {
    let folder = place(|name| env::var_os(name), cfg!(target_os = "macos")).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "HOME is not set, so there is no data folder",
        )
    })?;
    create(&folder)?;
    Ok(folder)
}

/// A folder that exists keeps its permissions, since the override may name one that is shared on purpose.
fn create(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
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
    use std::{fs, os::unix::fs::PermissionsExt};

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
    fn a_new_folder_is_readable_only_by_its_owner() {
        let base = env::temp_dir().join(format!("tandem-data-{}", std::process::id()));
        let folder = base.join("deeper");
        create(&folder).unwrap();
        create(&folder).unwrap();
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        fs::remove_dir_all(&base).unwrap();
        assert_eq!(mode & 0o777, 0o700);
    }
}
