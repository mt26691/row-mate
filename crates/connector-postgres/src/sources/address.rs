//! Takes an address apart, as `fe-connect.c` of libpq does.

use tandem_connector_api::AddressError;

use super::settings::{NOT_UTF_8, SEVERAL_HOSTS, Settings, UNKNOWN, is_space};

/// libpq would go on with a part of a password as the host, the role or the database.
const UNESCAPED: AddressError = AddressError::NotSupported(
    "an @, / or ? inside a name or password. It has to be written as %40, %2F or %3F",
);

pub(super) fn read(address: &str) -> Result<Settings, AddressError> {
    // Ends the text in C, and no parameter can hold it.
    if address.contains('\0') {
        return Err(AddressError::NotUnderstood);
    }
    let url = address.trim();
    let after_scheme = ["postgresql://", "postgres://"]
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme));
    match after_scheme {
        Some(rest) => read_url(rest),
        None => read_pairs(address.trim_start()),
    }
}

fn read_url(rest: &str) -> Result<Settings, AddressError> {
    let mut settings = Settings::default();
    let mut set = |keyword: &str, value: &str| {
        if value.is_empty() {
            return Ok(());
        }
        settings.set(keyword, decode(value)?).map_err(|_| UNKNOWN)
    };

    // An @ behind the first slash does not count.
    let (before, after) = cut(rest, &['@', '/']);
    let rest = match after.strip_prefix('@') {
        Some(after) => {
            let (role, password) = before.split_once(':').unwrap_or((before, ""));
            // Or is this `host:5432?password=…` with an @ in the password? Nobody can tell.
            let maybe_parameters = password
                .split_once('?')
                .is_some_and(|(_, p)| p.contains('='));
            if role.contains('?') || maybe_parameters {
                return Err(UNESCAPED);
            }
            set("user", role)?;
            set("password", password)?;
            after
        }
        None => rest,
    };

    let (host, rest) = match rest.strip_prefix('[') {
        Some(inside) => {
            let (host, rest) = inside.split_once(']').ok_or(AddressError::NotUnderstood)?;
            if host.is_empty() || !(rest.is_empty() || rest.starts_with([':', '/', '?', ','])) {
                return Err(AddressError::NotUnderstood);
            }
            (host, rest)
        }
        None => cut(rest, &[':', '/', '?', ',']),
    };
    let (port, rest) = match rest.strip_prefix(':') {
        Some(rest) => cut(rest, &['/', '?', ',']),
        None => ("", rest),
    };
    let (database, rest) = match rest.strip_prefix('/') {
        Some(rest) => cut(rest, &['?']),
        None => ("", rest),
    };
    if [
        host,
        port,
        database,
        rest.split('?').next().unwrap_or_default(),
    ]
    .iter()
    .any(|part| part.contains('@'))
    {
        return Err(UNESCAPED);
    }
    if rest.starts_with(',') {
        return Err(SEVERAL_HOSTS);
    }
    set("host", host)?;
    set("port", port)?;
    set("dbname", database)?;

    let mut rest = rest.strip_prefix('?').unwrap_or_default();
    while !rest.is_empty() {
        let (pair, others) = rest.split_once('&').unwrap_or((rest, ""));
        let (keyword, value) = pair.split_once('=').ok_or(AddressError::NotUnderstood)?;
        if value.contains('=') {
            return Err(AddressError::NotUnderstood);
        }
        let (keyword, value) = (decode(keyword)?, decode(value)?);
        // As JDBC writes it.
        let known = match (keyword.as_str(), value.as_str()) {
            ("ssl", "true") => settings.set("sslmode", "require".into()),
            _ => settings.set(&keyword, value),
        };
        known.map_err(|_| UNKNOWN)?;
        rest = others;
    }
    Ok(settings)
}

/// Cuts before the first of these characters.
fn cut<'a>(text: &'a str, at: &[char]) -> (&'a str, &'a str) {
    text.split_at(text.find(at).unwrap_or(text.len()))
}

/// Spaces around a value are dropped and those inside refused, as libpq does from version 18 on. Before, they counted.
fn decode(text: &str) -> Result<String, AddressError> {
    let text = text.trim_matches(' ');
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b' ' => return Err(AddressError::NotUnderstood),
            b'%' => {
                let mut digit = || char::from(rest.next()?).to_digit(16);
                match (digit(), digit()) {
                    (Some(high), Some(low)) if high + low > 0 => (high * 16 + low) as u8,
                    _ => return Err(AddressError::NotUnderstood),
                }
            }
            byte => byte,
        });
    }
    String::from_utf8(bytes).map_err(|_| NOT_UTF_8)
}

/// `host=db.example.com user = 'an' …`
fn read_pairs(text: &str) -> Result<Settings, AddressError> {
    let mut settings = Settings::default();
    let (mut any_known, mut any_unknown) = (false, false);
    let mut rest = text.trim_start_matches(is_space);
    while !rest.is_empty() {
        let end = rest.find(|c| c == '=' || is_space(c)).unwrap_or(rest.len());
        let (keyword, after) = rest.split_at(end);
        let after = after
            .trim_start_matches(is_space)
            .strip_prefix('=')
            .ok_or(AddressError::NotUnderstood)?;
        let (value, after) = read_value(after.trim_start_matches(is_space))?;
        match settings.set(keyword, value) {
            Ok(()) => any_known = true,
            Err(_) => any_unknown = true,
        }
        rest = after.trim_start_matches(is_space);
    }
    match (any_known, any_unknown) {
        (true, false) => Ok(settings),
        (true, true) => Err(UNKNOWN),
        // Any text can hold an equals sign.
        (false, _) => Err(AddressError::NotUnderstood),
    }
}

/// Up to the next space, or in single quotes. A backslash protects the next character in both.
fn read_value(text: &str) -> Result<(String, &str), AddressError> {
    let quoted = text.strip_prefix('\'');
    let text = quoted.unwrap_or(text);
    let mut value = String::new();
    let mut characters = text.char_indices();
    while let Some((at, c)) = characters.next() {
        match c {
            '\\' => value.extend(characters.next().map(|(_, c)| c)),
            '\'' if quoted.is_some() => return Ok((value, &text[at + 1..])),
            c if quoted.is_none() && is_space(c) => return Ok((value, &text[at..])),
            c => value.push(c),
        }
    }
    if quoted.is_some() {
        return Err(AddressError::NotUnderstood);
    }
    Ok((value, ""))
}
