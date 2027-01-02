//! `.pgpass`: lines of `host:port:database:role:password`.

use std::collections::{HashMap, HashSet};

use tandem_connector_api::{
    FoundSource, FoundSources, IgnoredFile, IgnoredWhy, PostgresConfig, Secret, SourceConfig,
    SourceDraft, TlsMode,
};

use super::FoundPassword;
use super::places::{Contents, Places, read_private};
use super::settings::PORT;

/// The folders that libpq is built with: PostgreSQL's own, and that of the Linux distributions.
const USUAL_SOCKET_FOLDERS: [&str; 3] = ["/tmp", "/var/run/postgresql", "/run/postgresql"];

enum Field {
    Anything,
    Text(Vec<u8>),
}

impl Field {
    fn fits(&self, value: &str) -> bool {
        match self {
            Self::Anything => true,
            Self::Text(text) => text == value.as_bytes(),
        }
    }

    /// Empty for a wildcard, which is for the human to fill in. `None` if it is not text.
    fn for_the_form(self) -> Option<String> {
        match self {
            Self::Anything => Some(String::new()),
            Self::Text(text) => String::from_utf8(text).ok(),
        }
    }
}

struct Line {
    host: Field,
    port: Field,
    database: Field,
    role: Field,
    password: Vec<u8>,
}

/// Leaves out comments and lines that are too short, as libpq does. Without a word: a comment is a line like any other.
fn lines(file: &[u8]) -> impl Iterator<Item = Line> {
    file.split(|byte| *byte == b'\n').filter_map(|line| {
        // A password is a text of C, so no line with a NUL can mean anything.
        if line.starts_with(b"#") || line.contains(&0) {
            return None;
        }
        let end = line.iter().rposition(|byte| *byte != b'\r')? + 1;
        let mut rest = &line[..end];
        let mut next = || {
            if let Some(after) = rest.strip_prefix(b"*:") {
                rest = after;
                return Some(Field::Anything);
            }
            let (text, after) = unescape(rest);
            rest = after?;
            Some(Field::Text(text))
        };
        Some(Line {
            host: next()?,
            port: next()?,
            database: next()?,
            role: next()?,
            // Ends at a colon too. Who forgot to escape one has the wrong password in `psql` as well.
            password: unescape(rest).0,
        })
    })
}

/// The text up to the next colon, and what comes after that colon if there is one.
fn unescape(line: &[u8]) -> (Vec<u8>, Option<&[u8]>) {
    let mut text = Vec::new();
    let mut at = 0;
    while let Some(byte) = line.get(at) {
        match (byte, line.get(at + 1)) {
            (b':', _) => return (text, Some(&line[at + 1..])),
            (b'\\', Some(protected)) => {
                text.push(*protected);
                at += 1;
            }
            _ => text.push(*byte),
        }
        at += 1;
    }
    (text, None)
}

pub(super) fn look_up(to: &PostgresConfig, places: &Places) -> FoundPassword {
    let none = |ignored| FoundPassword {
        password: None,
        ignored,
    };
    if [&to.host, &to.database, &to.role]
        .iter()
        .any(|field| field.is_empty())
    {
        return none(None);
    }
    let Some(path) = places.password_file() else {
        return none(None);
    };
    let file = match read_private(&path) {
        Contents::Missing => return none(None),
        Contents::Ignored(file) => return none(Some(file)),
        Contents::Bytes(file) => file,
    };
    let usual_socket = USUAL_SOCKET_FOLDERS.contains(&to.host.as_str());
    let port = to.port.to_string();
    let first = lines(&file).find(|line| {
        (line.host.fits(&to.host) || usual_socket && line.host.fits("localhost"))
            && line.port.fits(&port)
            && line.database.fits(&to.database)
            && line.role.fits(&to.role)
    });
    // libpq does not look at further lines either when this one has no password.
    let Some(line) = first.filter(|line| !line.password.is_empty()) else {
        return none(None);
    };
    match String::from_utf8(line.password) {
        Ok(password) => FoundPassword {
            password: Some(Secret::new(password)),
            ignored: None,
        },
        Err(_) => none(Some(IgnoredFile {
            path,
            why: IgnoredWhy::NotReadable,
        })),
    }
}

/// Lines that name a host. One for any host gives passwords, but says nowhere to go.
pub(super) fn find(places: &Places, found: &mut FoundSources) {
    let Some(path) = places.password_file() else {
        return;
    };
    let file = match read_private(&path) {
        Contents::Missing => return,
        Contents::Ignored(file) => return found.ignored.push(file),
        Contents::Bytes(file) => file,
    };
    let mut seen = HashSet::new();
    let mut configs = Vec::new();
    for line in lines(&file) {
        let Some(config) = config(line) else {
            continue;
        };
        let key = (
            config.host.clone(),
            config.port,
            config.database.clone(),
            config.role.clone(),
        );
        if seen.insert(key) {
            configs.push((name(&config), config));
        }
    }
    let mut same_name = HashMap::new();
    for (name, _) in &configs {
        *same_name.entry(name.clone()).or_insert(0) += 1;
    }
    let place = places.short(&path);
    found
        .sources
        .extend(configs.into_iter().map(|(name, config)| {
            let name = if same_name[&name] > 1 && !config.role.is_empty() {
                format!("{name} as {}", config.role)
            } else {
                name
            };
            FoundSource {
                name,
                place: place.clone(),
                draft: SourceDraft {
                    config: SourceConfig::Postgres(config),
                    password: None,
                },
            }
        }));
}

fn config(line: Line) -> Option<PostgresConfig> {
    let host = line.host.for_the_form().filter(|host| !host.is_empty())?;
    let port = line.port.for_the_form()?;
    let port = if port.is_empty() {
        PORT
    } else {
        // libpq compares ports as text. With 05432 we would offer a source and then not find its password.
        port.parse().ok().filter(|p: &u16| p.to_string() == port)?
    };
    Some(PostgresConfig {
        tls: TlsMode::at_first(&host),
        host,
        port,
        database: line.database.for_the_form()?,
        role: line.role.for_the_form()?,
        schema: None,
        authority: None,
        instance: None,
    })
}

fn name(config: &PostgresConfig) -> String {
    let mut name = if config.host.contains(':') {
        format!("[{}]", config.host)
    } else {
        config.host.clone()
    };
    if config.port != PORT {
        name += &format!(":{}", config.port);
    }
    if !config.database.is_empty() {
        name += " / ";
        name += &config.database;
    }
    name
}
