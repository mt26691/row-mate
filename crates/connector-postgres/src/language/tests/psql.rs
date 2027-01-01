//! Compares our borders with those of `psql`, which decides what runs for everybody who loads a file.
//!
//! `scripts/dev-env.sh pg` installs the programs and servers used here.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::{split, statements};

const VERSIONS: [u16; 5] = [15, 16, 17, 18, 19];

pub(crate) fn psql(version: u16) -> Command {
    let home = std::env::var("TANDEM_DEV").unwrap_or_else(|_| "/opt/tandem-dev".into());
    let program = PathBuf::from(home).join(format!("pg/envs/pg{version}/bin/psql"));
    assert!(
        program.exists(),
        "{} is missing, run: scripts/dev-env.sh pg",
        program.display()
    );
    let mut command = Command::new(program);
    command
        .args([
            "--no-psqlrc",
            "--quiet",
            "--username=postgres",
            "--host=127.0.0.1",
        ])
        .env("PGSSLMODE", "disable")
        .env("PGGSSENCMODE", "disable")
        .env("PGCLIENTENCODING", "UTF8")
        .env_remove("PGOPTIONS");
    command
}

fn unique() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("tandem_language_{}_{next}", std::process::id())
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(unique());
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: usize, text: &str) -> PathBuf {
        let path = self.0.join(name.to_string());
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What `psql` sends for each text, if it is a file.
fn sent(version: u16, texts: &[String]) -> Vec<Vec<String>> {
    const NEXT: &str = "the next file";
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || record(listener.accept().unwrap().0));
    let folder = Folder::new();
    let mut command = psql(version);
    command.arg(format!("--port={port}"));
    for (index, text) in texts.iter().enumerate() {
        command
            .arg("--file")
            .arg(folder.file(index, text))
            .args(["--command", NEXT]);
    }
    let output = command.stdin(Stdio::null()).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let queries = server.join().unwrap();
    let files: Vec<_> = queries
        .split(|query| query == NEXT)
        .map(<[_]>::to_vec)
        .collect();
    assert_eq!(files.len(), texts.len() + 1);
    files[..texts.len()].to_vec()
}

/// A server that lets everybody in, answers every query with "that was empty", and remembers it.
fn record(mut client: TcpStream) -> Vec<String> {
    let mut queries = Vec::new();
    let startup = body(&mut client).unwrap();
    assert_eq!(startup[..4], 196_608_u32.to_be_bytes(), "protocol 3.0");
    let mut hello = b"R\0\0\0\x08\0\0\0\0".to_vec();
    for (name, value) in [
        ("server_version", "18.0"),
        ("client_encoding", "UTF8"),
        ("standard_conforming_strings", "on"),
    ] {
        let length = (4 + name.len() + value.len() + 2) as u32;
        hello.push(b'S');
        hello.extend(length.to_be_bytes());
        hello.extend(format!("{name}\0{value}\0").bytes());
    }
    hello.extend(b"Z\0\0\0\x05I");
    client.write_all(&hello).unwrap();
    let mut kind = [0];
    while client.read_exact(&mut kind).is_ok() && kind == *b"Q" {
        let mut query = body(&mut client).unwrap();
        assert_eq!(query.pop(), Some(0));
        queries.push(String::from_utf8(query).unwrap());
        client.write_all(b"I\0\0\0\x04Z\0\0\0\x05I").unwrap();
    }
    queries
}

fn body(client: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut length = [0; 4];
    client.read_exact(&mut length)?;
    let mut body = vec![0; u32::from_be_bytes(length) as usize - 4];
    client.read_exact(&mut body)?;
    Ok(body)
}

/// Without the space and the finished comments in front. `psql` sends some of them and we do not.
fn without_comments(mut text: &str) -> &str {
    loop {
        text = text.trim_ascii_start();
        let end = if text.starts_with("--") {
            Some(text.find(['\n', '\r']).unwrap_or(text.len()))
        } else if text.starts_with("/*") {
            end_of_comment(text)
        } else {
            None
        };
        match end {
            Some(end) => text = &text[end..],
            None => return text,
        }
    }
}

