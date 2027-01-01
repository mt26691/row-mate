//! The parameters that PostgreSQL's own tools know, and what becomes of each of them.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;

use tandem_connector_api::{
    AddressError, PostgresConfig, Secret, SourceConfig, SourceDraft, TlsMode,
};

use super::places::Places;

pub(super) const PORT: u16 = 5432;

pub(super) const NOT_UTF_8: AddressError = AddressError::NotSupported("text that is not UTF-8");
pub(super) const SEVERAL_HOSTS: AddressError = AddressError::NotSupported("more than one host");
pub(super) const UNKNOWN: AddressError =
    AddressError::NotSupported("a parameter that PostgreSQL does not know");

enum Use {
    /// Becomes a part of the source.
    Field,
    /// Changes neither which server we reach nor how safe the way to it is.
    Ignored,
    /// These values describe what we do anyway. Every other one is refused, because the human would believe that it
    /// counts. Nothing listed: always refused.
    Only(&'static [&'static str]),
}
use Use::{Field, Ignored, Only};

/// Every parameter of libpq 15 to 19.
const PARAMETERS: &[(&str, Use)] = &[
    ("service", Field),
    ("host", Field),
    ("hostaddr", Field),
    ("port", Field),
    ("dbname", Field),
    ("user", Field),
    ("password", Field),
    ("options", Field),
    ("sslmode", Field),
    ("sslrootcert", Field),
    ("channel_binding", Field),
    // Names for the server's own lists. We give ours.
    ("application_name", Ignored),
    ("fallback_application_name", Ignored),
    // How long to wait, and how to notice a dead connection. The app has its own limits.
    ("connect_timeout", Ignored),
    ("keepalives", Ignored),
    ("keepalives_idle", Ignored),
    ("keepalives_interval", Ignored),
    ("keepalives_count", Ignored),
    ("tcp_user_timeout", Ignored),
    // We always ask for UTF-8, and the server converts.
    ("client_encoding", Ignored),
    // Both can only make a connection less safe, and we do neither.
    ("sslcompression", Ignored),
    ("sslkeylogfile", Ignored),
    // Which server answers.
    ("target_session_attrs", Only(&["any"])),
    ("load_balance_hosts", Only(&["disable"])),
    ("replication", Only(&["false", "off", "no", "0"])),
    // How the two sides prove who they are. Dropping one of these would lower a guard without a word.
    ("require_auth", Only(&[])),
    ("requirepeer", Only(&[])),
    ("passfile", Only(&[])),
    ("sslcert", Only(&[])),
    ("sslkey", Only(&[])),
    ("sslpassword", Only(&[])),
    ("sslcertmode", Only(&["disable", "allow"])),
    ("sslcrl", Only(&[])),
    ("sslcrldir", Only(&[])),
    ("scram_client_key", Only(&[])),
    ("scram_server_key", Only(&[])),
    ("oauth_issuer", Only(&[])),
    ("oauth_client_id", Only(&[])),
    ("oauth_client_secret", Only(&[])),
    ("oauth_scope", Only(&[])),
    ("oauth_ca_file", Only(&[])),
    ("gssencmode", Only(&["disable", "prefer"])),
    ("gssdelegation", Only(&["0"])),
    ("gsslib", Only(&[])),
    ("krbsrvname", Only(&["postgres"])),
    // How the two sides talk. Ours are TLS 1.2 and 1.3 after PostgreSQL's own greeting, and protocol 3.0.
    ("sslnegotiation", Only(&["postgres"])),
    ("sslsni", Only(&["1"])),
    (
        "ssl_min_protocol_version",
        Only(&["TLSv1", "TLSv1.1", "TLSv1.2"]),
    ),
    ("ssl_max_protocol_version", Only(&["TLSv1.3"])),
    ("min_protocol_version", Only(&["3.0"])),
    ("max_protocol_version", Only(&["3.0", "3.2", "latest"])),
];

fn parameter(keyword: &str) -> Option<&'static (&'static str, Use)> {
    PARAMETERS.iter().find(|(known, _)| *known == keyword)
}

