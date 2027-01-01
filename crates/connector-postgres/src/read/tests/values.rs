//! Compares every value with the text of the real `psql`, in the same settings.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::process::Stdio;
use std::sync::Arc;

use arrow::array::{
    AsArray, Date32Array, Int64Array, StringArray, TimestampMicrosecondArray, UInt32Array,
};
use arrow::datatypes::TimeUnit;
use proptest::prelude::*;

use super::*;
use crate::language::tests::psql::psql;
use crate::read::values::Native;

/// Every type that is no array, with texts that it can be read from, mostly at its edges.
const TYPES: &[(&str, &[&str])] = &[
    ("bool", &["t", "f"]),
    ("int2", &["-32768", "32767", "0", "-1"]),
    ("int4", &["-2147483648", "2147483647", "0", "-10"]),
    (
        "int8",
        &["-9223372036854775808", "9223372036854775807", "0", "-10"],
    ),
    ("oid", &["0", "2147483648", "4294967295"]),
    (
        "oid8",
        &["0", "9223372036854775808", "18446744073709551615"],
    ),
    ("xid", &["0", "4294967295"]),
    ("cid", &["0", "4294967295"]),
    ("xid8", &["0", "18446744073709551615"]),
    ("tid", &["(0,1)", "(4294967295,65535)"]),
    ("pg_lsn", &["0/0", "FFFFFFFF/FFFFFFFF"]),
    ("int2vector", &["", "1 2 -3"]),
    ("oidvector", &["", "1 4294967295"]),
    (
        "numeric",
        &[
            "1.50",
            "0.000",
            "-0.0",
            "100",
            "1e-20",
            "NaN",
            "Infinity",
            "-Infinity",
            "12345678901234567890123456789012345678901234567890.10",
        ],
    ),
    (
        "float4",
        &[
            "-0",
            "1.1",
            "3.4028235e38",
            "1e-45",
            "NaN",
            "-Infinity",
            "5",
        ],
    ),
    (
        "float8",
        &[
            "-0",
            "0.30000000000000004",
            "1.7976931348623157e308",
            "5e-324",
            "NaN",
            "Infinity",
            "5",
        ],
    ),
    ("money", &["-92233720368547758.08", "1234.50", "0"]),
    (
        "date",
        &[
            "2026-02-01",
            "infinity",
            "-infinity",
            "4714-11-24 BC",
            "0001-12-31 BC",
            "0001-01-01",
            "1582-10-10",
            "1900-02-28",
            "1969-12-31",
            "1970-01-01",
            "2000-02-29",
            "9999-12-31",
            "10000-01-01",
            "5874897-12-31",
        ],
    ),
    (
        "timestamp",
        &[
            "2026-02-01 10:12:07",
            "infinity",
            "-infinity",
            "4714-11-24 00:00:00 BC",
            "0001-12-31 23:59:59.5 BC",
            "0001-01-01 00:00:00",
            "1969-12-31 23:59:59.999999",
            "1970-01-01 00:00:00.000001",
            "2000-02-29 23:59:59.1",
            "2026-02-01 10:12:07.120",
            "2016-12-31 23:59:60",
            "2026-02-01 24:00:00",
            "9999-12-31 23:59:59.999999",
            "10000-01-01 00:00:00",
            "294276-12-31 23:59:59.999999",
        ],
    ),
    (
        "timestamptz",
        &[
            "2026-02-01 10:12:07+00",
            "infinity",
            "-infinity",
            "4714-11-25 00:00:00+00 BC",
            "0001-12-31 23:59:59.5+00 BC",
            "1800-01-01 00:00:00+00",
            "1910-01-01 00:00:00+00",
            "1944-06-06 06:30:00+00",
            "1970-01-01 00:00:00.000001+00",
            "2026-07-01 12:00:00.12+00",
            "2026-11-01 05:30:00+00",
            "2026-11-01 06:30:00+00",
            "9999-12-31 23:59:59.999999+00",
            "294276-12-31 00:00:00+00",
        ],
    ),
    (
        "time",
        &["00:00", "24:00:00", "23:59:59.999999", "10:12:07.10"],
    ),
    (
        "timetz",
        &["00:00+07:06:30", "24:00:00-15:59", "23:59:59.999999+00"],
    ),
    (
        "interval",
        &[
            "1 year 2 mons -3 days 04:05:06.70",
            "-1 year 2 days",
            "0",
            "-178000000 years",
            "00:00:00.000001",
        ],
    ),
    ("text", STRINGS),
    ("varchar", STRINGS),
    ("bpchar", STRINGS),
    ("name", STRINGS),
    ("refcursor", STRINGS),
    ("char", &["", "a", "\\200", "ế"]),
    ("bytea", &["", "\\x00ff41", "a\\\\b'"]),
    ("bit", &["1", "0101"]),
    ("varbit", &["", "0101"]),
    ("json", &[r#"{"a": 1.50,  "a": null}"#, "1", "null", "true"]),
    (
        "jsonb",
        &[r#"{"a": 1.50,  "b": null}"#, "1", "null", "true"],
    ),
    ("jsonpath", &["$.a[*] ? (@ > 1)"]),
    ("xml", &["<a b=\"1\">ế</a>", "text"]),
    ("uuid", &["A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11"]),
    ("inet", &["::1/64", "10.0.0.1", "10.0.0.1/8"]),
    ("cidr", &["10.0.0.0/8", "::/0"]),
    ("macaddr", &["08:00:2b:01:02:03"]),
    ("macaddr8", &["08:00:2b:01:02:03:04:05"]),
    ("point", &["(1.50,-0)"]),
    ("line", &["{1,-1,0.1}"]),
    ("lseg", &["[(0,0),(1,1)]"]),
    ("box", &["(1,1),(0,0)"]),
    ("path", &["[(0,0),(1,1)]", "((0,0),(1,1))"]),
    ("polygon", &["((0,0),(1,1),(1,0))"]),
    ("circle", &["<(0,0),1.5>"]),
    ("tsvector", &["a:1A 'b c':2"]),
    ("tsquery", &["a & !'b c':*"]),
    ("pg_snapshot", &["10:20:10,14,15"]),
    ("txid_snapshot", &["10:20:10,14,15"]),
    ("aclitem", &["postgres=r*w/postgres", "=r/postgres"]),
    ("regclass", &["pg_class", "0", "4294967295"]),
    ("regcollation", &["\"C\"", "0"]),
    ("regconfig", &["english"]),
    ("regdatabase", &["postgres", "0"]),
    ("regdictionary", &["simple"]),
    ("regnamespace", &["pg_catalog", "0"]),
    ("regoper", &["||/", "0"]),
    ("regoperator", &["+(integer,integer)", "0"]),
    ("regproc", &["now", "0"]),
    ("regprocedure", &["now()", "0"]),
    ("regrole", &["postgres", "0"]),
    ("regtype", &["integer", "0", "4294967295"]),
    ("int4range", &["empty", "[1,5)", "(,5)", "(,)"]),
    ("int8range", &["[1,9223372036854775807)"]),
    ("numrange", &["[1.50,2.0]", "(NaN,)"]),
    ("daterange", &["[2026-02-01,infinity)", "(,2026-02-01)"]),
    ("tsrange", &["[2026-02-01 10:12:07.10,infinity]"]),
    (
        "tstzrange",
        &["[2026-02-01 10:12:07+00,2026-07-01 00:00+00)"],
    ),
    ("int4multirange", &["{}", "{[1,3),[5,7)}"]),
    ("int8multirange", &["{[1,3),[5,)}"]),
    ("nummultirange", &["{[1.50,2.0]}"]),
    ("datemultirange", &["{[2026-02-01,infinity)}"]),
    ("tsmultirange", &["{[2026-02-01 10:12:07.10,infinity]}"]),
    ("tstzmultirange", &["{[2026-02-01 10:12:07+00,)}"]),
    // Most servers take no text for these. What `CATALOG` asks for has some of them.
    ("pg_node_tree", &[]),
    ("pg_ndistinct", &[]),
    ("pg_dependencies", &[]),
    ("pg_mcv_list", &[]),
    ("pg_brin_bloom_summary", &[]),
    ("pg_brin_minmax_multi_summary", &[]),
    ("gtsvector", &[]),
    ("ghstore", &[]),
    // `information_schema`
    ("cardinal_number", &["0", "2147483647"]),
    ("character_data", STRINGS),
    ("sql_identifier", STRINGS),
    ("time_stamp", &["2026-02-01 10:12:07.12+00", "infinity"]),
    ("yes_or_no", &["YES"]),
    // `OWN`
    ("mood", &["so so", "1", "t", "NULL"]),
    (
        "pair",
        &[
            r#"(1,2026-02-01,"a ""b""",t)"#,
            "(,,,)",
            r#"(,infinity,"",)"#,
        ],
    ),
    ("of_bool", &["t", "f"]),
    ("of_int2", &["-32768", "32767"]),
    ("of_int4", &["-2147483648", "2147483647"]),
    ("of_int8", &["-9223372036854775808", "9223372036854775807"]),
    ("of_oid", &["4294967295"]),
    ("of_date", &["2026-02-01", "infinity"]),
    ("of_timestamp", &["2026-02-01 10:12:07.10", "-infinity"]),
    ("of_timestamptz", &["2026-02-01 10:12:07.10+00", "infinity"]),
    ("of_numeric", &["1.5", "NaN"]),
    ("of_domain", &["1"]),
    ("of_array", &["{1,NULL}"]),
    ("of_pair", &["(1,,,f)"]),
    ("own_range", &["[2026-02-01,2026-02-03)"]),
    ("own_multirange", &["{[2026-02-01,2026-02-03)}"]),
    ("hstore", &[r#"a=>1, b=>NULL, "c d"=>"" "#]),
    ("citext", STRINGS),
];

/// Much of it looks like something else.
const STRINGS: &[&str] = &[
    "",
    " ",
    "NULL",
    "null",
    "t",
    "007",
    "-0",
    "+5",
    "5",
    "2026-02-01",
    "một dòng\n\tvà 'dòng' \\ nữa",
];

const OWN: &str = "
    CREATE TYPE mood AS ENUM ('so so', '1', 't', 'NULL');
    CREATE TYPE pair AS (n int, d date, t text, b boolean);
    CREATE DOMAIN of_bool AS bool;
    CREATE DOMAIN of_int2 AS int2;
    CREATE DOMAIN of_int4 AS int4;
    CREATE DOMAIN of_int8 AS int8;
    CREATE DOMAIN of_oid AS oid;
    CREATE DOMAIN of_date AS date;
    CREATE DOMAIN of_timestamp AS timestamp;
    CREATE DOMAIN of_timestamptz AS timestamptz;
    CREATE DOMAIN of_numeric AS numeric(9, 2);
    CREATE DOMAIN of_domain AS of_int4 CHECK (VALUE > 0);
    CREATE DOMAIN of_array AS int[];
    CREATE DOMAIN of_pair AS pair;
    CREATE TYPE own_range AS RANGE (subtype = date);
    CREATE EXTENSION hstore;
    CREATE EXTENSION citext;
    CREATE TABLE facts (a int DEFAULT 1, b int, c int);
    CREATE STATISTICS of_facts ON a, b FROM facts;
    INSERT INTO facts SELECT n % 10, n % 5, n FROM generate_series(1, 1000) AS n;
    ANALYZE facts;
    CREATE TABLE classes AS SELECT * FROM pg_class";

/// Types that no table of ours can hold, or that only the server can make.
const CATALOG: &[&str] = &[
    "SELECT adbin FROM pg_attrdef",
    "SELECT stxdndistinct, stxddependencies, stxdmcv FROM pg_statistic_ext_data",
    "SELECT attname, null_frac, n_distinct, most_common_vals, most_common_freqs, histogram_bounds
     FROM pg_stats WHERE tablename = 'facts' ORDER BY attname",
    "SELECT row(1, NULL, 'a b', true, date '2026-02-01'), facts, NULL, 'unknown', textout('a') FROM facts
     ORDER BY facts LIMIT 3",
    "SELECT pg_sleep(0)",
    "SELECT * FROM pg_type ORDER BY oid",
    // A copy, because a vacuum between the two reads changes the numbers in `pg_class` itself.
    "SELECT * FROM classes ORDER BY oid",
    "SELECT * FROM information_schema.columns ORDER BY table_schema, table_name, ordinal_position",
];

const SETTINGS: &[&[&str]] = &[
    &[
        "DateStyle = 'ISO, MDY'",
        "TimeZone = 'UTC'",
        "IntervalStyle = 'postgres'",
        "bytea_output = 'hex'",
        "extra_float_digits = 1",
    ],
    &[
        "TimeZone = 'Asia/Ho_Chi_Minh'",
        "IntervalStyle = 'iso_8601'",
    ],
    &[
        "DateStyle = 'ISO, DMY'",
        "TimeZone = 'America/New_York'",
        "bytea_output = 'escape'",
    ],
    &[
        "DateStyle = 'SQL, DMY'",
        "extra_float_digits = 0",
        "IntervalStyle = 'sql_standard'",
    ],
    &["DateStyle = 'SQL, MDY'", "TimeZone = 'Asia/Kolkata'"],
    &[
        "DateStyle = 'Postgres, DMY'",
        "TimeZone = '<+0730>-7:30'",
        "extra_float_digits = -15",
        "IntervalStyle = 'postgres_verbose'",
    ],
    &["DateStyle = 'Postgres, MDY'", "TimeZone = 'Europe/Paris'"],
    &["DateStyle = 'German'", "extra_float_digits = 3"],
    &["DateStyle = 'ISO'", "TimeZone = 'Asia/Kathmandu'"],
];

type Rows = Vec<Vec<Option<String>>>;

/// What `psql` prints for each of the statements, in one session.
fn from_psql(db: &Database, settings: &[String], statements: &[String]) -> Vec<Rows> {
    const COLUMN: char = '\u{1f}';
    const ROW: char = '\u{1e}';
    const STATEMENT: &str = "\u{1d}\n";
    const NULL: &str = "\u{1a}";
    let mut psql = psql(db.version());
    psql.args(["--no-align", "--tuples-only", "--set=ON_ERROR_STOP=1"])
        .args([
            format!("--port={}", 5500 + db.version()),
            format!("--dbname={}", db.name()),
            format!("--field-separator={COLUMN}"),
            format!("--record-separator={ROW}"),
            format!("--pset=null={NULL}"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = psql.spawn().unwrap();
    let mut script = String::new();
    for setting in settings {
        script += &format!("SET {setting};\n");
    }
    for statement in statements {
        // We take back what a statement sets, so this does it too.
        script += &format!("BEGIN;\n{statement};\nROLLBACK;\n\\echo {STATEMENT}");
    }
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(script.as_bytes()));
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && said.is_empty(), "{said}");
    let text = String::from_utf8(output.stdout).unwrap();
    let results: Vec<_> = text
        .split_terminator(STATEMENT)
        .map(|rows| {
            let cell = |cell: &str| (cell != NULL).then(|| cell.to_owned());
            let row = |row: &str| row.split(COLUMN).map(cell).collect();
            let rows = rows.strip_suffix('\n').unwrap_or(rows);
            rows.split(ROW).map(row).collect()
        })
        .collect();
    assert_eq!(results.len(), statements.len());
    results
}

/// Runs each statement in both, and returns the types of our batches, one list for each statement.
async fn compare(
    db: &Database,
    session: &PostgresSession,
    settings: &[String],
    statements: &[String],
) -> Vec<Vec<Vec<ArrayRef>>> {
    let ours = settings.iter().map(|setting| format!("SET {setting}"));
    for text in std::iter::once("RESET ALL".to_owned()).chain(ours) {
        assert_eq!(run(session, &text).await.0, Ok(Extent::All), "{text}");
    }
    let mut all = Vec::new();
    for (statement, expected) in statements.iter().zip(from_psql(db, settings, statements)) {
        let (end, rows) = run_into(session, statement, 1_000_000, Collector::new()).await;
        assert_eq!(end, Ok(Extent::All), "{statement}");
        assert_eq!(rows.rows(), expected.len() as u64, "{statement}");
        let columns = rows.columns().unwrap();
        for (at, column) in columns.iter().enumerate() {
            let found = texts(&rows, at);
            assert_eq!(found.len(), expected.len());
            for (row, (found, expected)) in found.iter().zip(&expected).enumerate() {
                assert_eq!(expected.len(), columns.len(), "{statement}");
                assert_eq!(
                    found, &expected[at],
                    "row {row} of {} with {settings:?}: {statement}",
                    column.type_name
                );
            }
        }
        let batches = rows.batches().iter().map(|batch| batch.columns().to_vec());
        all.push(batches.collect());
    }
    all
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

fn is_text(values: &ArrayRef) -> bool {
    values.data_type() == &DataType::Utf8
}

/// Makes the table `every_type`: a column for each type of the server and one for arrays of it, and in each row one
/// value of each type.
async fn every_type(db: &Database) -> usize {
    db.execute(OWN).await;
    let found = db
        .value(
            "SELECT string_agg(t.typname || ' ' || quote_ident(n.nspname) || ' ' || (t.typarray <> 0), ',')
             FROM pg_type AS t JOIN pg_namespace AS n ON n.oid = t.typnamespace
             WHERE t.typtype NOT IN ('c', 'p') AND NOT EXISTS (SELECT FROM pg_type AS e WHERE e.typarray = t.oid)
                OR t.typname = 'pair'",
        )
        .await;
    let found: BTreeMap<_, _> = found
        .split(',')
        .map(|found| {
            let mut words = found.split(' ');
            let name = words.next().unwrap();
            let schema = words.next().unwrap();
            (name, (schema, words.next() == Some("true")))
        })
        .collect();
    let known: BTreeSet<_> = TYPES.iter().map(|(name, _)| *name).collect();
    let forgotten: Vec<_> = found.keys().filter(|name| !known.contains(*name)).collect();
    assert!(forgotten.is_empty(), "no value of {forgotten:?} is tested");

    let (mut columns, mut lists) = (vec!["nr int".to_owned()], Vec::new());
    let most = TYPES.iter().map(|(_, values)| values.len()).max().unwrap();
    let mut rows = vec![Vec::new(); most];
    for (name, values) in TYPES {
        let Some((schema, has_array)) = found.get(name) else {
            continue;
        };
        let of = format!("{schema}.\"{name}\"");
        let mut values = owned(values);
        if *name == "interval" && db.version() >= 17 {
            values.extend(owned(&["infinity", "-infinity"]));
        }
        let values: Vec<_> = values
            .iter()
            .map(|value| format!("$v${value}$v$::{of}"))
            .collect();
        columns.push(format!("\"{name}\" {of}"));
        for (at, row) in rows.iter_mut().enumerate() {
            row.push(values.get(at).map_or("NULL", |value| value).to_owned());
        }
        if *has_array {
            columns.push(format!("\"{name}[]\" {of}[]"));
            for (at, row) in rows.iter_mut().enumerate() {
                row.push(match at {
                    0 => format!(
                        "ARRAY[{}]::{of}[]",
                        [&values[..], &["NULL".into()]].concat().join(", ")
                    ),
                    1 => format!("ARRAY[]::{of}[]"),
                    _ => "NULL".into(),
                });
            }
        }
    }
    for (at, row) in rows.iter().enumerate() {
        lists.push(format!("({at}, {})", row.join(", ")));
    }
    let columns = columns.join(", ");
    db.execute(&format!(
        "CREATE TABLE every_type ({columns}); INSERT INTO every_type VALUES {}",
        lists.join(", ")
    ))
    .await;
    most
}

#[tokio::test]
async fn every_type_has_the_text_of_psql() {
    on_each_version(async |db| {
        let rows = every_type(&db).await;
        let session = session(&db.login()).await;
        let mut statements = vec!["SELECT * FROM every_type ORDER BY nr".to_owned()];
        // Each on its own too, or an odd one next to it would hide what becomes of it.
        statements.extend((0..rows).map(|nr| format!("SELECT * FROM every_type WHERE nr = {nr}")));
        for settings in SETTINGS {
            compare(&db, &session, &owned(settings), &statements).await;
        }
        let catalog: Vec<_> = CATALOG.iter().map(|text| text.replace('\n', " ")).collect();
        compare(&db, &session, &[], &catalog).await;
    })
    .await;
}

const MICROSECONDS: DataType = DataType::Timestamp(TimeUnit::Microsecond, None);

#[tokio::test]
async fn what_can_be_built_again_is_native() {
    on_each_version(async |db| {
        db.execute("CREATE DOMAIN a_day AS date; CREATE DOMAIN positive AS int8 CHECK (VALUE > 0)")
            .await;
        let session = session(&db.login()).await;
        for (value, expected) in [
            ("true", DataType::Boolean),
            ("NULL::bool", DataType::Boolean),
            ("'-32768'::int2", DataType::Int16),
            ("-2147483648", DataType::Int32),
            ("'-9223372036854775808'::int8", DataType::Int64),
            ("4294967295::oid", DataType::UInt32),
            ("1::positive", DataType::Int64),
            ("'2026-02-01'::a_day", DataType::Date32),
            ("'0001-01-01'::date", DataType::Date32),
            ("'9999-12-31'::date", DataType::Date32),
            ("'2000-02-29'::date", DataType::Date32),
            ("'2026-02-01 10:12:07.12'::timestamp", MICROSECONDS),
            ("NULL::timestamp", MICROSECONDS),
            // Nobody else writes five digits like PostgreSQL does.
            ("'10000-01-01'::date", DataType::Utf8),
            ("'0044-03-15 BC'::date", DataType::Utf8),
            ("'infinity'::timestamp", DataType::Utf8),
            // The offset of the server's text would be lost.
            ("'2026-02-01 10:12:07+00'::timestamptz", DataType::Utf8),
            ("1.50", DataType::Utf8),
            ("5::numeric", DataType::Utf8),
            ("5::float8", DataType::Utf8),
            ("'5'::text", DataType::Utf8),
            ("'5'::xid", DataType::Utf8),
            ("'pg_class'::regclass", DataType::Utf8),
            ("'{1}'::int[]", DataType::Utf8),
        ] {
            let (_, rows) = run(&session, &format!("SELECT {value}")).await;
            let found = rows.batches()[0].column(0).data_type();
            assert_eq!(found, &expected, "{value}");
        }
    })
    .await;
}

#[tokio::test]
async fn an_odd_value_makes_only_its_own_batch_text() {
    const ODD: &str = "
        SELECT n, NULLIF(n::int8 % 7, 3), CASE WHEN n % 3 > 0 THEN n % 2 = 0 END,
               CASE n % 20011 WHEN 5000 THEN 'infinity' ELSE date '0001-01-01' + n * 70 END,
               CASE n % 20011 WHEN 9000 THEN '-infinity' ELSE timestamp '2026-01-01' + n * interval '1.1 s' END,
               CASE n % 1000 WHEN 999 THEN 'infinity' WHEN 7 THEN NULL ELSE date '2026-01-01' - n END
        FROM generate_series(1, 50000) AS n";
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let statements = [ODD.replace('\n', " ")];
        let batches = compare(&db, &session, &[], &statements).await;
        let (mut native, mut odd) = ([0; 6], [0; 6]);
        for batch in &batches[0] {
            for (at, values) in batch.iter().enumerate() {
                let has_odd = is_text(values)
                    && values
                        .as_string::<i32>()
                        .iter()
                        .flatten()
                        .any(|text| text.ends_with("infinity"));
                assert_eq!(is_text(values), has_odd, "column {at}");
                *if has_odd {
                    &mut odd[at]
                } else {
                    &mut native[at]
                } += 1;
            }
        }
        assert!(native[..5].iter().all(|batches| *batches > 0), "{native:?}");
        assert!(
            odd[..3] == [0; 3] && odd[3..].iter().all(|batches| *batches > 0),
            "{odd:?}"
        );
    })
    .await;
}

/// `SELECT 01/02/2026` must never become a day by guessing.
#[tokio::test]
async fn a_setting_that_changes_on_the_way_changes_no_text() {
    const CHANGES: &str = "
        SELECT set_config('DateStyle', (ARRAY['ISO', 'SQL, DMY', 'SQL, MDY', 'German', 'Postgres'])[n / 9000 + 1], false),
               set_config('TimeZone', CASE WHEN n % 2 = 0 THEN 'UTC' ELSE 'Asia/Ho_Chi_Minh' END, false),
               date '2026-01-02' + n % 300, timestamp '2026-01-02 03:04:05' + n * interval '1 minute',
               timestamptz '1900-01-02 03:04:05+00' + n * interval '1 day'
        FROM generate_series(0, 44999) AS n";
    on_each_version(async |db| {
        let session = session(&db.login()).await;
        let statements = [
            CHANGES.replace('\n', " "),
            "SELECT date '2026-01-02'".into(),
        ];
        let batches = compare(&db, &session, &owned(&["DateStyle = 'ISO'"]), &statements).await;
        for column in [2, 3] {
            let texts = batches[0].iter().filter(|batch| is_text(&batch[column]));
            let texts = texts.count();
            assert!(
                (1..batches[0].len()).contains(&texts),
                "{texts} batches are text"
            );
        }
    })
    .await;
}

fn bytes(rows: &Collector) -> usize {
    let batches = rows.batches().iter();
    batches.map(|batch| batch.get_array_memory_size()).sum()
}

#[tokio::test]
async fn a_million_integers_take_less_memory_than_their_text() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let mut sizes = Vec::new();
    for of in ["int4", "int8", "text"] {
        let text = format!("SELECT generate_series(1, 1000000)::{of}");
        let (end, rows) = run_into(&session, &text, 1_000_000, Collector::new()).await;
        assert_eq!((end, rows.rows()), (Ok(Extent::All), 1_000_000));
        sizes.push(bytes(&rows));
    }
    let [int4, int8, text] = sizes[..] else {
        unreachable!()
    };
    assert!(
        int4 < 4_200_000 && int8 < 8_200_000 && text > 9_800_000,
        "{sizes:?}"
    );
}

/// Whoever counts them counts what was reserved, and can give back only what nobody else holds.
#[tokio::test]
async fn a_batch_reserves_nothing_and_shares_nothing() {
    let db = Database::on(18).await;
    let session = session(&db.login()).await;
    let text =
        "SELECT n, n = 5, NULLIF(n, 9), NULLIF(n = 5, true), 'text ' || n, NULLIF(n::text, '9'),
                       CASE n WHEN 9 THEN 'infinity' ELSE date '2026-01-01' + n END, NULL
                FROM generate_series(1, 20001) AS n";
    let (end, rows) = run_into(&session, text, 1_000_000, Collector::new()).await;
    assert_eq!(end, Ok(Extent::All));
    for (at, values) in rows
        .batches()
        .iter()
        .flat_map(|batch| batch.columns())
        .enumerate()
    {
        let column = at % 8;
        let data = values.to_data();
        let nulls = data.nulls().map(|nulls| nulls.buffer());
        for buffer in data.buffers().iter().chain(nulls) {
            assert_eq!(buffer.capacity(), buffer.len(), "column {column}");
            // `data` is the other one.
            assert_eq!(buffer.strong_count(), 2, "column {column}");
        }
        assert_eq!(Arc::strong_count(values), 1, "column {column}");
    }
}

const NATIVE: [Native; 7] = [
    Native::Boolean,
    Native::Int2,
    Native::Int4,
    Native::Int8,
    Native::Oid,
    Native::Date,
    Native::Timestamp,
];

fn read(native: Native, text: &str) -> ArrayRef {
    native.read(StringArray::from(vec![text]))
}

#[test]
fn what_is_only_similar_stays_text() {
    for text in [
        "",
        "-",
        "-0",
        "+5",
        "007",
        " 5",
        "5 ",
        "5.0",
        "1e3",
        "٥",
        "9223372036854775808",
        "true",
        "T",
        "01/02/2026",
        "01-02-2026",
        "01.02.2026",
        "2026-2-1",
        "2026-02-30",
        "2026-13-01",
        "2026-00-10",
        "2026-01-00",
        "1900-02-29",
        "0000-01-01",
        "10000-01-01",
        "+2026-01-01",
        "2026-02-01 BC",
        "2026-02-01T10:12:07",
        "2026-02-01 10:12",
        "2026-02-01 24:00:00",
        "2026-02-01 23:60:00",
        "2026-02-01 23:59:60",
        "2026-02-01 10:12:07.",
        "2026-02-01 10:12:07.0",
        "2026-02-01 10:12:07.10",
        "2026-02-01 10:12:07.1234567",
        "2026-02-01 10:12:07+07",
        "2026-02-01 10:12:07 BC",
    ] {
        for native in NATIVE {
            let found = read(native, text);
            assert!(
                is_text(&found) && written(&found) == [Some(text.to_owned())],
                "{text}"
            );
        }
    }
}

proptest! {
    /// Whatever a server, a pooler or a function makes of a value.
    #[test]
    fn no_text_changes(
        text in prop_oneof![
            "[-+]?0{0,2}[0-9]{1,20}",
            "[0-9]{4}-[01][0-9]-[0-3][0-9]",
            "[0-9]{4}-[01][0-9]-[0-3][0-9] [0-2][0-9]:[0-6][0-9]:[0-6][0-9](\\.[0-9]{0,7})?",
            "[0-9]{2}[-/.][0-9]{2}[-/.][0-9]{4}",
            "[tf0-9 :.+BC-]{0,20}",
            "\\PC{0,20}",
        ],
    ) {
        for native in NATIVE {
            prop_assert_eq!(written(&read(native, &text)), [Some(text.clone())]);
        }
    }

    /// Or a result would take more memory than it has to, and nobody would see why.
    #[test]
    fn what_a_server_writes_becomes_a_number(
        integer in any::<i64>(),
        oid in any::<u32>(),
        // From 0001-01-01 to 9999-12-31.
        day in -719_162..2_932_897_i32,
        time in 0..86_400_000_000_i64,
    ) {
        let moment = i64::from(day) * 86_400_000_000 + time;
        let numbers: [(Native, ArrayRef); 5] = [
            (Native::Int8, Arc::new(Int64Array::from(vec![integer]))),
            (Native::Oid, Arc::new(UInt32Array::from(vec![oid]))),
            (Native::Date, Arc::new(Date32Array::from(vec![day]))),
            (Native::Timestamp, Arc::new(TimestampMicrosecondArray::from(vec![moment]))),
            (Native::Timestamp, Arc::new(TimestampMicrosecondArray::from(vec![moment - time]))),
        ];
        for (native, number) in numbers {
            let text = written(&number).remove(0).unwrap();
            prop_assert_eq!(&read(native, &text), &number, "{}", text);
        }
    }
}