fn end_of_comment(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut at = 0;
    while let Some(pair) = text.as_bytes().get(at..at + 2) {
        match pair {
            b"/*" => depth += 1,
            b"*/" => depth -= 1,
            _ => {
                at += 1;
                continue;
            }
        }
        at += 2;
        if depth == 0 {
            return Some(at);
        }
    }
    None
}

/// `psql` leaves out empty lines between two lines of a statement.
fn without_empty_lines(text: &str) -> String {
    let lines: Vec<_> = text.split('\n').filter(|line| !line.is_empty()).collect();
    lines.join("\n")
}

/// What is different, if anything. Comments do not count, and only `psql` sends the semicolon.
fn difference(text: &str, sent: &[String]) -> Option<String> {
    let theirs: Vec<_> = sent
        .iter()
        .map(|query| without_empty_lines(without_comments(query)))
        .filter(|query| !matches!(query.as_str(), "" | ";"))
        .collect();
    let ours: Vec<_> = statements(text)
        .iter()
        .map(|statement| without_empty_lines(without_comments(statement)))
        .collect();
    let same = ours.len() == theirs.len()
        && ours.iter().zip(&theirs).all(|(ours, theirs)| {
            theirs
                .strip_prefix(ours.as_str())
                .is_some_and(|rest| matches!(without_comments(rest), "" | ";"))
        });
    (!same).then(|| format!("{text:?}\n  ours: {ours:?}\n  psql: {theirs:?}"))
}

#[track_caller]
fn all_agree(texts: &[String]) {
    for version in VERSIONS {
        for (text, sent) in texts.iter().zip(sent(version, texts)) {
            if let Some(difference) = difference(text, &sent) {
                panic!("psql {version} differs for {difference}");
            }
        }
    }
}

fn samples(strategy: impl Strategy<Value = String>, count: usize) -> Vec<String> {
    let mut runner = TestRunner::deterministic();
    (0..count)
        .map(|_| strategy.new_tree(&mut runner).unwrap().current())
        .collect()
}

/// Pieces that open, close and cross each other in any order. Without a backslash, which starts commands of `psql`.
#[test]
fn any_mix_of_quotes_and_comments() {
    let piece = select(vec![
        ";",
        ";",
        ";",
        "'",
        "'",
        "''",
        "E'",
        "e'",
        "B'",
        "n'",
        "U&'",
        "U&\"",
        "u&",
        "\"",
        "\"\"",
        "$$",
        "$$",
        "$a$",
        "$a$",
        "$A$",
        "$1",
        "$",
        "a$",
        "a$$",
        "1a$$",
        "1.5",
        "1.",
        "1..2",
        ".5",
        "1e+5$$",
        "--",
        "-- ",
        "/*",
        "/*",
        "*/",
        "*/",
        "/",
        "*",
        "-",
        "+",
        "/*+ x */",
        "\n",
        "\n",
        "\r\n",
        "\n\n",
        " ",
        " ",
        "\t",
        "SELECT ",
        "SELECT 1",
        "SELECT 2;",
        "a",
        "é",
        "khách ",
        "e\u{301}",
        "🧾",
        "\u{a0}",
        "(1, 2)",
        "(a)",
        ",",
        "::int",
        "[1:2]",
        "<=",
        "BEGIN",
        "END",
        "CASE ",
        " CREATE ",
        " OR ",
        " AS ",
        ".",
    ]);
    all_agree(&samples(
        vec(piece, 0..25).prop_map(|pieces| pieces.concat()),
        1500,
    ));
}

