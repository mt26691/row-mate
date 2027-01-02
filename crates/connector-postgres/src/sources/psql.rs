//! Compares us with `psql` 15 to 19, for the same addresses and the same files.
//!
//! Almost always `psql` connects to a server of this test. It asks for the password in clear text and remembers what
//! came, so no role or database with a strange name is needed anywhere.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::mpsc::{Receiver, Sender, channel};

use tandem_connector_api::{AddressError, PostgresConfig, TlsMode};

use super::tests::{Home, config};
use super::{look_up_password, read_address};

const VERSIONS: [u16; 5] = [15, 16, 17, 18, 19];

/// The value of every variable that `psql` falls back to. So it stands for what an address does not say.
const NOT_SAID: &str = "not-said";

enum Heard {
    /// Role, database and whatever else the client says first.
    Greeting(Vec<(String, String)>),
    Password(String),
}

struct Server {
    port: u16,
    heard: Receiver<Heard>,
}

/// What `psql` connected with.
#[derive(Debug, PartialEq, Eq)]
struct Login {
    host: String,
    port: String,
    database: String,
    role: String,
    password: Option<String>,
}

fn psql(version: u16) -> Command {
    let folder = std::env::var_os("TANDEM_DEV").map_or("/opt/tandem-dev".into(), PathBuf::from);
    let mut psql = Command::new(folder.join(format!("pg/envs/pg{version}/bin/psql")));
    psql.env_clear();
    psql
}

fn run(psql: &mut Command) -> Output {
    psql.output()
        .expect("psql is missing. Run scripts/dev-env.sh pg")
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (send, heard) = channel();
        std::thread::spawn(move || {
            for client in listener.incoming() {
                // A client may hang up at any point, for example when it has no password.
                let _ = client.and_then(|mut client| serve(&mut client, &send));
            }
        });
        Self { port, heard }
    }

    /// `None` if `psql` did not connect at all.
    fn ask(
        &self,
        version: u16,
        address: &str,
        home: &Home,
        password: Option<&str>,
    ) -> Option<Login> {
        let mut psql = psql(version);
        psql.env("HOME", &home.folder)
            // Whatever the host is called, it is this server.
            .env("PGHOSTADDR", "127.0.0.1")
            .env("PGSSLMODE", "disable")
            .env("PGGSSENCMODE", "disable")
            .envs(["PGHOST", "PGUSER", "PGDATABASE"].map(|name| (name, NOT_SAID)))
            .envs(password.map(|password| ("PGPASSWORD", password)))
            .args([
                "-X",
                "-w",
                "-d",
                address,
                "-c",
                r"\echo :HOST",
                "-c",
                r"\echo :PORT",
            ]);
        let Output { stdout, stderr, .. } = run(&mut psql);

        // The server hears everything before it answers, so nothing is still on its way.
        let (mut greeting, mut password) = (None, None);
        for heard in self.heard.try_iter() {
            match heard {
                Heard::Greeting(said) => greeting = Some(said),
                Heard::Password(said) => password = Some(said),
            }
        }
        let greeting = greeting?;
        let said = |name| {
            greeting
                .iter()
                .find(|(known, _)| known == name)
                .unwrap()
                .1
                .clone()
        };
        let printed = String::from_utf8(stdout).unwrap();
        let mut printed = printed.lines().map(str::to_owned);
        assert_eq!(
            password.is_none(),
            printed.clone().next().is_none(),
            "{stderr:?}"
        );
        Some(Login {
            host: printed.next().unwrap_or_default(),
            // It prints the text that it was given.
            port: printed
                .next()
                .unwrap_or_default()
                .trim_matches([' ', '+'])
                .to_owned(),
            database: said("database"),
            role: said("user"),
            password,
        })
    }
}

