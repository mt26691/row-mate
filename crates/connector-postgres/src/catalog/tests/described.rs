//! Compares what we read with what `\d+` of the `psql` of the same version writes, line by line. Somebody else made that
//! one, and it asks the server in its own way.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use tandem_connector_api::{
    ColumnDefault, KeyKind, KeyPart, Partitions, RelationKind, RelationRef,
};

use super::*;
use crate::language::tests::psql::psql;

/// By name: one line for each thing that both of them tell.
type Described = BTreeMap<String, Vec<String>>;

/// Between two cells, and behind a line of `\d+`. One of its lines can have several of ours.
const CELL: &str = "\u{1f}";
const LINE: &str = "\u{1e}";

fn described_by_psql(db: &Database, schema: &str) -> Described {
    let mut command = psql(db.version());
    command.args([
        &format!("--port={}", 5500 + db.version()),
        &format!("--dbname={}", db.name()),
        "--no-align",
        &format!("--field-separator={CELL}"),
        &format!("--record-separator={LINE}\n"),
        "--command",
        &format!(r"\d+ {schema}.*"),
    ]);
    let output = command.output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let text = String::from_utf8(output.stdout).unwrap();

    let mut all = Described::new();
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let Some((kind, name)) = title(line, schema) else {
            continue;
        };
        let header = lines.next().unwrap().trim_end_matches(LINE);
        let header: Vec<&str> = header.split(CELL).collect();
        let cell = |cells: &[&str], name: &str| {
            let at = header.iter().position(|one| *one == name);
            at.map(|at| cells[at].to_owned()).unwrap_or_default()
        };
        let mut found = vec![kind.to_owned()];
        let mut section = String::new();
        while let Some(line) = lines.next_if(|line| title(line, schema).is_none()) {
            let line = line.trim_end_matches(LINE);
            let cells: Vec<&str> = line.split(CELL).collect();
            if cells.len() == header.len() && header.len() > 1 {
                let default = cell(&cells, "Default");
                found.push(format!(
                    "column {} {} {} {} {}",
                    cells[0],
                    cells[1],
                    cell(&cells, "Nullable"),
                    // We do not tell them apart.
                    if default.ends_with(" as identity") {
                        "counter"
                    } else {
                        &default
                    },
                    cell(&cells, "Description"),
                ));
            } else if let Some(rest) = line.strip_prefix("    ") {
                let rest = rest.trim_start();
                match section.as_str() {
                    "Indexes:" if !rest.contains(" EXCLUDE ") => {
                        found.push(format!("index {rest}"))
                    }
                    "Foreign-key constraints:" => found.push(format!("key {rest}")),
                    "Partitions:" => found.push(partition(rest)),
                    _ => {}
                }
            } else if let Some(rest) = line.strip_prefix("Partitions: ") {
                section = "Partitions:".into();
                found.push(partition(rest));
            } else if line.starts_with("Partition key: ") {
                found.push(line.to_owned());
            } else if line != "Number of partitions: 0" {
                section = line.to_owned();
            }
        }
        all.insert(name.to_owned(), sorted(found));
    }
    all
}

fn title<'a>(line: &'a str, schema: &str) -> Option<(&'static str, &'a str)> {
    let kinds = [
        ("Table", "table"),
        ("Unlogged table", "table"),
        ("Partitioned table", "table"),
        ("View", "view"),
        ("Materialized view", "materialized view"),
        ("Foreign table", "foreign table"),
        // What we have no place for.
        ("Index", ""),
        ("Unlogged index", ""),
        ("Partitioned index", ""),
        ("Sequence", ""),
        ("Composite type", ""),
    ];
    kinds.into_iter().find_map(|(title, kind)| {
        let name = line.strip_prefix(title)?.strip_prefix(" \"")?;
        let name = name.strip_prefix(schema)?.strip_prefix('.')?;
        Some((kind, name.trim_end_matches(LINE).strip_suffix('"')?))
    })
}

fn partition(line: &str) -> String {
    let line = line.strip_suffix(',').unwrap_or(line);
    let line = line.strip_suffix(", PARTITIONED").unwrap_or(line);
    format!("partition {}", line.replacen(" FOR VALUES ", " ", 1))
}