#[test]
fn backslashes_in_strings() {
    let string = select(vec![
        r"E'\';'",
        r"E'\\'",
        r"e'a\''''",
        r"E'\\\';'",
        r"'\'",
        r"';\'",
        r"B'\'",
        r"N'\'",
        r"U&'\0061;\'",
        r#"U&"\0061;\""#,
        r#""\""#,
        r"$$\$$",
        r"$a$;\$$;$a$",
        r"date'\'",
        r"é'\'",
        r"1e'\'",
        r"/* \ */ 1",
        "1 -- \\\n",
        r"$1.e'\';'",
    ]);
    let text = vec(
        (string, select(vec![", ", " || ", ";", "; SELECT ", "\n, "])),
        1..12,
    );
    let text = text.prop_map(|parts| {
        let parts: Vec<_> = parts
            .iter()
            .map(|(string, between)| format!("{string}{between}"))
            .collect();
        format!("SELECT {}", parts.concat())
    });
    all_agree(&samples(text, 400));
}

/// Functions and rules contain semicolons. Their grammar is followed here, because words that are out of place are where
/// we differ.
#[test]
fn functions_rules_and_what_follows() {
    let value = select(vec![
        "1",
        "a.b",
        "';'",
        "$$;$$",
        "(SELECT 1)",
        "f(1, 2)",
        "/* ; */ 1",
        "-- ;\n 1",
        "\"end\"",
    ])
    .prop_map(str::to_owned)
    .prop_recursive(3, 12, 3, |value| {
        vec(value, 3)
            .prop_map(|parts| format!("CASE {} WHEN {} THEN {} end", parts[0], parts[1], parts[2]))
    });
    let statement = value.prop_map(|value| format!("SELECT {value}"));
    let body = vec(statement, 0..4).prop_map(|all| {
        all.iter()
            .map(|one| format!("{one};\n"))
            .collect::<String>()
    });
    let create = select(vec![
        "CREATE ",
        "create or replace ",
        "CREATE -- ;\n",
        "/* ; */ Create OR /* ; */ REPLACE ",
    ]);
    let object = select(vec![
        "FUNCTION f() RETURNS int BEGIN ATOMIC {} END",
        "procedure app.p(a int DEFAULT 1) language sql begin atomic\n{}\nend",
        "RULE r AS ON INSERT TO t DO ALSO ({})",
        "FUNCTION f() RETURNS int RETURN 1",
        "FUNCTION f() RETURNS int LANGUAGE sql AS $$ {} $$",
        "VIEW v AS SELECT 1",
        "TABLE t (a int)",
    ]);
    let text = vec((create, object, body), 1..4).prop_map(|all| {
        let all: Vec<_> = all
            .iter()
            .map(|(create, object, body)| format!("{create}{}", object.replace("{}", body)))
            .collect();
        all.join(";\n") + "; SELECT 1; BEGIN; SELECT 2; END; SELECT 3"
    });
    all_agree(&samples(text, 300));
}

/// Every line here is a place where we leave `psql` on purpose.
#[test]
fn known_differences() {
    for (text, theirs, ours) in [
        // One forgotten parenthesis, and nothing below would run any more.
        (
            "SELECT count( FROM t;\nSELECT 2;",
            &["SELECT count( FROM t;\nSELECT 2;"][..],
            &["SELECT count( FROM t", "SELECT 2"][..],
        ),
        // `end` is a column here.
        (
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT a.end FROM a; SELECT 2; END; SELECT 3",
            &[
                "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT a.end FROM a;",
                "SELECT 2;",
                "END;",
                "SELECT 3",
            ],
            &[
                "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT a.end FROM a; SELECT 2; END",
                "SELECT 3",
            ],
        ),
        // `psql` reads line by line and forgets that the string in the next line has escapes too. The server knows.
        (
            "SELECT E'a'\n'b\\';'; SELECT 2",
            &["SELECT E'a'\n'b\\';", "'; SELECT 2"],
            &["SELECT E'a'\n'b\\';'", "SELECT 2"],
        ),
    ] {
        assert_eq!(statements(text), ours);
        for version in VERSIONS {
            assert_eq!(
                sent(version, &[text.to_owned()])[0],
                theirs,
                "psql {version}"
            );
        }
    }
}

struct Database {
    version: u16,
    name: String,
}