/// The parameters of one address. Has no `Debug`, because one of them is the password.
#[derive(Default)]
pub(super) struct Settings(BTreeMap<&'static str, String>);

/// PostgreSQL has no parameter of this name.
pub(super) struct Unknown;

impl Settings {
    /// For addresses. The last of two equal keywords counts.
    pub fn set(&mut self, keyword: &str, value: String) -> Result<(), Unknown> {
        // The old name of `sslmode`. libpq still takes it, but not in a service file.
        let (keyword, value) = match keyword {
            "requiressl" if value.starts_with('1') => ("sslmode", "require".into()),
            "requiressl" => ("sslmode", "prefer".into()),
            _ => (keyword, value),
        };
        let (keyword, _) = parameter(keyword).ok_or(Unknown)?;
        self.0.insert(keyword, value);
        Ok(())
    }

    /// For service files. What is there already stays, so the first of two equal keywords counts.
    pub fn fill_in(&mut self, keyword: &str, value: String) -> Result<(), Unknown> {
        let (keyword, _) = parameter(keyword).ok_or(Unknown)?;
        self.0.entry(keyword).or_insert(value);
        Ok(())
    }

    pub fn take_service(&mut self) -> Option<String> {
        self.0.remove("service").filter(|name| !name.is_empty())
    }

    fn take(&mut self, keyword: &str) -> String {
        self.0.remove(keyword).unwrap_or_default()
    }

    pub fn into_draft(mut self, places: &Places) -> Result<SourceDraft, AddressError> {
        for (keyword, value) in &self.0 {
            if let Some((name, Only(ours))) = parameter(keyword)
                && !value.is_empty()
                && !ours.iter().any(|our| our.eq_ignore_ascii_case(value))
            {
                return Err(AddressError::NotSupported(name));
            }
        }
        let (host, port) = self.take_server()?;
        let schema = schema(&self.take("options"))?;
        let (tls, authority) = self.take_tls(&host, places)?;
        let password = self.take("password");
        Ok(SourceDraft {
            config: SourceConfig::Postgres(PostgresConfig {
                host,
                port,
                database: self.take("dbname"),
                role: self.take("user"),
                schema,
                tls,
                authority,
            }),
            password: (!password.is_empty()).then(|| Secret::new(password)),
        })
    }

    fn take_server(&mut self) -> Result<(String, u16), AddressError> {
        let (host, address, port) = (self.take("host"), self.take("hostaddr"), self.take("port"));
        if [&host, &address, &port]
            .iter()
            .any(|list| list.contains(','))
        {
            return Err(SEVERAL_HOSTS);
        }
        // Together they mean: connect to the one, and expect the certificate of the other.
        if !host.is_empty() && !address.is_empty() && host != address {
            return Err(AddressError::NotSupported("hostaddr beside host"));
        }
        let host = if host.is_empty() { address } else { host };
        if host.starts_with('@') {
            return Err(AddressError::NotSupported(
                "a socket that is not in a folder",
            ));
        }
        let port = match port.trim_ascii() {
            "" => PORT,
            port => match port.parse() {
                Ok(0) | Err(_) => return Err(AddressError::NotUnderstood),
                Ok(port) => port,
            },
        };
        Ok((host, port))
    }

    /// At least as strict as `psql` with the same address, and as strict as we can be where it promises something that
    /// we cannot do.
    fn take_tls(
        &mut self,
        host: &str,
        places: &Places,
    ) -> Result<(TlsMode, Option<PathBuf>), AddressError> {
        let (mode, certificate) = (self.take("sslmode"), self.take("sslrootcert"));
        let bound = match self.take("channel_binding").as_str() {
            "" | "disable" | "prefer" => false,
            "require" => true,
            _ => return Err(AddressError::NotSupported("channel_binding")),
        };
        let of_the_system = certificate == "system";
        if of_the_system && !matches!(mode.as_str(), "" | "verify-full") {
            return Err(AddressError::NotSupported(
                "sslrootcert=system without sslmode=verify-full",
            ));
        }
        let named = match certificate.as_str() {
            "" | "system" => None,
            // libpq starts at the folder of the terminal. The app has none that the human could know.
            path if !path.starts_with('/') => {
                return Err(AddressError::NotSupported(
                    "sslrootcert without its full path",
                ));
            }
            path => Some(PathBuf::from(path)),
        };
        let trusted = || match &named {
            None if !of_the_system => places.default_authority(),
            file => file.clone(),
        };
        let (tls, authority) = match mode.as_str() {
            "disable" => (TlsMode::Off, None),
            // Without any TLS if the server has none, and nobody is told. That is no promise we could keep or break, and
            // `prefer` is also what libpq does when nothing is said. So it counts as not said.
            "" | "allow" | "prefer" => {
                if certificate.is_empty() && !bound {
                    (as_the_form_starts(host), None)
                } else {
                    (TlsMode::VerifyFull, named)
                }
            }
            // With a certificate to check against, libpq checks.
            "require" => match trusted() {
                None => (TlsMode::Encrypt, None),
                file => (TlsMode::VerifyAuthority, file),
            },
            // Without one libpq refuses. "Any authority of the system, for any host" would let in everybody who owns
            // some domain, so then the host counts too.
            "verify-ca" => match trusted() {
                None => (TlsMode::VerifyFull, None),
                file => (TlsMode::VerifyAuthority, file),
            },
            "verify-full" => (TlsMode::VerifyFull, trusted()),
            _ => return Err(AddressError::NotSupported("sslmode")),
        };
        // libpq uses no TLS on a socket, whatever the mode.
        let tls = if host.starts_with('/') {
            TlsMode::Off
        } else {
            tls
        };
        match (bound, tls) {
            (true, TlsMode::Off) => Err(AddressError::NotSupported(
                "channel_binding=require without TLS",
            )),
            // It proves that nobody sits in the middle. The source has no field for it, so the certificate has to.
            (true, _) => Ok((TlsMode::VerifyFull, authority)),
            (false, TlsMode::Off) => Ok((TlsMode::Off, None)),
            (false, tls) => Ok((tls, authority)),
        }
    }
}

/// Off only where the connection does not leave this machine.
pub(super) fn as_the_form_starts(host: &str) -> TlsMode {
    let loopback = host
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.to_canonical().is_loopback());
    if loopback || host.starts_with('/') || host.eq_ignore_ascii_case("localhost") {
        TlsMode::Off
    } else {
        TlsMode::VerifyFull
    }
}

