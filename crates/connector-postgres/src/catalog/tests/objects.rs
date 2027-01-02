//! What real databases contain. Each test makes the objects it reads, and says what has to come out.

use tandem_connector_api::{
    Column, ColumnDefault, Index, Key, KeyKind, KeyPart, RelationKind, TypeKind,
};

use super::*;

/// A column on one line: its name, its type, `!` where no NULL can be, and what it has without a value.
fn column(one: &Column) -> String {
    let mut text = format!("{} {}", one.name, one.type_name);
    if !one.nullable {
        text += " !";
    }
    match &one.default {
        None => {}
        Some(ColumnDefault::Expression(expression)) => text += &format!(" = {}", **expression),
        Some(ColumnDefault::Generated(expression)) => text += &format!(" := {}", **expression),
        Some(ColumnDefault::Counter) => text += " ++",
    }
    text
}

fn parts(parts: &[KeyPart]) -> String {
    let parts = parts.iter().map(|part| match part {
        KeyPart::Column(name) => name.as_str(),
        KeyPart::Expression(expression) => expression.as_str(),
    });
    parts.collect::<Vec<_>>().join(" | ")
}

fn key(one: &Key) -> String {
    let own = one.columns.join(", ");
    match &one.kind {
        KeyKind::Primary => format!("{}: primary {own}", one.name),
        KeyKind::Unique => format!("{}: unique {own}", one.name),
        KeyKind::Foreign { to, columns } => format!(
            "{}: {own} -> {}.{} ({})",
            one.name,
            to.schema.as_deref().unwrap(),
            to.name,
            columns.join(", ")
        ),
    }
}

fn index(one: &Index) -> String {
    let mut text = format!("{}: {} {}", one.name, one.method, parts(&one.parts));
    if one.unique {
        text += " unique";
    }
    if let Some(condition) = &one.condition {
        text += &format!(" where {}", **condition);
    }
    if !one.valid {
        text += " invalid";
    }
    text
}

impl Whole {
    #[track_caller]
    fn columns(&self, name: &str) -> Vec<String> {
        self.relation(name)
            .known_columns()
            .iter()
            .map(column)
            .collect()
    }

    #[track_caller]
    fn keys(&self, name: &str) -> Vec<String> {
        self.relation(name).keys.iter().map(key).collect()
    }

    #[track_caller]
    fn indexes(&self, name: &str) -> Vec<String> {
        self.relation(name).indexes.iter().map(index).collect()
    }
}