impl Database {
    fn new(version: u16) -> Self {
        let database = Self {
            version,
            name: unique(),
        };
        database.administer("CREATE");
        database
    }

    fn administer(&self, action: &str) {
        let query = format!("{action} DATABASE {}", self.name);
        let output = self
            .psql("postgres")
            .args(["--command", &query])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn psql(&self, name: &str) -> Command {
        let mut command = psql(self.version);
        command
            .arg(format!("--port={}", 5500 + self.version))
            .arg(format!("--dbname={name}"))
            .args(["--set=ON_ERROR_STOP=1", "--tuples-only", "--no-align"]);
        command
    }

    fn run(&self, prepare: impl FnOnce(&mut Command)) -> Output {
        let mut command = self.psql(&self.name);
        prepare(&mut command);
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "PostgreSQL {}: {errors}",
            self.version
        );
        output
    }

    fn content(&self) -> String {
        let content = self.run(|psql| {
            psql.args([
                "--command",
                "SELECT * FROM đơn_hàng ORDER BY id",
                "--command",
                "SELECT pg_get_functiondef(oid) FROM pg_proc WHERE pronamespace = 'public'::regnamespace ORDER BY proname",
                "--command",
                "SELECT definition FROM pg_rules WHERE schemaname = 'public'",
            ]);
        });
        String::from_utf8(content.stdout).unwrap()
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        if thread::panicking() {
            let query = format!("DROP DATABASE IF EXISTS {}", self.name);
            let _ = self.psql("postgres").args(["--command", &query]).output();
        } else {
            self.administer("DROP");
        }
    }
}

/// The whole way on real servers: `psql` loads the file, and our statements are sent one by one. Both databases must be
/// the same afterwards.
#[test]
fn a_dump_loads_the_same_on_every_server() {
    let script = "\
-- Đơn hàng; của khách 🧾
CREATE TABLE đơn_hàng (id int PRIMARY KEY, ghi_chú text DEFAULT 'a;b', tổng numeric);
/* ; */ CREATE FUNCTION nhãn(a int) RETURNS text LANGUAGE sql
BEGIN ATOMIC
  SELECT CASE WHEN a > 1 THEN 'nhiều;' ELSE $x$một;$x$ END; -- END;
  SELECT E'it\\'s;' || a;
END;
CREATE FUNCTION ghi() RETURNS void LANGUAGE plpgsql AS $$
BEGIN
  UPDATE đơn_hàng SET tổng = 0; -- it's
END; $$;
CREATE RULE r AS ON DELETE TO đơn_hàng DO ALSO (SELECT 1; SELECT 2);

COPY đơn_hàng (id, ghi_chú, tổng) FROM stdin;
1\tkhách; it's\t1.5
2\t\\N\t-3
\\.

INSERT INTO đơn_hàng (id) VALUES (3); UPDATE đơn_hàng SET tổng = 7 WHERE id = 3;
";
    let folder = Folder::new();
    let file = folder.file(0, script);
    for version in VERSIONS {
        let (theirs, ours) = (Database::new(version), Database::new(version));
        theirs.run(|psql| {
            psql.arg("--file").arg(&file);
        });

        let mut rows = None;
        let statements = split(script);
        assert_eq!(statements.len(), 7);
        ours.run(|psql| {
            for statement in &statements {
                let text = &script[statement.range.start()..statement.range.end()];
                psql.args(["--command", text]);
                if text.starts_with("COPY") {
                    let behind = &script[statement.range.end()..statement.reach.end()];
                    rows = behind.strip_prefix(";\n");
                }
            }
            let rows = folder.file(1, rows.expect("rows behind COPY"));
            psql.stdin(fs::File::open(rows).unwrap());
        });
        let content = ours.content();
        assert!(
            content.contains("1|khách; it's|1.5\n2||-3\n3|a;b|7\n"),
            "{content}"
        );
        assert_eq!(content, theirs.content(), "PostgreSQL {version}");
    }
}