const OPTIONS: AddressError = AddressError::NotSupported("options");

/// The only server option that a source has a field for is a `search_path` with one schema.
fn schema(options: &str) -> Result<Option<String>, AddressError> {
    let mut schema = None;
    let mut words = words(options).into_iter();
    while let Some(word) = words.next() {
        let setting = match word.strip_prefix("--") {
            Some(long) => long.to_owned(),
            None => match word.strip_prefix("-c") {
                Some("") => words.next().unwrap_or_default(),
                Some(rest) => rest.to_owned(),
                None => return Err(OPTIONS),
            },
        };
        match setting.split_once('=') {
            Some((name, value)) if name.replace('-', "_").eq_ignore_ascii_case("search_path") => {
                schema = Some(only_name(value)?);
            }
            _ => return Err(OPTIONS),
        }
    }
    Ok(schema)
}

/// As the server splits them: at spaces, and a backslash protects the next character.
fn words(options: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut characters = options.chars();
    while let Some(c) = characters.next() {
        match c {
            c if is_space(c) => words.extend(word.take()),
            '\\' => word.get_or_insert_default().extend(characters.next()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// A list of schemas as in SQL, which has to hold exactly one.
fn only_name(list: &str) -> Result<String, AddressError> {
    let list = list.trim_matches(is_space);
    let (name, rest) = match list.strip_prefix('"') {
        Some(quoted) => {
            let mut name = String::new();
            let mut rest = quoted;
            loop {
                let (part, after) = rest.split_once('"').ok_or(OPTIONS)?;
                name.push_str(part);
                match after.strip_prefix('"') {
                    Some(after) => rest = after,
                    None => break (name, after),
                }
                name.push('"');
            }
        }
        None => {
            let end = list.find(|c| c == ',' || is_space(c)).unwrap_or(list.len());
            (list[..end].to_ascii_lowercase(), &list[end..])
        }
    };
    if rest.trim_start_matches(is_space).starts_with(',') {
        return Err(AddressError::NotSupported(
            "more than one schema in search_path",
        ));
    }
    // `$user` is the schema that is called like the role, whichever role that is.
    if name.is_empty() || name == "$user" || !rest.is_empty() {
        return Err(OPTIONS);
    }
    Ok(name)
}

/// What C calls a space. Rust's own functions leave out the vertical tab, or know many more.
pub(super) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t'..='\r')
}