/// As `quote_ident` of the server does it, which also quotes what needs none.
fn quoted(name: &str) -> String {
    let plain = |c: char| matches!(c, 'a'..='z' | '0'..='9' | '_');
    if name.chars().all(plain) && !name.starts_with(|c: char| c.is_ascii_digit()) {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

fn list(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| quoted(name)).collect();
    names.join(", ")
}

/// Without the schema if the path leads there.
fn reference(to: &RelationRef) -> String {
    match to.schema.as_deref() {
        Some(schema) if !["public", "pg_catalog"].contains(&schema) => {
            format!("{}.{}", quoted(schema), quoted(&to.name))
        }
        _ => quoted(&to.name),
    }
}

fn described_by_us(whole: &Whole) -> Described {
    let mut all = Described::new();
    for one in &whole.relations {
        describe(one, &mut all);
    }
    all
}

fn describe(one: &Relation, all: &mut Described) {
    let kind = match one.kind {
        RelationKind::Table => "table",
        RelationKind::View => "view",
        RelationKind::MaterializedView => "materialized view",
        RelationKind::ForeignTable => "foreign table",
    };
    let mut found = vec![kind.to_owned()];
    for column in one.known_columns() {
        let default = match &column.default {
            None => String::new(),
            Some(ColumnDefault::Expression(text)) => (**text).clone(),
            Some(ColumnDefault::Generated(text)) => format!("generated always as ({})", **text),
            Some(ColumnDefault::Counter) => "counter".into(),
        };
        let nullable = if column.nullable { "" } else { "not null" };
        let comment = column
            .comment
            .as_ref()
            .map_or("", |comment| comment.as_str());
        found.push(format!(
            "column {} {} {nullable} {default} {comment}",
            column.name, column.type_name
        ));
    }
    for key in &one.keys {
        let (name, own) = (&key.name, list(&key.columns));
        found.push(match &key.kind {
            KeyKind::Primary => format!("index \"{name}\" PRIMARY KEY, btree ({own})"),
            KeyKind::Unique => format!("index \"{name}\" UNIQUE CONSTRAINT, btree ({own})"),
            KeyKind::Foreign { to, columns } => format!(
                "key \"{name}\" FOREIGN KEY ({own}) REFERENCES {}({})",
                reference(to),
                list(columns)
            ),
        });
    }
    for index in &one.indexes {
        let parts: Vec<_> = index
            .parts
            .iter()
            .map(|part| match part {
                KeyPart::Column(name) => quoted(name),
                KeyPart::Expression(text) => (**text).clone(),
            })
            .collect();
        let mut text = format!("index \"{}\" ", index.name);
        if index.unique {
            text += "UNIQUE, ";
        }
        let _ = write!(text, "{} ({})", index.method, parts.join(", "));
        if let Some(condition) = &index.condition {
            let _ = write!(text, " WHERE {}", **condition);
        }
        if !index.valid {
            text += " INVALID";
        }
        found.push(text);
    }
    if let Some(Partitions { by, all }) = &one.partitions {
        let by: Vec<_> = by
            .iter()
            .map(|part| match part {
                KeyPart::Column(name) => quoted(name),
                KeyPart::Expression(text) => (**text).clone(),
            })
            .collect();
        found.push(by.join(", "));
        for one in all {
            found.push(format!(
                "partition {} {}",
                reference(&one.relation),
                *one.bound
            ));
        }
    }
    all.insert(one.relation.name.clone(), sorted(found));
}

/// The columns are in their order already. The server has none for the rest.
fn sorted(mut lines: Vec<String>) -> Vec<String> {
    lines.sort_by_key(|line| {
        (
            !line.starts_with("column "),
            if line.starts_with("column ") {
                String::new()
            } else {
                line.clone()
            },
        )
    });
    lines
}

/// What `\d+` says in other words, or more of.
fn normal(mut all: Described) -> Described {
    for lines in all.values_mut() {
        for line in lines.iter_mut() {
            if line.starts_with("column ") {
                *line = line.replace(") stored ", ") ").replace(") virtual ", ") ");
            }
            if line.starts_with("index ") {
                for more in [
                    " NULLS NOT DISTINCT",
                    " DEFERRABLE",
                    " INITIALLY DEFERRED",
                    " text_pattern_ops",
                    " DESC",
                    ", tablespace \"pg_global\"",
                ] {
                    *line = line.replace(more, "");
                }
                if let Some((front, back)) = line.split_once(" INCLUDE (") {
                    let behind = back.split_once(')').unwrap().1;
                    *line = format!("{front}{behind}");
                }
            }
            if line.starts_with("key ") {
                let end = line.rfind(')').unwrap();
                line.truncate(end + 1);
            }
            if let Some(key) = line.strip_prefix("Partition key: ") {
                let key = key.split_once('(').unwrap().1.strip_suffix(')').unwrap();
                // An operator stands in two pairs of parentheses there.
                *line = key.replace("((", "").replace("))", "");
            }
        }
        let lines_now = std::mem::take(lines);
        *lines = sorted(lines_now);
    }
    all.retain(|_, lines| !lines.iter().any(String::is_empty));
    all
}

/// How many lines both have.
async fn compare(db: &Database, schema: &str) -> usize {
    let session = session(&db.login()).await;
    let ours = described_by_us(&read(&session, schema).await);
    let mut theirs = normal(described_by_psql(db, schema));
    // Partitions stand with their parent only. What is in them is the same.
    theirs.retain(|name, _| ours.contains_key(name) || !name.contains("_part_"));
    let names = |all: &Described| all.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&ours), names(&theirs), "{schema}");
    let mut same = 0;
    for (name, lines) in &ours {
        assert_eq!(*lines, theirs[name], "{schema}.{name}");
        same += lines.len();
    }
    same
}

