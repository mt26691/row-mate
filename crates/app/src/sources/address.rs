//! What of an address may stand on the screen. A password can be anywhere in one, so nothing is shown because it looks
//! harmless, but only because it was built or checked here.

use std::{fmt::Write, net::Ipv6Addr};
use tandem_core::{PostgresConfig, TlsMode};

/// Stands where a password was. Whoever changes the address around it means the same password.
pub const HIDDEN: &str = "••••";

/// The address of a filled form, built from its parts, so nothing else of what was pasted is in it. Reading it again
/// gives the same parts. `hides` is whether there is a password to hide.
pub fn of(config: &PostgresConfig, hides: bool) -> String {
    let PostgresConfig {
        host,
        port,
        database,
        role,
        schema,
        tls,
        authority,
        // No address can say it.
        instance: _,
    } = config;
    let mut address = "postgres://".to_owned();
    if !role.is_empty() || hides {
        address += &escape(role);
        if hides {
            address += ":";
            address += HIDDEN;
        }
        address += "@";
    }
    let mut parameters = Vec::new();
    if host.starts_with('/') {
        parameters.push(("host", host.clone()));
        parameters.push(("port", port.to_string()));
    } else if host.parse::<Ipv6Addr>().is_ok() {
        // Writing to a String cannot fail.
        let _ = write!(address, "[{host}]:{port}");
    } else {
        let _ = write!(address, "{}:{port}", escape(host));
    }
    if !database.is_empty() {
        address += "/";
        address += &escape(database);
    }
    if let Some(schema) = schema {
        // As a value of `options`, where a backslash protects a space, and as an SQL name.
        let name = format!("\"{}\"", schema.replace('"', "\"\""));
        let name = name.replace('\\', "\\\\").replace(' ', "\\ ");
        parameters.push(("options", format!("-csearch_path={name}")));
    }
    if *tls != TlsMode::at_first(host) || authority.is_some() {
        let mode = match tls {
            TlsMode::Off => "disable",
            TlsMode::Encrypt => "require",
            TlsMode::VerifyAuthority => "verify-ca",
            TlsMode::VerifyFull => "verify-full",
        };
        parameters.push(("sslmode", mode.to_owned()));
    }
    if let Some(authority) = authority {
        parameters.push(("sslrootcert", authority.to_string_lossy().into_owned()));
    }
    for (at, (name, value)) in parameters.iter().enumerate() {
        let before = if at == 0 { '?' } else { '&' };
        let _ = write!(address, "{before}{name}={}", escape(value));
    }
    address
}

/// What the human has in the field, without the sign for a hidden password. The flag is whether it was there.
pub fn without_sign(typed: &str) -> (String, bool) {
    let sign = format!(":{HIDDEN}@");
    (typed.replacen(&sign, "@", 1), typed.contains(&sign))
}

/// What may be shown of an address that could not be read: `None` if nobody can say where a password in it ends.
///
/// Refuses more than it has to. Its only mistake would be to show too much.
pub fn safe_to_show(typed: &str) -> Option<String> {
    let typed = typed.trim();
    // Also those of other databases and drivers, since they are what is pasted here by mistake.
    let (scheme, rest) = typed.split_once("://")?;
    let name = scheme.strip_prefix("jdbc:").unwrap_or(scheme);
    if !name
        .chars()
        .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '+'))
    {
        return None;
    }
    // The last one, because a password may hold an @ that should have been escaped.
    let (who, place) = match rest.rsplit_once('@') {
        Some((who, place)) => (Some(who), place),
        None => (None, rest),
    };
    let who = match who {
        None => String::new(),
        Some(who) => {
            let (role, password) = who.split_once(':').map_or((who, ""), |(r, p)| (r, p));
            if !role.chars().all(is_plain) {
                return None;
            }
            match password {
                "" => format!("{role}@"),
                _ => format!("{role}:{HIDDEN}@"),
            }
        }
    };
    // A parameter can be a password, and its name can be escaped.
    let (server, parameters) = place.split_once('?').unwrap_or((place, ""));
    let (hosts, database) = server.split_once('/').unwrap_or((server, ""));
    let port_is_one = |host: &str| match host.split_once(':') {
        Some((host, port)) => {
            host.chars().all(is_plain)
                && port.len() <= 5
                && port.bytes().all(|b| b.is_ascii_digit())
        }
        None => host.chars().all(is_plain),
    };
    let fine = parameters.is_empty()
        && hosts.split(',').all(port_is_one)
        && database.chars().all(is_plain);
    fine.then(|| format!("{scheme}://{who}{server}"))
}

