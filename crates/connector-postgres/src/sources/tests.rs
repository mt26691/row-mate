use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use tandem_connector_api::{
    AddressError, FoundSources, IgnoredFile, IgnoredWhy, PostgresConfig, Secret, SourceConfig,
    SourceDraft, TlsMode,
};

use super::{FoundPassword, Places, find_sources, look_up_password, read_address};

/// Stands for a password wherever one can be. Nothing but a [`Secret`] may show it.
const MARKER: &str = "marker7Qx";

/// A home folder of its own, so that no test sees the files of the machine.
pub(super) struct Home {
    pub folder: PathBuf,
}

impl Home {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "tandem-sources-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self { folder }
    }

    pub fn places(&self) -> Places {
        self.places_with(&[])
    }

    pub fn places_with(&self, variables: &[(&str, PathBuf)]) -> Places {
        Places::new(Some(self.folder.clone()), |name| {
            let (_, value) = variables.iter().find(|(known, _)| *known == name)?;
            Some(value.clone().into_os_string())
        })
    }

    pub fn write(&self, name: &str, mode: u32, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
        path
    }

    pub fn passwords(&self, text: impl AsRef<[u8]>) -> PathBuf {
        self.write(".pgpass", 0o600, text)
    }

    pub fn services(&self, text: impl AsRef<[u8]>) -> PathBuf {
        self.write(".pg_service.conf", 0o644, text)
    }

    fn read(&self, address: &str) -> Result<SourceDraft, AddressError> {
        read_address(address, &self.places())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

pub(super) fn config(draft: &SourceDraft) -> &PostgresConfig {
    let SourceConfig::Postgres(config) = &draft.config else {
        panic!("not PostgreSQL")
    };
    config
}

fn remote(host: &str, database: &str, role: &str) -> PostgresConfig {
    PostgresConfig {
        host: host.into(),
        port: 5432,
        database: database.into(),
        role: role.into(),
        schema: None,
        tls: TlsMode::VerifyFull,
        authority: None,
        instance: None,
    }
}

fn read(address: &str) -> PostgresConfig {
    let draft = Home::new().read(address).unwrap();
    config(&draft).clone()
}

fn refusal(address: &str) -> AddressError {
    Home::new().read(address).unwrap_err()
}

fn password(address: &str) -> Option<String> {
    let draft = Home::new().read(address).unwrap();
    draft.password.map(|password| password.expose().to_owned())
}

async fn find(home: &Home) -> FoundSources {
    find_sources(home.places()).await
}

fn names(found: &FoundSources) -> Vec<&str> {
    found.sources.iter().map(|s| s.name.as_str()).collect()
}

async fn look_up(home: &Home, to: &PostgresConfig) -> Option<String> {
    let found = look_up_password(to, home.places()).await;
    assert_eq!(found.ignored, None);
    found.password.map(|password| password.expose().to_owned())
}

fn percent(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

fn backslashes(text: &str, before: &[char]) -> String {
    text.chars()
        .flat_map(|c| before.contains(&c).then_some('\\').into_iter().chain([c]))
        .collect()
}

// All ways lead to the same source.

#[tokio::test]
async fn src_1_url_password_file_and_service_file_give_the_source_of_the_form() {
    let of_the_form = PostgresConfig {
        port: 6543,
        ..remote(
            "máy-chủ.example.com",
            r#"đơn hàng: 50% 'x' \ "y" /?#&=@*[1]"#,
            r"người:dùng\@vận+hành",
        )
    };
    let secret = r#"mật khẩu:\ '"/?#&=@% *"#;
    let PostgresConfig {
        host,
        port,
        database,
        role,
        ..
    } = &of_the_form;

    let home = Home::new();
    let (b, q) = ([':', '\\'], ['\'', '\\']);
    home.passwords(format!(
        "{}:{port}:{}:{}:{}\n",
        backslashes(host, &b),
        backslashes(database, &b),
        backslashes(role, &b),
        backslashes(secret, &b),
    ));
    home.services(format!(
        "[kho]\nhost={host}\nport={port}\ndbname={database}\nuser={role}\npassword={secret}\n"
    ));

    let addresses = [
        format!(
            "postgresql://{}:{}@{}:{port}/{}",
            percent(role),
            percent(secret),
            percent(host),
            percent(database)
        ),
        format!(
            "postgres:///?host={}&port={port}&user={}&dbname={}&password={}",
            percent(host),
            percent(role),
            percent(database),
            percent(secret),
        ),
        format!(
            "host='{}' port={port} dbname = '{}' user='{}' password='{}'",
            backslashes(host, &q),
            backslashes(database, &q),
            backslashes(role, &q),
            backslashes(secret, &q),
        ),
        "service=kho".into(),
        "postgres://?service=kho".into(),
    ];
    for address in addresses {
        let draft = home.read(&address).unwrap();
        assert_eq!(config(&draft), &of_the_form, "{address}");
        assert_eq!(draft.password, Some(Secret::new(secret)), "{address}");
    }

    let found = find(&home).await;
    assert_eq!(found.ignored, []);
    let [of_passwords, of_services] = &found.sources[..] else {
        panic!("one from each file, not {:?}", names(&found));
    };
    assert_eq!(config(&of_passwords.draft), &of_the_form);
    assert_eq!(config(&of_services.draft), &of_the_form);
    assert_eq!(
        of_passwords.draft.password, None,
        "a password in .pgpass stays there"
    );
    assert_eq!(of_services.draft.password, Some(Secret::new(secret)));
    assert_eq!(look_up(&home, &of_the_form).await.as_deref(), Some(secret));
}

// Addresses. What `psql` makes of the same ones is in `psql.rs`.

#[test]
fn what_an_address_does_not_name_is_left_to_the_human() {
    assert_eq!(read("postgres://"), remote("", "", ""));
    assert_eq!(
        read("postgresql://db.example.com"),
        remote("db.example.com", "", "")
    );
    assert_eq!(read("postgres:///checkout"), remote("", "checkout", ""));
    assert_eq!(
        read("postgres://an@/checkout"),
        remote("", "checkout", "an")
    );
    assert_eq!(read("user=an"), remote("", "", "an"));
    assert_eq!(password("postgres://an@db.example.com"), None);
    assert_eq!(password("postgres://an:@db.example.com"), None);
}

#[test]
fn spaces_around_a_pasted_address_do_not_matter() {
    let expected = remote("db.example.com", "checkout", "an");
    for address in [
        "\n  postgres://an@db.example.com/checkout \r\n",
        " host=db.example.com  user = an\n dbname=\tcheckout\n",
    ] {
        assert_eq!(read(address), expected);
    }
}

#[test]
fn other_text_is_not_an_address() {
    for text in [
        "",
        " \n",
        "db.example.com",
        "https://example.com/?host=1",
        "mysql://an@db.example.com/checkout",
        "jdbc:postgresql://db.example.com/checkout",
        "SELECT * FROM orders WHERE id = 1",
        "DATABASE_URL=postgres://an@db.example.com/checkout",
        "host",
        "host=db.example.com user",
        "host=db.example.com dbname='checkout",
        "postgres://[::1/checkout",
        "postgres://[]/checkout",
        "postgres://[::1]5432/checkout",
        "postgres://db.example.com:port/checkout",
        "postgres://db.example.com:0/checkout",
        "postgres://db.example.com:65536/checkout",
        "postgres://db.example.com/%",
        "postgres://db.example.com/%zz",
        "postgres://db.example.com/%00",
        "postgres://db.example.com/a\0b",
        "postgres://db.example.com/a b",
        "postgres://db.example.com/?sslmode",
        "postgres://db.example.com/?options=-c a=b",
        "postgres://db.example.com/?&port=1",
    ] {
        assert_eq!(refusal(text), AddressError::NotUnderstood, "{text}");
    }
}

#[test]
fn what_we_cannot_do_is_refused_by_name() {
    for (address, part) in [
        ("postgres://a,b/db", "more than one host"),
        ("postgres://a:1,b:2/db", "more than one host"),
        ("postgres://a%2Cb/db", "more than one host"),
        ("host=a port=1,2", "more than one host"),
        ("hostaddr=192.0.2.1,192.0.2.2", "more than one host"),
        ("host=a hostaddr=192.0.2.1", "hostaddr beside host"),
        ("host=@name", "a socket that is not in a folder"),
        ("postgres://a/%ff", "text that is not UTF-8"),
        (
            "postgres://a/?schema=app",
            "a parameter that PostgreSQL does not know",
        ),
        (
            "host=a schema=app",
            "a parameter that PostgreSQL does not know",
        ),
        ("postgres://a/?sslmode=REQUIRE", "sslmode"),
        ("postgres://a/?sslcert=/c.pem&sslkey=/k.pem", "sslcert"),
        ("postgres://a/?sslcrl=/c.pem", "sslcrl"),
        ("postgres://a/?sslnegotiation=direct", "sslnegotiation"),
        (
            "postgres://a/?ssl_min_protocol_version=TLSv1.3",
            "ssl_min_protocol_version",
        ),
        ("postgres://a/?require_auth=scram-sha-256", "require_auth"),
        ("postgres://a/?requirepeer=postgres", "requirepeer"),
        ("postgres://a/?gssencmode=require", "gssencmode"),
        (
            "postgres://a/?target_session_attrs=standby",
            "target_session_attrs",
        ),
        ("postgres://a/?replication=database", "replication"),
        ("postgres://a/?passfile=/other", "passfile"),
        (
            "postgres://a/?options=-c%20statement_timeout%3D5s",
            "options",
        ),
        ("options=endpoint=ep-1 host=a", "options"),
        (
            "options='-c search_path=a,b' host=a",
            "more than one schema in search_path",
        ),
    ] {
        assert_eq!(
            refusal(address),
            AddressError::NotSupported(part),
            "{address}"
        );
    }
}

#[test]
fn what_changes_neither_server_nor_safety_is_ignored() {
    let harmless = "application_name=x&fallback_application_name=x&connect_timeout=10&keepalives=0\
        &keepalives_idle=1&keepalives_interval=1&keepalives_count=1&tcp_user_timeout=1\
        &client_encoding=LATIN1&sslcompression=1&sslkeylogfile=/x&target_session_attrs=any\
        &load_balance_hosts=disable&gssencmode=prefer&gssdelegation=0&krbsrvname=postgres\
        &sslnegotiation=postgres&sslsni=1&sslcertmode=allow&channel_binding=prefer\
        &ssl_min_protocol_version=TLSv1.2&ssl_max_protocol_version=TLSv1.3\
        &min_protocol_version=3.0&max_protocol_version=latest&replication=false&sslcert=&options=";
    let address = format!("postgres://an@db.example.com/checkout?{harmless}");
    assert_eq!(read(&address), remote("db.example.com", "checkout", "an"));
}

#[test]
fn a_default_schema_comes_from_the_options() {
    let schema = |options: &str| {
        let options = backslashes(options, &['\'', '\\']);
        let draft = Home::new().read(&format!("host=a options='{options}'"));
        draft.map(|draft| config(&draft).schema.clone().unwrap())
    };
    assert_eq!(schema("-c search_path=app").unwrap(), "app");
    assert_eq!(schema(" -csearch_path=App ").unwrap(), "app");
    assert_eq!(schema("--search-path=app").unwrap(), "app");
    assert_eq!(
        schema(r#"-c search_path="Đơn\ ""Hàng""""#).unwrap(),
        "Đơn \"Hàng\""
    );
    assert_eq!(schema("-c search_path=a -c search_path=b").unwrap(), "b");
    for other in [
        r#"-c search_path="$user""#,
        r#"-c search_path="a"#,
        "-c search_path=",
        "-c search_path=a\\ b",
        "-c",
        "search_path=app",
        "-c search_path=app -c work_mem=1GB",
    ] {
        assert_eq!(
            schema(other),
            Err(AddressError::NotSupported("options")),
            "{other}"
        );
    }
}

// TLS.

#[test]
fn tls_is_never_weaker_than_the_address_says() {
    use TlsMode::{Encrypt, Off, VerifyAuthority, VerifyFull};
    let file = || Some(PathBuf::from("/ca.pem"));
    for (host, parameters, expected, authority) in [
        // Nothing said: as the form starts.
        ("db.example.com", "", VerifyFull, None),
        ("localhost", "", Off, None),
        ("LOCALHOST", "", Off, None),
        ("127.0.0.1", "", Off, None),
        ("[::1]", "", Off, None),
        ("%2Ftmp", "", Off, None),
        ("localhost.example.com", "", VerifyFull, None),
        ("[fe80::1%25eth0]", "", VerifyFull, None),
        // These two promise nothing, and `prefer` is what `psql` does when nothing is said.
        ("db.example.com", "sslmode=prefer", VerifyFull, None),
        ("db.example.com", "sslmode=allow", VerifyFull, None),
        ("localhost", "sslmode=prefer", Off, None),
        // Said.
        ("db.example.com", "sslmode=disable", Off, None),
        ("db.example.com", "sslmode=require", Encrypt, None),
        ("localhost", "sslmode=require", Encrypt, None),
        ("db.example.com", "ssl=true", Encrypt, None),
        ("db.example.com", "requiressl=1", Encrypt, None),
        ("db.example.com", "requiressl=0", VerifyFull, None),
        ("db.example.com", "sslmode=verify-full", VerifyFull, None),
        ("localhost", "sslmode=verify-full", VerifyFull, None),
        // `psql` has no certificate to check with and refuses. Any authority of the system would be too weak.
        ("db.example.com", "sslmode=verify-ca", VerifyFull, None),
        // A certificate turns `require` into `verify-ca`, as in `psql`.
        (
            "db.example.com",
            "sslmode=require&sslrootcert=/ca.pem",
            VerifyAuthority,
            file(),
        ),
        (
            "db.example.com",
            "sslmode=verify-ca&sslrootcert=/ca.pem",
            VerifyAuthority,
            file(),
        ),
        (
            "db.example.com",
            "sslmode=verify-full&sslrootcert=/ca.pem",
            VerifyFull,
            file(),
        ),
        ("db.example.com", "sslrootcert=/ca.pem", VerifyFull, file()),
        ("localhost", "sslrootcert=/ca.pem", VerifyFull, file()),
        (
            "localhost",
            "sslmode=prefer&sslrootcert=/ca.pem",
            VerifyFull,
            file(),
        ),
        (
            "db.example.com",
            "sslmode=disable&sslrootcert=/ca.pem",
            Off,
            None,
        ),
        ("localhost", "sslrootcert=system", VerifyFull, None),
        // We cannot demand channel binding. Checking the certificate stops the same attack.
        (
            "db.example.com",
            "sslmode=require&channel_binding=require",
            VerifyFull,
            None,
        ),
        ("localhost", "channel_binding=require", VerifyFull, None),
        // A socket has no TLS, whatever the address says.
        (
            "%2Ftmp",
            "sslmode=verify-full&sslrootcert=/ca.pem",
            Off,
            None,
        ),
    ] {
        let address = format!("postgres://{host}/db?{parameters}");
        let config = read(&address);
        assert_eq!(
            (config.tls, config.authority),
            (expected, authority),
            "{address}"
        );
    }
    for (parameters, part) in [
        (
            "sslmode=require&sslrootcert=system",
            "sslrootcert=system without sslmode=verify-full",
        ),
        (
            "sslmode=disable&channel_binding=require",
            "channel_binding=require without TLS",
        ),
        (
            "sslmode=require&sslrootcert=ca.pem",
            "sslrootcert without its full path",
        ),
        ("sslrootcert=~/ca.pem", "sslrootcert without its full path"),
    ] {
        let address = format!("postgres://db.example.com/db?{parameters}");
        assert_eq!(
            refusal(&address),
            AddressError::NotSupported(part),
            "{address}"
        );
    }
}

#[test]
fn the_certificate_that_psql_trusts_on_this_machine_counts() {
    let home = Home::new();
    let file = home.write(".postgresql/root.crt", 0o644, "");
    for (mode, tls) in [
        ("require", TlsMode::VerifyAuthority),
        ("verify-ca", TlsMode::VerifyAuthority),
        ("verify-full", TlsMode::VerifyFull),
    ] {
        let draft = home.read(&format!("host=db.example.com sslmode={mode}"));
        let draft = draft.unwrap();
        assert_eq!(config(&draft).tls, tls);
        assert_eq!(config(&draft).authority.as_ref(), Some(&file));
    }
}

// Passwords in addresses.

#[test]
fn a_password_ends_up_nowhere_but_in_its_field() {
    let home = Home::new();
    home.services("[kho]\nhost=db.example.com\n");
    for address in [
        "postgres://an:SECRET@db.example.com/checkout",
        "postgres://:SECRET@db.example.com",
        "postgres://an:a:SECRET@db.example.com",
        "postgres://an:a?SECRET@db.example.com",
        "postgres://an:[SECRET]@db.example.com",
        "postgres://an@db.example.com?password=SECRET",
        "postgres://an@db.example.com?service=kho&password=SECRET",
        "host=db.example.com password=SECRET",
        "password='SECRET' service=kho",
    ] {
        let draft = home.read(&address.replace("SECRET", MARKER)).unwrap();
        let config = config(&draft);
        for field in [&config.host, &config.database, &config.role] {
            assert!(!field.contains(MARKER), "{address}");
        }
        assert!(draft.password.as_ref().unwrap().expose().contains(MARKER));
        assert!(!format!("{draft:?}").contains(MARKER), "{address}");
    }
}

/// `psql` takes each of these apart in the wrong place, and a part of the password becomes a host, a role or a
/// database. Those are shown, stored and logged like names.
#[test]
fn a_password_that_was_not_escaped_is_refused() {
    const UNESCAPED: &str =
        "an @, / or ? inside a name or password. It has to be written as %40, %2F or %3F";
    for address in [
        "postgres://an:p@SECRET@db.example.com/checkout",
        "postgres://an:p@1:SECRET@db.example.com/checkout",
        "postgres://an:p@x/SECRET@db.example.com/checkout",
        "postgres://an:12/SECRET@db.example.com/checkout",
        "postgres://db.example.com?password=SECRET@x",
        "postgres://db.example.com:5432?password=p@SECRET",
    ] {
        let address = address.replace("SECRET", MARKER);
        assert_eq!(
            refusal(&address),
            AddressError::NotSupported(UNESCAPED),
            "{address}"
        );
    }
}

/// Every address here holds the marker as a password. Each one is damaged at each place in many ways, and whatever
/// comes of that, no message and no `Debug` output may show the marker.
#[test]
fn no_damaged_address_shows_its_password() {
    let home = Home::new();
    home.services("[kho]\nhost=db.example.com\n");
    let places = home.places();
    let damage = [
        "",
        "@",
        ":",
        "/",
        "?",
        "&",
        "=",
        "%",
        "%4",
        "%40",
        "%00",
        "%ff",
        "[",
        "]",
        ",",
        "'",
        "\\",
        " ",
        "\n",
        "\0",
        "#",
        "1",
        "ư",
        "password=",
        "://",
    ];
    for address in [
        "postgres://an:SECRET@db.example.com:5432/checkout?sslmode=require",
        "postgresql://an:SECRET@[::1]/?options=-csearch_path%3Da&application_name=x",
        "postgres:///checkout?password=SECRET&user=an&service=kho",
        "host=a password='SECRET' sslpassword=SECRET sslmode=disable",
        "password = SECRET service=kho port=5432",
    ] {
        let address = address.replace("SECRET", MARKER);
        for at in 0..address.len() {
            for piece in damage {
                let (before, after) = address.split_at(at);
                let without_one = after.get(1..).unwrap_or_default();
                for text in [
                    format!("{before}{piece}{after}"),
                    format!("{before}{piece}{without_one}"),
                ] {
                    let said = match read_address(&text, &places) {
                        Ok(draft) => format!("{draft:?}"),
                        Err(error) => format!("{error} {error:?}"),
                    };
                    assert!(!said.contains(MARKER), "{text} gives {said}");
                }
            }
        }
    }
}

// The password file.

#[tokio::test]
async fn the_first_line_that_fits_gives_the_password() {
    let to = remote("db.example.com", "checkout", "an");
    for (file, expected) in [
        ("", None),
        ("db.example.com:5432:checkout:an:yes", Some("yes")),
        ("db.example.com:5432:checkout:an:yes\r\n", Some("yes")),
        (
            "other:5432:checkout:an:no\n*:*:*:*:yes\ndb.example.com:5432:checkout:an:no\n",
            Some("yes"),
        ),
        (
            "#db.example.com:5432:checkout:an:no\n\n\n*:*:*:an:yes",
            Some("yes"),
        ),
        (
            " #\n:\n::::\ndb.example.com:5432:checkout:an\n*:*:*:*:yes",
            Some("yes"),
        ),
        (
            "db.example.com:5433:checkout:an:no\nDB.example.com:5432:checkout:an:no\n",
            None,
        ),
        ("db*:5432:checkout:an:no\n\\*:*:*:*:no\n**:*:*:*:no\n", None),
        (
            "db.example.com:5432:checkout:an:a\\:b\\\\c\\d:no",
            Some("a:b\\cd"),
        ),
        ("db.example.com:5432:checkout:an:end\\", Some("end\\")),
        ("db.example.com:5432:checkout:an: a b \n", Some(" a b ")),
        ("db.example.com:5432:check\\out:\\a\\n:yes", Some("yes")),
        ("*:*:*:*:#yes", Some("#yes")),
        // The first line that fits ends the search, also when it has nothing to give.
        ("db.example.com:5432:checkout:an:\n*:*:*:*:no\n", None),
    ] {
        let home = Home::new();
        home.passwords(file);
        assert_eq!(look_up(&home, &to).await.as_deref(), expected, "{file:?}");
    }
}

#[tokio::test]
async fn localhost_also_stands_for_the_usual_socket_folders() {
    let home = Home::new();
    home.passwords("localhost:5432:*:an:yes\n/srv/sockets:5432:*:an:own\n\\:\\:1:5432:*:an:six\n");
    let mut to = remote("", "checkout", "an");
    for (host, expected) in [
        ("localhost", Some("yes")),
        ("/tmp", Some("yes")),
        ("/var/run/postgresql", Some("yes")),
        ("/run/postgresql", Some("yes")),
        ("/srv/sockets", Some("own")),
        // Anyone could have made this folder, so it does not get the password of localhost. Neither does `psql` send it.
        ("/tmp/other", None),
        ("127.0.0.1", None),
        ("::1", Some("six")),
    ] {
        to.host = host.into();
        assert_eq!(look_up(&home, &to).await.as_deref(), expected, "{host}");
    }
}

#[tokio::test]
async fn a_form_that_is_not_filled_in_has_no_password() {
    let home = Home::new();
    home.passwords("*:*:*:*:no\n");
    for to in [
        remote("", "checkout", "an"),
        remote("db.example.com", "", "an"),
        remote("db.example.com", "checkout", ""),
    ] {
        assert_eq!(look_up(&home, &to).await, None);
    }
}

#[tokio::test]
async fn a_password_file_that_others_can_read_is_not_used_and_named() {
    let to = remote("db.example.com", "checkout", "an");
    for mode in [0o640, 0o604, 0o620, 0o601, 0o644] {
        let home = Home::new();
        let path = home.write(".pgpass", mode, "db.example.com:5432:checkout:an:no\n");
        let ignored = IgnoredFile {
            path,
            why: IgnoredWhy::OthersCanRead,
        };
        let found = find(&home).await;
        assert_eq!(found.sources, []);
        assert_eq!(found.ignored, std::slice::from_ref(&ignored));
        let looked_up = look_up_password(&to, home.places()).await;
        assert_eq!(
            looked_up,
            FoundPassword {
                password: None,
                ignored: Some(ignored)
            }
        );
    }
}

#[tokio::test]
async fn files_that_do_not_exist_are_normal() {
    let to = remote("db.example.com", "checkout", "an");
    let nothing = FoundSources {
        sources: Vec::new(),
        ignored: Vec::new(),
    };
    let home = Home::new();
    assert_eq!(find(&home).await, nothing);
    assert_eq!(look_up(&home, &to).await, None);

    let missing = home.folder.join("missing/file");
    let below_a_file = home.write("file", 0o600, "").join("below");
    let places = home.places_with(&[
        ("PGPASSFILE", missing.clone()),
        ("PGSERVICEFILE", below_a_file),
        ("PGSYSCONFDIR", missing),
    ]);
    assert_eq!(find_sources(places).await, nothing);

    let homeless = Places::new(None, |_| None);
    assert_eq!(find_sources(homeless.clone()).await, nothing);
    assert_eq!(look_up_password(&to, homeless).await.password, None);
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_named() {
    type Break = fn(&PathBuf);
    let mut ways: Vec<Break> = vec![
        |path| fs::create_dir(path).unwrap(),
        |path| symlink(path, path).unwrap(),
        // Opening it would wait for someone who writes.
        |path| assert!(Command::new("mkfifo").arg(path).status().unwrap().success()),
        |path| {
            let file = fs::File::create(path).unwrap();
            file.set_permissions(Permissions::from_mode(0o600)).unwrap();
            file.set_len(1 << 30).unwrap();
        },
    ];
    let locked = |path: &PathBuf| {
        fs::write(path, "").unwrap();
        fs::set_permissions(path, Permissions::from_mode(0o000)).unwrap();
    };
    let home = Home::new();
    let probe = home.folder.join("probe");
    locked(&probe);
    // Root may read it all the same.
    if fs::File::open(probe).is_err() {
        ways.push(locked);
    }
    for way in ways {
        let home = Home::new();
        let files = [".pgpass", ".pg_service.conf"].map(|name| home.folder.join(name));
        files.iter().for_each(way);
        let ignored = files.map(|path| IgnoredFile {
            path,
            why: IgnoredWhy::NotReadable,
        });
        let found = find(&home).await;
        assert_eq!(found.ignored, ignored);
        assert_eq!(found.sources, []);
        let to = remote("db.example.com", "checkout", "an");
        let looked_up = look_up_password(&to, home.places()).await;
        assert_eq!(looked_up.ignored.as_ref(), Some(&ignored[0]));
        assert_eq!(
            home.read("service=kho"),
            Err(AddressError::NotSupported(
                "a service from a file that cannot be read"
            ))
        );
    }
}

#[tokio::test]
async fn a_password_that_is_not_utf_8_is_said_and_does_not_hide_the_others() {
    let home = Home::new();
    let path = home.passwords(
        b"a.example.com:5432:db:an:\xff\nb.example.com:5432:db:an:yes\n\xff:1:\xfe:\0:\n",
    );
    let found = look_up_password(&remote("a.example.com", "db", "an"), home.places()).await;
    assert_eq!(found.password, None);
    assert_eq!(
        found.ignored,
        Some(IgnoredFile {
            path,
            why: IgnoredWhy::NotReadable
        })
    );
    let other = remote("b.example.com", "db", "an");
    assert_eq!(look_up(&home, &other).await.as_deref(), Some("yes"));
    assert_eq!(
        names(&find(&home).await),
        ["a.example.com / db", "b.example.com / db"]
    );
}

#[tokio::test]
async fn a_large_file_with_strange_bytes_is_read() {
    let home = Home::new();
    let mut text: Vec<u8> = (0..4_000_000_u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    text.extend_from_slice(b"\ndb.example.com:5432:checkout:an:yes\n");
    home.passwords(&text);
    text.extend_from_slice(b"\n[kho]\nhost=db.example.com");
    home.services(&text);
    let to = remote("db.example.com", "checkout", "an");
    assert!(names(&find(&home).await).ends_with(&["service “kho”"]));
    assert!(names(&find(&home).await).contains(&"db.example.com / checkout"));
    assert_eq!(look_up(&home, &to).await.as_deref(), Some("yes"));
}

#[tokio::test]
async fn sources_in_the_password_file_are_offered_without_their_password() {
    let home = Home::new();
    home.passwords(format!(
        "# staging:5432:old:an:{MARKER}\n\
         replica-1.example.com:5432:checkout:an:{MARKER}\n\
         localhost:5433:checkout_dev:an:{MARKER}\n\
         replica-1.example.com:5432:checkout:an:{MARKER}2\n\
         replica-1.example.com:5432:checkout:bình:{MARKER}\n\
         replica-2.example.com:*:*:an:{MARKER}\n\
         \\:\\:1:5432:*:*:{MARKER}\n\
         *:*:*:an:{MARKER}\n\
         too.short:5432:checkout:an\n\
         bad.port:http:checkout:an:{MARKER}\n"
    ));
    let found = find(&home).await;
    assert_eq!(
        names(&found),
        [
            "replica-1.example.com / checkout as an",
            "localhost:5433 / checkout_dev",
            "replica-1.example.com / checkout as bình",
            "replica-2.example.com",
            "[::1]",
        ]
    );
    assert!(
        found
            .sources
            .iter()
            .all(|s| s.place == "~/.pgpass" && s.draft.password.is_none())
    );
    let configs: Vec<_> = found
        .sources
        .iter()
        .map(|s| config(&s.draft).clone())
        .collect();
    assert_eq!(configs[3], remote("replica-2.example.com", "", "an"));
    assert_eq!(
        configs[4],
        PostgresConfig {
            tls: TlsMode::Off,
            ..remote("::1", "", "")
        }
    );
    assert!(!format!("{found:?}").contains(MARKER));
}

#[tokio::test]
async fn pgpassfile_names_another_file() {
    let home = Home::new();
    home.passwords("*:*:*:*:no\n");
    let other = home.write(
        "my/passwords",
        0o600,
        "db.example.com:5432:checkout:an:yes\n",
    );
    let to = remote("db.example.com", "checkout", "an");
    let places = home.places_with(&[("PGPASSFILE", other)]);
    let found = look_up_password(&to, places.clone()).await;
    assert_eq!(found.password, Some(Secret::new("yes")));
    assert_eq!(
        find_sources(places).await.sources[0].place,
        "~/my/passwords"
    );

    let places = home.places_with(&[("PGPASSFILE", PathBuf::new())]);
    let found = look_up_password(&to, places).await;
    assert_eq!(
        found.password,
        Some(Secret::new("no")),
        "empty counts as not set"
    );
}

// The service file.

#[tokio::test]
async fn services_of_the_user_come_before_those_of_the_system() {
    let home = Home::new();
    home.services(
        "host=ignored\n# comment\n  [staging] trailing text\n\thost=one.example.com  \nuser=an\nuser=later\n\n\
         [empty]\n[staging]\nhost=two.example.com\n[no end\nhost=three.example.com\n",
    );
    home.write(
        "etc/pg_service.conf",
        0o644,
        "[staging]\nhost=four.example.com\n[system]\nhost=five.example.com\nport=6000",
    );
    let places = home.places_with(&[("PGSYSCONFDIR", home.folder.join("etc"))]);
    let host = |address: &str| {
        let draft = read_address(address, &places);
        draft.map(|draft| config(&draft).clone())
    };
    assert_eq!(
        host("service=staging").unwrap(),
        remote("one.example.com", "", "an")
    );
    assert_eq!(host("service=system").unwrap().port, 6000);
    assert_eq!(host("service=empty").unwrap(), remote("", "", ""));
    for missing in [
        "service=Staging",
        "service=stag",
        "service='no end'",
        "postgres://?service=x",
    ] {
        let error =
            AddressError::NotSupported("a service that no service file on this machine names");
        assert_eq!(host(missing), Err(error), "{missing}");
    }

    let found = find_sources(places.clone()).await;
    assert_eq!(
        names(&found),
        ["service “staging”", "service “empty”", "service “system”"]
    );
    assert_eq!(
        config(&found.sources[0].draft),
        &host("service=staging").unwrap()
    );
    let place = |at: usize| found.sources[at].place.as_str();
    assert_eq!(
        (place(0), place(2)),
        ("~/.pg_service.conf", "~/etc/pg_service.conf")
    );
}

#[test]
fn an_address_wins_over_its_service() {
    let home = Home::new();
    home.services(
        "[kho]\nhost=db.example.com\nport=6000\ndbname=kho\nsslmode=require\npassword=no\n",
    );
    let draft = home
        .read("postgres://an:yes@/?service=kho&port=7000")
        .unwrap();
    let expected = PostgresConfig {
        port: 7000,
        tls: TlsMode::Encrypt,
        ..remote("db.example.com", "kho", "an")
    };
    assert_eq!(config(&draft), &expected);
    assert_eq!(draft.password, Some(Secret::new("yes")));

    // An empty value was said, too.
    let draft = home.read("service=kho host='' password=''").unwrap();
    assert_eq!(config(&draft).host, "");
    assert_eq!(draft.password, None);
}

#[tokio::test]
async fn pgservicefile_replaces_the_file_of_the_user() {
    let home = Home::new();
    home.services("[kho]\nhost=no.example.com\n");
    let etc = home.write("etc/pg_service.conf", 0o644, "[kho]\nhost=no.example.com\n");
    let etc = etc.parent().unwrap().to_owned();
    let other = home.write("services", 0o644, "[kho]\nhost=yes.example.com\n");
    let places = home.places_with(&[("PGSERVICEFILE", other), ("PGSYSCONFDIR", etc.clone())]);
    let draft = read_address("service=kho", &places).unwrap();
    assert_eq!(config(&draft).host, "yes.example.com");

    // A file that was named and is not there ends the search, as in `psql`. Otherwise a typing mistake in the variable
    // would lead to another server.
    let places = home.places_with(&[
        ("PGSERVICEFILE", home.folder.join("x")),
        ("PGSYSCONFDIR", etc),
    ]);
    assert!(read_address("service=kho", &places).is_err());
}

#[tokio::test]
async fn a_service_we_cannot_follow_is_refused_and_not_offered() {
    const BROKEN: AddressError =
        AddressError::NotSupported("a service with a line that PostgreSQL does not accept");
    let home = Home::new();
    home.services(
        b"[spaces]\nhost = db.example.com\n[no value]\nhost\n[nested]\nservice=good\n[ssl]\nssl=true\n\
          [ldap]\nldap://ldap.example.com/dc=x\n[hosts]\nhost=a,b\n[bytes]\nhost=\xff\n[good]\nhost=a\n",
    );
    for (name, error) in [
        ("spaces", BROKEN),
        ("no value", BROKEN),
        ("nested", BROKEN),
        ("ssl", BROKEN),
        (
            "ldap",
            AddressError::NotSupported("a service that is looked up through LDAP"),
        ),
        ("hosts", AddressError::NotSupported("more than one host")),
        (
            "bytes",
            AddressError::NotSupported("text that is not UTF-8"),
        ),
    ] {
        assert_eq!(
            home.read(&format!("service='{name}'")),
            Err(error),
            "{name}"
        );
    }
    assert_eq!(names(&find(&home).await), ["service “good”"]);
}