/// The extension, and what it brought.
type Members = BTreeSet<(String, String)>;

fn members(whole: &Whole) -> Members {
    let relations = whole.relations.iter().map(|one| {
        let kind = if one.kind == RelationKind::View {
            "view"
        } else {
            "table"
        };
        (
            &one.extension,
            format!("{kind} {}", quoted(&one.relation.name)),
        )
    });
    let functions = whole.functions.iter().flatten().map(|one| {
        let arguments = one.arguments.replace(", ", ",");
        (
            &one.extension,
            format!("function {}({arguments})", quoted(&one.name)),
        )
    });
    let types = whole.types.iter().flatten();
    let types = types.map(|one| (&one.extension, format!("type {}", quoted(&one.name))));
    let all = relations.chain(functions).chain(types);
    all.filter_map(|(extension, thing)| Some((extension.clone()?, thing)))
        .collect()
}

fn members_by_psql(db: &Database) -> Members {
    let mut command = psql(db.version());
    command.args([
        &format!("--port={}", 5500 + db.version()),
        &format!("--dbname={}", db.name()),
        "--no-align",
        "--command",
        r"\dx+",
    ]);
    let output = command.output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let mut all = Members::new();
    let mut extension = String::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("Objects in extension \"") {
            extension = name.trim_end_matches('"').to_owned();
        }
        let kind = line.split(' ').next();
        if matches!(kind, Some("view" | "table" | "function" | "type")) {
            // Written like this if the server has one of the same name itself.
            all.insert((extension.clone(), line.replacen(" public.", " ", 1)));
        }
    }
    // From 17 on it also names what the server makes with a type and with a table.
    let made_with = |one: &(String, String)| {
        let Some(name) = one.1.strip_prefix("type ") else {
            return false;
        };
        let of = |kind: &str| all.contains(&(one.0.clone(), format!("{kind} {name}")));
        name.ends_with("[]") || of("view") || of("table")
    };
    all.iter().filter(|one| !made_with(one)).cloned().collect()
}

/// Two hundred relations that the server makes itself, and what its extensions bring along.
#[tokio::test]
async fn what_we_did_not_make_is_as_psql_sees_it() {
    on_each_version(async |db| {
        assert!(compare(&db, "pg_catalog").await > 1_500);
        assert!(compare(&db, "information_schema").await > 500);
        db.execute(
            "DO $$ DECLARE one text; BEGIN FOR one IN SELECT name FROM pg_available_extensions LOOP
                 BEGIN EXECUTE format('CREATE EXTENSION IF NOT EXISTS %I CASCADE', one);
                 EXCEPTION WHEN OTHERS THEN NULL; END;
             END LOOP; END $$",
        )
        .await;
        compare(&db, "public").await;
        let session = session(&db.login()).await;
        let (public, servers) = (
            read(&session, "public").await,
            read(&session, "pg_catalog").await,
        );
        let count: usize = db
            .value("SELECT count(*) FROM pg_proc WHERE pronamespace = 'public'::regnamespace")
            .await
            .parse()
            .unwrap();
        assert!(count > 500, "{count} functions");
        assert_eq!(public.functions.as_ref().unwrap().len(), count);

        let mut ours = members(&public);
        ours.append(&mut members(&servers));
        assert!(ours.len() > count, "{} things of extensions", ours.len());
        let theirs = members_by_psql(&db);
        let different: Vec<_> = ours.symmetric_difference(&theirs).collect();
        assert!(different.is_empty(), "{different:#?}");
    })
    .await;
}