#[tokio::test]
async fn every_kind_of_relation() {
    on_each_version(async |db| {
        db.execute(
            r#"CREATE TABLE b (a int);
               CREATE TABLE "B" ();
               CREATE TABLE đơn_hàng (a int, b int, c int); ALTER TABLE đơn_hàng DROP COLUMN a;
               CREATE TABLE "a.b ""c"" " ("x y" int, "q""q" int);
               CREATE UNLOGGED TABLE fast (a int);
               CREATE VIEW v AS SELECT * FROM b;
               CREATE MATERIALIZED VIEW m AS SELECT 1 AS one; CREATE INDEX m_one ON m (one);
               CREATE SEQUENCE s;
               CREATE FOREIGN DATA WRAPPER nothing; CREATE SERVER far FOREIGN DATA WRAPPER nothing;
               CREATE FOREIGN TABLE f (a int NOT NULL DEFAULT 1) SERVER far;
               CREATE TABLE parent (a int PRIMARY KEY); CREATE TABLE child (b int) INHERITS (parent);
               CREATE TABLE copied (LIKE b); CREATE TYPE pair AS (x int, y int); CREATE TABLE typed OF pair"#,
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        // By bytes, so large letters come first and đ comes last, whatever language the database has.
        let kinds: Vec<_> = whole
            .relations
            .iter()
            .map(|one| (one.relation.name.as_str(), one.kind))
            .collect();
        use RelationKind::{ForeignTable, MaterializedView, Table, View};
        assert_eq!(
            kinds,
            [
                ("B", Table),
                ("a.b \"c\" ", Table),
                ("b", Table),
                ("child", Table),
                ("copied", Table),
                ("f", ForeignTable),
                ("fast", Table),
                ("m", MaterializedView),
                ("parent", Table),
                ("typed", Table),
                ("v", View),
                ("đơn_hàng", Table),
            ]
        );
        assert_eq!(whole.relation("B").columns, Some(vec![]));
        assert_eq!(whole.columns("đơn_hàng"), ["b integer", "c integer"]);
        assert_eq!(whole.columns("a.b \"c\" "), ["x y integer", "q\"q integer"]);
        assert_eq!(whole.columns("f"), ["a integer ! = 1"]);
        assert_eq!(whole.columns("typed"), ["x integer", "y integer"]);
        assert_eq!(whole.indexes("m"), ["m_one: btree one"]);
        // It inherits no key, and it is no partition.
        assert_eq!(whole.columns("child"), ["a integer !", "b integer"]);
        assert_eq!(whole.keys("child"), [""; 0]);
        assert_eq!(whole.relation("parent").partitions, None);
        let numbers: Vec<_> = whole.relation("đơn_hàng").known_columns().iter().map(|one| one.number).collect();
        assert_eq!(numbers, [Some(2), Some(3)]);
    })
    .await;
}

#[tokio::test]
async fn every_kind_of_column() {
    on_each_version(async |db| {
        db.execute(
            r#"CREATE SCHEMA other; CREATE TYPE other.status AS ENUM ('new');
               CREATE DOMAIN positive AS int CHECK (VALUE > 0) DEFAULT 7;
               CREATE DOMAIN given AS text NOT NULL; CREATE DOMAIN also_given AS given;
               CREATE DOMAIN many AS positive[];
               CREATE TYPE "Pair" AS (x int, y text);
               CREATE TABLE t (
                   id bigint GENERATED ALWAYS AS IDENTITY,
                   by_default int GENERATED BY DEFAULT AS IDENTITY,
                   old serial,
                   price numeric(12, 2) NOT NULL DEFAULT 9.50,
                   name varchar(20) COLLATE "C" DEFAULT 'it''s',
                   at timestamptz(3) DEFAULT now(),
                   doubled int GENERATED ALWAYS AS (old * 2) STORED,
                   letters char(3)[][], pair "Pair", status other.status DEFAULT 'new',
                   d positive, g given, h also_given, m many, span interval day to second(2), bits bit varying(5))"#,
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        assert_eq!(
            whole.columns("t"),
            [
                "id bigint ! ++",
                "by_default integer ! ++",
                "old integer ! = nextval('t_old_seq'::regclass)",
                "price numeric(12,2) ! = 9.50",
                "name character varying(20) = 'it''s'::character varying",
                "at timestamp(3) with time zone = now()",
                "doubled integer := old * 2",
                "letters character(3)[]",
                "pair \"Pair\"",
                "status other.status = 'new'::other.status",
                // The default of a domain belongs to the domain, as in psql.
                "d positive",
                "g given !",
                "h also_given !",
                "m many",
                "span interval day to second(2)",
                "bits bit varying(5)",
            ]
        );
        let types = whole.types.unwrap();
        let kinds: Vec<_> = types.iter().map(|one| (one.name.as_str(), one.kind)).collect();
        use TypeKind::{Composite, Domain};
        assert_eq!(
            kinds,
            [
                ("Pair", Composite),
                ("also_given", Domain),
                ("given", Domain),
                ("many", Domain),
                ("positive", Domain)
            ]
        );
    })
    .await;
}

/// What 18 and 19 can and 15 cannot.
#[tokio::test]
async fn columns_and_keys_of_newer_versions() {
    for version in tandem_testkit::versions()
        .into_iter()
        .filter(|one| *one >= 18)
    {
        let db = Database::on(version).await;
        db.execute(
            "CREATE EXTENSION btree_gist;
             CREATE TABLE room (id int, during daterange, PRIMARY KEY (id, during WITHOUT OVERLAPS));
             CREATE TABLE only_one (a int PRIMARY KEY);
             CREATE TABLE t (
                 a int, doubled int GENERATED ALWAYS AS (a * 2) VIRTUAL,
                 room int, during daterange,
                 CONSTRAINT stay FOREIGN KEY (room, PERIOD during) REFERENCES room (id, PERIOD during),
                 CONSTRAINT loose FOREIGN KEY (a) REFERENCES only_one (a) NOT ENFORCED);
             INSERT INTO t (a) VALUES (NULL);
             ALTER TABLE t ADD CONSTRAINT late NOT NULL a NOT VALID",
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        // There is a NULL in `a`.
        assert_eq!(
            whole.columns("t"),
            [
                "a integer",
                "doubled integer := a * 2",
                "room integer",
                "during daterange"
            ]
        );
        assert_eq!(whole.keys("room"), ["room_pkey: primary id, during"]);
        assert_eq!(
            whole.keys("t"),
            [
                "loose: a -> public.only_one (a)",
                "stay: room, during -> public.room (id, during)"
            ]
        );
    }
}

#[tokio::test]
async fn keys_and_indexes() {
    on_each_version(async |db| {
        db.execute(
            r#"CREATE SCHEMA other; CREATE TABLE other.p (x int, y int, z int UNIQUE, PRIMARY KEY (y, x));
               CREATE TABLE t (
                   a int, b int, "C" text, r int4range, j jsonb, self int,
                   CONSTRAINT zz PRIMARY KEY (b, a),
                   CONSTRAINT nulls UNIQUE NULLS NOT DISTINCT ("C"),
                   CONSTRAINT covering UNIQUE (self) INCLUDE (a),
                   -- The order of the columns is not that of the table.
                   CONSTRAINT two FOREIGN KEY (b, a) REFERENCES other.p (y, x),
                   CONSTRAINT one FOREIGN KEY (a) REFERENCES other.p (z) DEFERRABLE,
                   CONSTRAINT again FOREIGN KEY (self) REFERENCES t (self) NOT VALID,
                   CONSTRAINT no_overlap EXCLUDE USING gist (r WITH &&),
                   CONSTRAINT positive CHECK (a > 0));
               CREATE INDEX plain ON t (a DESC NULLS LAST, "C" text_pattern_ops);
               CREATE UNIQUE INDEX mixed ON t (lower("C"), b, (a + b), "substring"("C", 1, 2)) INCLUDE (j) WHERE a > 1 AND "C" <> 'x, y';
               CREATE INDEX by_hash ON t USING hash (a);
               CREATE INDEX inside ON t USING gin (j);
               CREATE INDEX same ON t (a); UPDATE pg_index SET indisvalid = false WHERE indexrelid = 'same'::regclass;
               CREATE INDEX dying ON t (a); UPDATE pg_index SET indislive = false WHERE indexrelid = 'dying'::regclass"#,
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        assert_eq!(
            whole.keys("t"),
            [
                "zz: primary b, a",
                "again: self -> public.t (self)",
                "covering: unique self",
                "nulls: unique C",
                "one: a -> other.p (z)",
                "two: b, a -> other.p (y, x)",
            ]
        );
        assert_eq!(
            whole.indexes("t"),
            [
                "by_hash: hash a",
                "inside: gin j",
                "mixed: btree lower(\"C\") | b | (a + b) | \"substring\"(\"C\", 1, 2) unique where a > 1 AND \"C\" <> 'x, y'::text",
                "no_overlap: gist r",
                "plain: btree a | C",
                "same: btree a invalid",
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn partitions_of_partitions() {
    on_each_version(async |db| {
        db.execute(
            r#"CREATE SCHEMA attic;
               CREATE TABLE t (id int, at date, kind text, PRIMARY KEY (id, at, kind)) PARTITION BY RANGE (at);
               CREATE TABLE t_2025 PARTITION OF t FOR VALUES FROM ('2025-01-01') TO ('2026-01-01');
               CREATE TABLE t_2026 PARTITION OF t FOR VALUES FROM ('2026-01-01') TO ('2027-01-01')
                   PARTITION BY LIST (kind);
               CREATE TABLE attic."T, a" PARTITION OF t_2026 FOR VALUES IN ('a', 'b');
               CREATE TABLE t_rest PARTITION OF t_2026 DEFAULT;
               CREATE TABLE empty (a int) PARTITION BY HASH (a);
               CREATE TABLE odd (a text, b int, c text)
                   PARTITION BY RANGE (lower(a), b, (b + 1), "substring"(c, 1, 2), (c || ',(''"'), (b % 2));
               CREATE TABLE refers (id int, at date, kind text, FOREIGN KEY (id, at, kind) REFERENCES t);
               INSERT INTO t SELECT n, '2025-02-02', 'a' FROM generate_series(1, 5) AS n;
               INSERT INTO t SELECT n, '2026-02-02', 'a' FROM generate_series(1, 7) AS n;
               ANALYZE t_2025; ANALYZE attic."T, a""#,
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        assert_eq!(whole.names(), ["empty", "odd", "refers", "t"]);

        let t = whole.relation("t");
        let first = t.partitions.as_ref().unwrap();
        assert_eq!(parts(&first.by), "at");
        let bounds: Vec<_> = first
            .all
            .iter()
            .map(|one| (one.relation.name.as_str(), one.bound.as_str(), one.rows))
            .collect();
        assert_eq!(
            bounds,
            [
                ("t_2025", "FROM ('2025-01-01') TO ('2026-01-01')", Some(5)),
                ("t_2026", "FROM ('2026-01-01') TO ('2027-01-01')", None),
            ]
        );
        // `t_rest` was never counted, so nobody knows the sum.
        assert_eq!(t.rows, None);
        let second = first.all[1].partitions.as_ref().unwrap();
        assert_eq!(parts(&second.by), "kind");
        assert_eq!(second.all[0].relation.schema.as_deref(), Some("attic"));
        assert_eq!(second.all[0].relation.name, "T, a");
        assert_eq!(*second.all[0].bound, "IN ('a', 'b')");
        assert_eq!(*second.all[1].bound, "DEFAULT");

        // One key, and not one for each partition of the other side.
        assert_eq!(whole.keys("refers").len(), 1);
        // The index of the primary key and nothing else.
        assert_eq!(whole.indexes("t"), [""; 0]);

        let empty = whole.relation("empty");
        assert_eq!(empty.partitions.as_ref().unwrap().all, []);
        assert_eq!(empty.rows, Some(0));
        assert_eq!(
            parts(&whole.relation("odd").partitions.as_ref().unwrap().by),
            "lower(a) | b | b + 1 | \"substring\"(c, 1, 2) | c || ',(''\"'::text | b % 2"
        );

        db.execute("VACUUM ANALYZE t_rest").await;
        let whole = read(&session, "public").await;
        let t = whole.relation("t");
        assert_eq!(t.rows, Some(12));
        assert_eq!(t.partitions.as_ref().unwrap().all[1].rows, Some(7));
        // Its partitions stand elsewhere.
        assert_eq!(read(&session, "attic").await.names(), [""; 0]);
    })
    .await;
}

#[tokio::test]
async fn rows_are_only_there_if_the_server_has_counted() {
    on_each_version(async |db| {
        db.execute(
            "CREATE TABLE never (a int); INSERT INTO never VALUES (1);
             CREATE TABLE none (a int);
             CREATE TABLE three (a int); INSERT INTO three VALUES (1), (2), (3); ANALYZE three;
             CREATE VIEW v AS SELECT 1;
             CREATE TABLE silly (a int); UPDATE pg_class SET reltuples = 'infinity' WHERE relname = 'silly'",
        )
        .await;
        db.execute("VACUUM none").await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        let rows: Vec<_> = whole.relations.iter().map(|one| one.rows).collect();
        assert_eq!(whole.names(), ["never", "none", "silly", "three", "v"]);
        // VACUUM of an empty table did count, and found nothing.
        assert_eq!(rows, [None, Some(0), None, Some(3), None]);
    })
    .await;
}

#[tokio::test]
async fn functions_and_types_are_what_somebody_created() {
    on_each_version(async |db| {
        db.execute(
            r#"CREATE TYPE mood AS ENUM ('ok'); CREATE TYPE span AS RANGE (subtype = float8);
               CREATE DOMAIN short AS varchar(3); CREATE TYPE "Pair" AS (x int); CREATE TABLE no_type (a int);
               CREATE TYPE shell; CREATE TYPE code;
               CREATE FUNCTION code_in(cstring) RETURNS code LANGUAGE internal STRICT IMMUTABLE AS 'textin';
               CREATE FUNCTION code_out(code) RETURNS cstring LANGUAGE internal STRICT IMMUTABLE AS 'textout';
               CREATE TYPE code (INPUT = code_in, OUTPUT = code_out, LIKE = text);
               CREATE FUNCTION f() RETURNS void LANGUAGE sql AS '';
               CREATE FUNCTION f(int) RETURNS SETOF mood LANGUAGE sql AS 'SELECT ''ok''::mood';
               CREATE FUNCTION f(a int[], VARIADIC b text[], OUT x int, OUT y text) LANGUAGE sql AS 'SELECT 1, ''a''';
               CREATE FUNCTION f(OUT n int, INOUT m bigint) LANGUAGE sql AS 'SELECT 1, 1::bigint';
               CREATE FUNCTION rows_of(numeric(3, 1)) RETURNS TABLE (a int, "B" text) LANGUAGE sql AS 'SELECT 1, ''a''';
               CREATE PROCEDURE p(int, INOUT b int) LANGUAGE sql AS 'SELECT 1';
               CREATE AGGREGATE biggest(int) (SFUNC = int4larger, STYPE = int);
               CREATE FUNCTION "Tổng"(mood) RETURNS "Pair" LANGUAGE sql AS 'SELECT ROW(1)::"Pair"';
               COMMENT ON FUNCTION f(int) IS 'Says ok'; COMMENT ON TYPE mood IS 'A mood'"#,
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        let functions = whole.functions.unwrap();
        let functions: Vec<_> = functions
            .iter()
            .map(|one| {
                let returns = one.returns.as_deref().unwrap_or("-");
                let comment = one.comment.as_ref().map_or("", |comment| comment.as_str());
                format!("{}({}) {returns} {comment}", one.name, one.arguments)
            })
            .collect();
        // Those of the range `span` are made with it, and can be called like any other.
        let is_own = |one: &&String| !one.starts_with("span") && !one.starts_with("code_");
        let own: Vec<_> = functions.iter().filter(is_own).collect();
        assert_eq!(
            own,
            [
                "Tổng(mood) \"Pair\" ",
                "biggest(integer) integer ",
                "f() void ",
                "f(bigint) record ",
                "f(integer) SETOF mood Says ok",
                "f(integer[], text[]) record ",
                "p(integer, integer) - ",
                "rows_of(numeric) TABLE(a integer, \"B\" text) ",
            ]
        );
        let types = whole.types.unwrap();
        let types: Vec<_> = types.iter().map(|one| (one.name.as_str(), one.kind)).collect();
        assert_eq!(
            types,
            [
                ("Pair", TypeKind::Composite),
                ("code", TypeKind::Base),
                ("mood", TypeKind::Enum),
                ("short", TypeKind::Domain),
                ("span", TypeKind::Range),
                ("span_multirange", TypeKind::Multirange)
            ]
        );
    })
    .await;
}

/// What belongs to one is compared with `psql` in `described`. Here is what nobody would see there.
#[tokio::test]
async fn an_extension_is_known_by_its_things() {
    on_each_version(async |db| {
        db.execute(
            "CREATE SCHEMA other; CREATE EXTENSION lo SCHEMA other; CREATE EXTENSION citext;
             CREATE TYPE span AS RANGE (subtype = float8); CREATE TYPE own AS RANGE (subtype = float8);
             CREATE TABLE t (a int); CREATE TABLE ours (a int); ALTER EXTENSION lo ADD TYPE span;
             ALTER EXTENSION lo ADD TABLE t;
             -- None of these counts as a table, so none may be taken from the number of ours.
             CREATE TABLE many (a int) PARTITION BY LIST (a); CREATE TABLE one PARTITION OF many DEFAULT;
             CREATE VIEW v AS SELECT 1 AS a; CREATE SEQUENCE s; ALTER EXTENSION lo ADD TABLE one;
             ALTER EXTENSION lo ADD VIEW v; ALTER EXTENSION lo ADD SEQUENCE s;
             -- It has an element and is no array, like `point`.
             CREATE TYPE pair; CREATE FUNCTION pair_in(cstring) RETURNS pair STRICT IMMUTABLE LANGUAGE internal AS 'textin';
             CREATE FUNCTION pair_out(pair) RETURNS cstring STRICT IMMUTABLE LANGUAGE internal AS 'textout';
             CREATE TYPE pair (INPUT = pair_in, OUTPUT = pair_out, INTERNALLENGTH = 16, ELEMENT = float8,
                 SUBSCRIPT = raw_array_subscript_handler);
             -- Everything has its own numbers, so something else can have that of a table.
             INSERT INTO pg_depend VALUES ('pg_cast'::regclass, 'ours'::regclass, 0, 'pg_extension'::regclass,
                 (SELECT oid FROM pg_extension WHERE extname = 'lo'), 0, 'e')",
        )
        .await;
        let session = session(&db.login()).await;
        let list = schemas(&session).await;
        assert_eq!(info(&list, "public").unwrap().tables, Some(2), "{}", db.version());
        assert_eq!(info(&list, "other").unwrap().tables, Some(0));
        let whole = read(&session, "public").await;
        let of = |name: &str| whole.relation(name).extension.as_deref();
        assert_eq!((of("t"), of("ours")), (Some("lo"), None));
        let types = whole.types.unwrap();
        let types: Vec<_> = types.iter().map(|one| (one.name.as_str(), one.extension.as_deref())).collect();
        assert_eq!(
            types,
            [
                ("citext", Some("citext")),
                ("own", None),
                ("own_multirange", None),
                ("pair", None),
                ("span", Some("lo")),
                // 15 and 16 do not write that down.
                ("span_multirange", Some("lo")),
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn comments_come_with_what_they_are_about() {
    on_each_version(async |db| {
        db.execute(
            "CREATE TABLE t (a int, b int); COMMENT ON TABLE t IS 'Bảng'; COMMENT ON COLUMN t.b IS E'two\nlines';
             CREATE INDEX i ON t (a); COMMENT ON INDEX i IS 'not ours';
             CREATE VIEW v AS SELECT 1 AS x; COMMENT ON VIEW v IS 'A view'; COMMENT ON COLUMN v.x IS 'One'; COMMENT ON COLUMN t.ctid IS 'Nobody sees it';
             -- Everything has its own numbers, so something else can have that of the table.
             INSERT INTO pg_description VALUES ('t'::regclass, 'pg_type'::regclass, 0, 'of a type'),
                 ('t'::regclass, 'pg_type'::regclass, 1, 'of a type')",
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        let comment = |name: &str| whole.relation(name).comment.as_ref().map(|one| (**one).clone());
        assert_eq!(comment("t").as_deref(), Some("Bảng"));
        assert_eq!(comment("v").as_deref(), Some("A view"));
        let of_columns = |name: &str| -> Vec<Option<String>> {
            let columns = whole.relation(name).known_columns().iter();
            columns.map(|one| one.comment.as_ref().map(|one| (**one).clone())).collect()
        };
        assert_eq!(of_columns("t"), [None, Some("two\nlines".into())]);
        assert_eq!(of_columns("v"), [Some("One".into())]);
    })
    .await;
}

/// A view that no longer works still has its columns. Only opening it fails.
#[tokio::test]
async fn broken_views_are_read_like_others() {
    on_each_version(async |db| {
        db.execute(
            "CREATE FUNCTION divides(int) RETURNS int LANGUAGE plpgsql AS 'BEGIN RETURN 1 / $1; END';
             CREATE FUNCTION lost() RETURNS int LANGUAGE sql AS 'SELECT 1';
             CREATE VIEW breaks AS SELECT divides(0) AS x; CREATE VIEW stale AS SELECT lost() AS a;
             DELETE FROM pg_proc WHERE proname = 'lost'",
        )
        .await;
        let session = session(&db.login()).await;
        let whole = read(&session, "public").await;
        assert_eq!(whole.columns("breaks"), ["x integer"]);
        assert_eq!(whole.columns("stale"), ["a integer"]);
    })
    .await;
}