fn serve(client: &mut TcpStream, send: &Sender<Heard>) -> io::Result<()> {
    let message = |client: &mut TcpStream| {
        let mut length = [0; 4];
        client.read_exact(&mut length)?;
        let mut body = vec![0; u32::from_be_bytes(length) as usize - 4];
        client.read_exact(&mut body)?;
        io::Result::Ok(body)
    };
    let greeting = message(client)?;
    let mut texts = greeting[4..]
        .split(|byte| *byte == 0)
        .map(|text| String::from_utf8_lossy(text).into_owned());
    let mut pairs = Vec::new();
    while let (Some(name), Some(value)) = (texts.next(), texts.next()) {
        pairs.push((name, value));
    }
    let _ = send.send(Heard::Greeting(pairs));
    // "Send the password in clear text."
    client.write_all(&[b'R', 0, 0, 0, 8, 0, 0, 0, 3])?;

    client.read_exact(&mut [0])?;
    let mut password = message(client)?;
    password.pop();
    let _ = send.send(Heard::Password(
        String::from_utf8_lossy(&password).into_owned(),
    ));
    // "Welcome", and "ready".
    client.write_all(&[b'R', 0, 0, 0, 8, 0, 0, 0, 0, b'Z', 0, 0, 0, 5, b'I'])?;
    client.read_to_end(&mut Vec::new())?;
    Ok(())
}

/// The same login as `psql`, or neither connects.
fn compare(addresses: &[&str], home: &Home) {
    let server = Server::start();
    for address in addresses {
        let address = address.replace("PORT", &server.port.to_string());
        let ours = read_address(&address, &home.places()).map(|draft| {
            let config = config(&draft);
            let said = |text: &str| if text.is_empty() { NOT_SAID } else { text }.to_owned();
            Login {
                host: said(&config.host),
                port: config.port.to_string(),
                database: said(&config.database),
                role: said(&config.role),
                password: Some(said(draft.password.as_ref().map_or("", |p| p.expose()))),
            }
        });
        for version in VERSIONS {
            let theirs = server.ask(version, &address, home, Some(NOT_SAID));
            assert_eq!(
                ours.as_ref().ok(),
                theirs.as_ref(),
                "{address} with psql {version}"
            );
        }
    }
}

#[test]
fn addresses_mean_the_same_as_in_psql() {
    compare(
        &[
            "postgres://an:secret@db.example.com:PORT/checkout",
            "postgresql://db.example.com:PORT",
            "postgres://:PORT",
            "postgres://@:PORT/",
            "postgres://an:@h:PORT/db",
            "postgres://:secret@h:PORT/db",
            "postgres://an:a:b@h:PORT/db",
            "postgres://an:a?b#c&d@h:PORT/db",
            "postgres://an:[a]b@h:PORT/db",
            "postgres://a%3Ab:%C6%B0%20%25%2f%40@h:PORT/%40%3f",
            "postgres://người:mật+khẩu@máy-chủ:PORT/đơn'hàng\"",
            "postgres://[::1]:PORT/db",
            "postgres://[fe80::1%25eth0]:PORT/db",
            "postgres://%2Ftmp:PORT/db",
            "postgres:///db?host=/tmp&port=PORT",
            "postgres://a:1/db?host=b&port=PORT&dbname=c&user=d&password=e",
            "postgres://h:PORT/a/b",
            "postgres://h:PORT/db?",
            "postgres://h:PORT/db?user=a&",
            "postgres://h:PORT?user=a",
            "postgres://h:PORT/db?user=a@b.example.com",
            "postgres://h:PORT/db?%75ser=a+b",
            "postgres://h:PORT/db?user=a&user=b",
            "postgres://h:%20PORT%20/db",
            "postgres://h:PORT/db?connect_timeout=5&application_name=x",
            "host=h port=PORT user=an password=secret dbname=db",
            "  host = h  port =PORT\tuser= an\n\u{b}dbname\r=\u{c}db ",
            r"host='h' port=PORT user='a\'b\\c' password='d\e' dbname=' x '",
            "host='h'port=PORT",
            r"host=h port=PORT user=a\ b password=a'b dbname=\'",
            r"host=h port=PORT password=a\",
            "host=h port=PORT dbname=postgres://x/y",
            "host=h port=PORT dbname='a=b'",
            "host=h port=PORT user=a user=b",
            "host=h port=' +PORT '",
        ],
        &Home::new(),
    );
}