#[tokio::test]
async fn difficult_objects_are_as_psql_sees_them() {
    on_each_version(async |db| {
        db.execute(
            r#"CREATE SCHEMA other; CREATE TYPE other.status AS ENUM ('new'); CREATE TYPE "Pair" AS (x int);
               CREATE DOMAIN positive AS int CHECK (VALUE > 0);
               CREATE TABLE other."P q" (x int, "Y" int, z int UNIQUE, PRIMARY KEY ("Y", x));
               CREATE TABLE "Đơn.hàng ""x"" " (
                   id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, gone int, old serial,
                   "Giá tiền" numeric(12, 2) NOT NULL DEFAULT 9.5, "a""b" int, name varchar(20) DEFAULT 'it''s, "ok"',
                   status other.status DEFAULT 'new', tags text[][] DEFAULT '{}', pair "Pair", d positive DEFAULT 3,
                   doubled int GENERATED ALWAYS AS (old * 2) STORED, doc jsonb DEFAULT '{"a": [1, 2]}',
                   at timestamptz DEFAULT now() + interval '1 day', e text DEFAULT E'a\\b',
                   CONSTRAINT "Khóa" FOREIGN KEY ("a""b", old) REFERENCES other."P q" ("Y", x) MATCH FULL ON DELETE CASCADE,
                   CONSTRAINT self FOREIGN KEY (id) REFERENCES "Đơn.hàng ""x"" ",
                   CONSTRAINT u UNIQUE (name, "Giá tiền") INCLUDE (doc), CHECK (old > 0));
               ALTER TABLE "Đơn.hàng ""x"" " DROP gone;
               COMMENT ON COLUMN "Đơn.hàng ""x"" ".doc IS 'Tất cả "phần" còn lại';
               CREATE INDEX "Chỉ mục" ON "Đơn.hàng ""x"" " ("Giá tiền" DESC, lower(name), (old + 1), name text_pattern_ops)
                   INCLUDE (id) WHERE old > 1 AND name <> ')';
               CREATE INDEX inside ON "Đơn.hàng ""x"" " USING gin (doc, tags);
               CREATE UNIQUE INDEX once ON "Đơn.hàng ""x"" " (coalesce(name, ''), ("a""b" IS NULL)) NULLS NOT DISTINCT;
               CREATE INDEX hashed ON "Đơn.hàng ""x"" " USING hash (name);
               UPDATE pg_index SET indisvalid = false WHERE indexrelid = 'hashed'::regclass;
               CREATE TABLE late (a int PRIMARY KEY DEFERRABLE, b int UNIQUE DEFERRABLE INITIALLY DEFERRED);
               CREATE TABLE nothing (); CREATE UNLOGGED TABLE fast (a int);
               CREATE TABLE parent (a int PRIMARY KEY, b text); CREATE TABLE child (c int) INHERITS (parent);
               CREATE VIEW v AS SELECT a AS "A", b || 'x' AS b FROM parent; COMMENT ON COLUMN v."A" IS 'The A';
               CREATE MATERIALIZED VIEW m AS SELECT 1 AS x, 'a'::char(3) AS y; CREATE UNIQUE INDEX ON m (x);
               CREATE FOREIGN DATA WRAPPER w; CREATE SERVER s FOREIGN DATA WRAPPER w;
               CREATE FOREIGN TABLE far (a int NOT NULL, b text DEFAULT 'x') SERVER s;
               CREATE TABLE p (id int, at date, kind text, UNIQUE (id, at)) PARTITION BY RANGE (at, id);
               CREATE TABLE "p_part_A" PARTITION OF p FOR VALUES FROM ('2025-01-01', MINVALUE) TO ('2026-01-01', 5);
               CREATE TABLE p_part_b PARTITION OF p DEFAULT PARTITION BY LIST (id);
               CREATE TABLE other.c_part_1 PARTITION OF p_part_b FOR VALUES IN (1, 3);
               CREATE TABLE l (kind text) PARTITION BY LIST (lower(kind));
               CREATE TABLE l_part_a PARTITION OF l FOR VALUES IN ('a', NULL, 'it''s, ok');
               CREATE TABLE h (a int, b int) PARTITION BY HASH ((a + b), a);
               CREATE TABLE h_part_0 PARTITION OF h FOR VALUES WITH (MODULUS 2, REMAINDER 0);
               CREATE TABLE refers (id int, at date, FOREIGN KEY (id, at) REFERENCES p (id, at))"#,
        )
        .await;
        if db.version() >= 18 {
            db.execute(
                "CREATE TABLE modern (a int, b int GENERATED ALWAYS AS (a + 1), c int GENERATED ALWAYS AS (a + 2) STORED,
                     CONSTRAINT f FOREIGN KEY (a) REFERENCES parent NOT ENFORCED)",
            )
            .await;
        }
        assert!(compare(&db, "public").await > 60);
        assert_eq!(compare(&db, "other").await, 6);
    })
    .await;
}