fn is_plain(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '.' | '_' | '~')
}

/// Letters of any language stay readable. libpq takes them as they are.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if is_plain(c) || c == '/' && text.starts_with('/') {
            escaped.push(c);
        } else {
            let mut bytes = [0; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                let _ = write!(escaped, "%{byte:02X}");
            }
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(change: impl FnOnce(&mut PostgresConfig)) -> PostgresConfig {
        let mut config = PostgresConfig {
            host: "replica-2.db.example.com".into(),
            port: 5432,
            database: "billing".into(),
            role: "linh_ro".into(),
            schema: None,
            tls: TlsMode::VerifyFull,
            authority: None,
            instance: None,
        };
        change(&mut config);
        config
    }

    #[test]
    fn a_password_that_was_read_is_a_sign_in_the_address() {
        let shown = of(&config(|_| {}), true);
        assert_eq!(
            shown,
            "postgres://linh_ro:••••@replica-2.db.example.com:5432/billing"
        );
        let (again, hidden) = without_sign(&shown);
        assert_eq!(
            again,
            "postgres://linh_ro@replica-2.db.example.com:5432/billing"
        );
        assert!(hidden);
    }

    #[test]
    fn an_address_says_everything_that_was_read() {
        let cases = [
            (
                config(|_| {}),
                "postgres://linh_ro@replica-2.db.example.com:5432/billing",
            ),
            (
                config(|c| {
                    c.role = "chị hằng@kế toán".into();
                    c.database = "sổ/cái".into();
                }),
                "postgres://chị%20hằng%40kế%20toán@replica-2.db.example.com:5432/sổ%2Fcái",
            ),
            (
                config(|c| {
                    c.host = "/var/run/postgresql".into();
                    c.tls = TlsMode::Off;
                }),
                "postgres://linh_ro@/billing?host=/var/run/postgresql&port=5432",
            ),
            (
                config(|c| {
                    c.host = "::1".into();
                    c.tls = TlsMode::Off;
                }),
                "postgres://linh_ro@[::1]:5432/billing",
            ),
            (
                config(|c| {
                    c.tls = TlsMode::VerifyAuthority;
                    c.authority = Some("/etc/ssl/db.pem".into());
                }),
                "postgres://linh_ro@replica-2.db.example.com:5432/billing\
                 ?sslmode=verify-ca&sslrootcert=/etc/ssl/db.pem",
            ),
            (
                config(|c| c.schema = Some("audit".into())),
                "postgres://linh_ro@replica-2.db.example.com:5432/billing\
                 ?options=-csearch_path%3D%22audit%22",
            ),
        ];
        for (config, expected) in cases {
            assert_eq!(of(&config, false), expected);
        }
    }

    #[test]
    fn what_could_not_be_read_keeps_everything_but_the_password() {
        let cases = [
            (
                "postgres://linh@db-1,db-2/billing",
                "postgres://linh@db-1,db-2/billing",
            ),
            (
                "postgresql://linh:geheim@db-1:5432,db-2/billing",
                "postgresql://linh:••••@db-1:5432,db-2/billing",
            ),
            (
                "postgres://linh:ge/h@e?im@db-1/billing",
                "postgres://linh:••••@db-1/billing",
            ),
        ];
        for (typed, shown) in cases {
            assert_eq!(safe_to_show(typed).as_deref(), Some(shown));
        }
    }

    #[test]
    fn what_might_hold_a_password_in_an_odd_place_is_not_shown_at_all() {
        let odd = [
            "geheim",
            "host=db-1 password=geheim",
            "postgres://linh:geheim",
            "postgres://linh:geheim/billing",
            "postgres://linh%3Ageheim@db-1/billing",
            "postgres://linh/geheim@db-1/billing",
            "postgres://db-1/billing?password=geheim",
            "postgres://db-1/billing?pass%77ord=geheim",
            "postgres://db-1/billing?password=ge@heim",
            "postgres://linh@db-1:geheim/billing",
            "postgres://linh@db-1:5432:geheim/billing",
            "postgres://linh@db-1/bil%3Ageheim",
            "geheim://linh@example.com:geheim",
            "Ge heim://linh@example.com",
        ];
        for typed in odd {
            assert_eq!(safe_to_show(typed), None, "{typed}");
        }
    }
}
