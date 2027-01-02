//! What an entry of the keychain says: a password, and the login that it was given for.
//!
//! ```json
//! {"host":"db.example.com","port":5432,"role":"reader","password":"…"}
//! ```
//!
//! **Why it says so itself.** What our own file says about a source can be older than the password: a copy of the file
//! comes back, or the one that an update left. The old host would then get the password of the new one. So whoever wants
//! a password says for which login, and one of another login counts as not there.
//!
//! - **Anything else belongs to nobody we can name** and is never handed out. So is an entry with a field that this
//!   version does not know, because a newer one may say in it who else must not get the password. The next password that
//!   is stored replaces it.
//! - **A password cannot pretend a login.** It is one text in there, whatever stands in it.
//! - **For a person** who opens the entry in the app of the system: it is the line above, with a `\` before each `"` and
//!   `\` of the password.
//! - **Where the login stands matters.** The account of an entry can be read without unlocking anything, its content
//!   cannot.
//! - **Length:** only Windows has a limit, 1280 units of UTF-16. The longest login leaves about 900 of them. What does
//!   not fit is refused and never cut, and then the password lasts for this session.

use serde::{Deserialize, Serialize};
use tandem_core::{PasswordLogin, Secret, SourceConfig};

use crate::keychain::Fault;

/// Has no `Debug`, and an error of `serde_json` can quote a part of it. Both must stay in here.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    host: String,
    port: u16,
    role: String,
    password: String,
}

/// What the keychain keeps for this password. Nothing for a source without a login: nobody could ever ask for it.
pub fn of(login: &SourceConfig, password: &Secret) -> Result<Secret, Fault> {
    let PasswordLogin { host, port, role } = login.password_login().ok_or(Fault::Other)?;
    let entry = Entry {
        host: host.to_owned(),
        port,
        role: role.to_owned(),
        password: password.expose().to_owned(),
    };
    let text = serde_json::to_string(&entry).map_err(|_| Fault::Other)?;
    Ok(Secret::new(text))
}

/// The password in it, if it was given for this login. This is the one place that decides it.
pub fn password_for(login: &SourceConfig, entry: &Secret) -> Option<Secret> {
    let text = entry.expose();
    // Without this, `serde` also takes a list of the four values.
    let entry: Entry = text
        .starts_with('{')
        .then(|| serde_json::from_str(text).ok())??;
    // Not `is_same_login`, which also knows the instances of Google. The entry names none, and the old address of one can
    // belong to somebody else by now.
    let given_for = PasswordLogin {
        host: &entry.host,
        port: entry.port,
        role: &entry.role,
    };
    (login.password_login() == Some(given_for)).then(|| Secret::new(entry.password))
}