#[test]
fn what_psql_does_not_accept_is_refused() {
    compare(
        &[
            "postgres://[::1/db",
            "postgres://[]/db",
            "postgres://[::1]PORT/db",
            "postgres://h:port/db",
            "postgres://h:0/db",
            "postgres://h:65536/db",
            "postgres://h:PORT/%",
            "postgres://h:PORT/%4",
            "postgres://h:PORT/%zz",
            "postgres://h:PORT/%00",
            "postgres://h:PORT/db?user",
            "postgres://h:PORT/db?user=a=b",
            "postgres://h:PORT/db?&user=a",
            "postgres://h:PORT/db?user=a&&dbname=b",
            "postgres://h:PORT/db?schema=app",
            "postgres://h:PORT/db?ssl=false",
            "postgres://h:PORT/db?sslmode=REQUIRE",
            "postgres://h:PORT/db?sslmode=require&sslrootcert=system&channel_binding=x",
            "host=h port=PORT schema=app",
            "host=h port=PORT user",
            "host=h port=PORT user=a b",
            "host=h port=PORT user='a",
            r"host=h port=PORT user='a\'",
            "SELECT * FROM orders WHERE id = 1",
        ],
        &Home::new(),
    );
}

#[test]
fn a_space_in_a_url_is_refused_as_since_version_18() {
    let (server, home) = (Server::start(), Home::new());
    let address = format!("postgres://h:{}/a b", server.port);
    let ours = read_address(&address, &home.places());
    assert_eq!(ours, Err(AddressError::NotUnderstood));
    for version in VERSIONS {
        let theirs = server.ask(version, &address, &home, Some(NOT_SAID));
        assert_eq!(theirs.is_none(), version >= 18, "psql {version}");
    }
}

#[test]
fn services_mean_the_same_as_in_psql() {
    let home = Home::new();
    home.services(
        "host=nowhere\n# comment\n  [staging] trailing text\n\thost=one.example.com  \r\nuser=an\nuser=later\n\
         dbname='quoted' # no comment\npassword= \\x y\n[empty]\n#host=no\n[staging]\nhost=two.example.com\n\
         [a]b]\nhost=bracket\n[no end\nhost=x\n[spaces]\nhost = x\n[no value]\nhost\n[nested]\nservice=staging\n\
         [ssl]\nssl=true\n[requiressl]\nrequiressl=1\n[unknown]\nschema=app\n[sau này]\nhost=\u{b}máy chủ\n\
         [twice]\n[twice]\nhost=second\n[last]\nhost=last",
    );
    compare(
        &[
            "service=staging port=PORT",
            "postgres://?service=staging&port=PORT",
            "postgres://bình:x@h:PORT/db?service=staging",
            "service=empty port=PORT",
            "service=twice port=PORT",
            "service=a port=PORT",
            "service=a]b port=PORT",
            "service='sau này' port=PORT",
            "service=last port=PORT",
            "service='no end' port=PORT",
            "service=Staging port=PORT",
            "service=stag port=PORT",
            "service=spaces port=PORT",
            "service='no value' port=PORT",
            "service=nested port=PORT",
            "service=ssl port=PORT",
            "service=requiressl port=PORT",
            "service=unknown port=PORT",
        ],
        &home,
    );
}

#[tokio::test]
async fn the_password_file_gives_the_same_password_as_to_psql() {
    let server = Server::start();
    let files = [
        "",
        "h:PORT:db:an:yes",
        "h:PORT:db:an:yes\r\n",
        "h:PORT:db:an:yes\r\r\n",
        "#h:PORT:db:an:no\n#\n\n\r\n #\n:\n::::\nh:PORT:db:an\nh:PORT:db\n*:*:*:*:yes\n",
        "h:1:db:an:no\nH:PORT:db:an:no\nh:PORT:d:an:no\nh:PORT:dbx:an:no\n*:*:*:b:b\n",
        "h*:PORT:db:an:no\n\\*:*:*:*:no\n**:*:*:*:no\n*\\::*:*:*:no\n",
        "h:PORT:db:an:a\\:b\\\\c\\d:no",
        "h:PORT:db:an:end\\",
        "h:PORT:db:an: a b \n",
        "\\h:PORT:d\\b:an:yes",
        "h:PORT:db:an:\n*:*:*:*:no\n",
        "*:*:*:*:#yes\n",
        "localhost:*:*:*:local\n/tmp:*:*:*:folder\n",
        "/tmp:*:*:*:folder\n/srv/sockets:*:*:*:own\nlocalhost:*:*:*:local\n",
        "\\:\\:1:PORT:*:*:six\nmáy\\:chủ:*:đơn hàng:n\\\\g:mật khẩu\n",
        "\u{feff}h:PORT:db:an:no\n",
    ];
    let logins = [
        ("h", "db", "an"),
        ("h", "db", "b"),
        ("localhost", "db", "an"),
        ("/tmp", "db", "an"),
        ("/tmp/", "db", "an"),
        ("/srv/sockets", "db", "an"),
        ("::1", "db", "an"),
        ("*", "*", "*"),
        ("máy:chủ", "đơn hàng", "n\\g"),
    ];
    for file in files {
        let home = Home::new();
        home.passwords(file.replace("PORT", &server.port.to_string()));
        for (host, database, role) in logins {
            let to = PostgresConfig {
                host: host.into(),
                port: server.port,
                database: database.into(),
                role: role.into(),
                schema: None,
                tls: TlsMode::Off,
                authority: None,
                instance: None,
            };
            let ours = look_up_password(&to, home.places()).await.password;
            let ours = ours.as_ref().map(|password| password.expose());
            // `psql` takes the folder it was built with as localhost only, and a line for the folder itself is lost.
            // Who wrote one will miss it, so here it counts.
            let expected = match (host, ours) {
                ("/tmp", Some("folder")) => Some("local"),
                _ => ours,
            };
            let address = format!(
                "host='{host}' port={} dbname='{database}' user='{}'",
                server.port,
                role.replace('\\', "\\\\")
            );
            for version in VERSIONS {
                let theirs = server.ask(version, &address, &home, None).unwrap().password;
                assert_eq!(
                    expected,
                    theirs.as_deref(),
                    "{file:?} for {address} with psql {version}"
                );
            }
        }
    }
}

/// A database on one of the servers of `scripts/dev-env.sh`, which goes with the test.
struct Database {
    version: u16,
    name: String,
}

impl Database {
    fn create(version: u16) -> Self {
        let name = format!("tandem_sources_{}", std::process::id());
        let database = Self { version, name };
        database.ask(
            "dbname=postgres",
            &format!("CREATE DATABASE {}", database.name),
        );
        database
    }

    fn ask(&self, address: &str, statement: &str) -> String {
        let address = format!(
            "host=127.0.0.1 port=55{} user=postgres {address}",
            self.version
        );
        let Output {
            status,
            stdout,
            stderr,
        } = run(psql(self.version).args(["-XAt", "-d", &address, "-c", statement]));
        // No assertion, because a second panic in `drop` would end all tests.
        if !status.success() {
            eprintln!(
                "PostgreSQL {}: {}",
                self.version,
                String::from_utf8_lossy(&stderr)
            );
        }
        String::from_utf8(stdout)
            .unwrap()
            .trim_end_matches('\n')
            .into()
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        self.ask("dbname=postgres", &format!("DROP DATABASE {}", self.name));
    }
}

#[test]
fn the_schema_from_the_options_is_the_one_the_server_uses() {
    for version in VERSIONS {
        let database = Database::create(version);
        let here = format!("dbname={}", database.name);
        for schema in ["app", "\"App\"", "\"Đơn \"\"Hàng\"", "b"] {
            database.ask(&here, &format!("CREATE SCHEMA {schema}"));
        }
        for options in [
            "-c search_path=app",
            "-csearch_path=APP",
            "  --search-path=App ",
            r#"-c search_path="App""#,
            r#"-c search_path="Đơn\ ""Hàng""#,
            "-c search_path=app -c SEARCH_PATH=b",
        ] {
            let quoted = options.replace('\\', r"\\");
            let address = format!("{here} options='{quoted}'");
            let ours = read_address(&address, &Home::new().places()).unwrap();
            let theirs = database.ask(&address, "SELECT current_schema()");
            assert_eq!(config(&ours).schema, Some(theirs), "{options} on {version}");
        }
    }
}
