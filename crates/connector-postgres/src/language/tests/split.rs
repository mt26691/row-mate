//! What is one statement.

use super::{split, statements};

#[track_caller]
fn one(text: &str) {
    assert_eq!(statements(text), [text]);
    assert_eq!(
        statements(&format!("SELECT 1;{text};SELECT 2")),
        ["SELECT 1", text, "SELECT 2"],
        "between others"
    );
}

/// The quote or comment in `text` is not closed, so nothing below is a statement of its own.
#[track_caller]
fn takes_the_rest(text: &str) {
    let whole = format!("{text}; SELECT 2;\n\nSELECT 3;");
    assert_eq!(
        statements(&format!("SELECT 1;{whole}")),
        ["SELECT 1", &whole]
    );
}

#[test]
fn nothing_to_run() {
    for text in [
        "",
        " ",
        "\r\n\t\n",
        ";",
        " ; ;; ",
        "-- SELECT 1;",
        "/* SELECT 1; */ -- x\n;",
        "\u{feff}",
    ] {
        assert_eq!(split(text), [], "{text:?}");
    }
}

#[test]
fn the_space_and_the_semicolon_are_outside() {
    assert_eq!(
        statements("\n  SELECT 1 ;;\r\n\tSELECT\n2\n; SELECT 3 \n"),
        ["SELECT 1", "SELECT\n2", "SELECT 3"]
    );
}

#[test]
fn a_semicolon_in_a_string_does_not_split() {
    one("SELECT 'a;b', ';', 'it''s;'");
    one("SELECT 'a\n;\nb'");
    one(r"SELECT 'ends with \', ';'");
    one(r"SELECT E'it\'s;', e'\\', ';'");
    one("SELECT E'a''b;\\';'");
    one(r"SELECT B'1;', x'1;', N';', U&'\0061;', U&';' UESCAPE '!'");
    one(r#"SELECT 1 AS "a;b", 2 AS "it""s;", 3 AS U&"d;""#);
}

/// PostgreSQL joins strings with a line break between them, and the second has the backslashes of the first.
#[test]
fn a_string_goes_on_in_the_next_line() {
    one("SELECT E'a'\n'b\\'c;'");
    one("SELECT E'a' -- it's;\n  'b\\'c;'");
    // In one line, the second is a string of its own, without escapes.
    assert_eq!(
        statements(r"SELECT E'a' 'b\'; SELECT 2"),
        [r"SELECT E'a' 'b\'", "SELECT 2"]
    );
    assert_eq!(
        statements("SELECT 'a'\n'b\\'; SELECT 2"),
        ["SELECT 'a'\n'b\\'", "SELECT 2"]
    );
}

/// The letter in front of a quote counts only if it is not the end of a name.
#[test]
fn a_name_in_front_of_a_string() {
    assert_eq!(
        statements(r"SELECT date'\'; SELECT 2"),
        [r"SELECT date'\'", "SELECT 2"]
    );
    assert_eq!(
        statements(r"SELECT ée'\'; SELECT 2"),
        [r"SELECT ée'\'", "SELECT 2"]
    );
    assert_eq!(
        statements(r"SELECT 1e'\'; SELECT 2"),
        [r"SELECT 1e'\'", "SELECT 2"]
    );
}

#[test]
fn a_semicolon_in_a_dollar_quote_does_not_split() {
    one("SELECT $$a;b$$");
    one("SELECT $tag$ $$;$$ $other$; $ta$; $tag$");
    one("SELECT $Việt$;$việt$;$Việt$");
    one("DO $$ BEGIN UPDATE t SET a = 1; DELETE FROM t; END $$");
    one("SELECT $1, $2::text, '$$;'");
}

#[test]
fn a_dollar_sign_in_a_name_or_number_opens_nothing() {
    assert_eq!(
        statements("SELECT a$$; SELECT b$$"),
        ["SELECT a$$", "SELECT b$$"]
    );
    assert_eq!(
        statements("SELECT a$x$; SELECT b$x$"),
        ["SELECT a$x$", "SELECT b$x$"]
    );
    assert_eq!(
        statements("SELECT 1a$$; SELECT $1a$$; SELECT 1.5e3$$; SELECT 2"),
        ["SELECT 1a$$", "SELECT $1a$$", "SELECT 1.5e3$$", "SELECT 2"]
    );
    // Behind the number alone they do.
    one("SELECT $1$$;$$, 1$$;$$");
    one(r"SELECT $1.e'\';'");
    assert_eq!(
        statements("SELECT $; SELECT $a; SELECT $-$"),
        ["SELECT $", "SELECT $a", "SELECT $-$"]
    );
}

#[test]
fn a_semicolon_in_a_comment_does_not_split() {
    one("SELECT 1 -- one; two\n, 2");
    one("SELECT 1 /* one; /* two; */ three; */, 2");
    one("SELECT 1 /*/* ; */*/ , 2 /**;**/ + 3");
    one("SELECT 1 +-- ;\n 2 */* ; */ 3");
    // A quote in a comment is only a character, and so is the start of a comment in a quote.
    one("SELECT 1 -- it's\n, 2 /* it's \" $$ */, 3");
    one("SELECT '/*', \"--\", $$ /* $$");
}

#[test]
fn a_line_comment_ends_at_every_kind_of_line_end() {
    for end in ["\n", "\r\n", "\r"] {
        let text = format!("-- a;{end}SELECT 1;{end}SELECT 2");
        assert_eq!(statements(&text), ["SELECT 1", "SELECT 2"], "{end:?}");
    }
}

#[test]
fn what_is_not_finished_reaches_to_the_end() {
    takes_the_rest("SELECT 'a");
    takes_the_rest(r"SELECT E'a\'");
    takes_the_rest("SELECT \"a");
    takes_the_rest("SELECT $$a");
    takes_the_rest("SELECT $tag$ $$ $TAG$");
    takes_the_rest("SELECT 2 /* a");
    takes_the_rest("SELECT 2 /* a /* b */");
    takes_the_rest("/* a");
    takes_the_rest("'");
    assert_eq!(statements("SELECT E'\\"), ["SELECT E'\\"]);
}

/// The design marks the statement and not the comment above it, see `design/shots/solo-ready.light.png`.
#[test]
fn comments_around_a_statement_do_not_run() {
    assert_eq!(
        statements("-- Top customers\n/* draft */ SELECT 1 -- one\n/* two */; -- three\n"),
        ["SELECT 1"]
    );
    assert_eq!(statements("SELECT 1\n-- AND false\n"), ["SELECT 1"]);
}

/// The extension `pg_hint_plan` reads this comment. Without it the server would plan another way than the text says.
#[test]
fn a_planner_hint_runs_with_its_statement() {
    assert_eq!(
        statements(
            "-- a\n/*+ SeqScan(t) */ -- b\nSELECT 1; /*+ HashJoin(a b) */ SELECT 2; /* + */ SELECT 3"
        ),
        [
            "/*+ SeqScan(t) */ -- b\nSELECT 1",
            "/*+ HashJoin(a b) */ SELECT 2",
            "SELECT 3"
        ]
    );
}

#[test]
fn the_body_of_a_function_is_part_of_it() {
    one("CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT 2; END");
    one("create or replace procedure app.p(a int)\nbegin atomic\n  insert into t values (1);\nend");
    one(
        "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT CASE WHEN a THEN 1 ELSE 2 END; SELECT CASE 1 WHEN 1 THEN CASE 2 WHEN 2 THEN 3 END END; END",
    );
    one("CREATE FUNCTION f() RETURNS int BEGIN ATOMIC END");
    one("CREATE FUNCTION f() RETURNS int RETURN 1");
    one("CREATE FUNCTION f() RETURNS int LANGUAGE plpgsql AS $$ BEGIN RETURN 1; END; $$");
    one("CREATE /* ; */ OR -- ;\n REPLACE FUNCTION f() BEGIN ATOMIC SELECT 1; /* END; */ END");
}

/// `psql` counts these words wherever they stand, and then waits for an end that never comes.
#[test]
fn words_of_the_body_can_be_names() {
    one("CREATE FUNCTION begin() RETURNS int RETURN 1");
    one("CREATE FUNCTION app.begin() RETURNS int RETURN 1");
    one("CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT t.case, t.begin FROM t; END");
    one(
        "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT t.end FROM t; SELECT 2 AS end; SELECT 3 AS case; END",
    );
    one("CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT 1 end, 2; SELECT 3; END");
}

#[test]
fn begin_opens_a_body_only_in_a_function() {
    assert_eq!(
        statements("BEGIN; SELECT 1; END; COMMIT"),
        ["BEGIN", "SELECT 1", "END", "COMMIT"]
    );
    assert_eq!(
        statements("CREATE TABLE function (begin int); CREATE VIEW v AS SELECT 1; SELECT 2"),
        [
            "CREATE TABLE function (begin int)",
            "CREATE VIEW v AS SELECT 1",
            "SELECT 2"
        ]
    );
}

#[test]
fn the_commands_of_a_rule_are_part_of_it() {
    one(
        "CREATE RULE r AS ON INSERT TO t DO ALSO (INSERT INTO a VALUES (1); INSERT INTO b VALUES (2))",
    );
    one("CREATE OR REPLACE RULE r AS ON UPDATE TO t DO INSTEAD (SELECT 1; SELECT 2;)");
}

/// Differs from `psql`, for which everything after the open parenthesis is one statement.
#[test]
fn a_forgotten_parenthesis_does_not_swallow_the_rest() {
    assert_eq!(
        statements("SELECT count( FROM t;\nDELETE FROM t WHERE id IN (1, 2;\nSELECT 2)); SELECT 3"),
        [
            "SELECT count( FROM t",
            "DELETE FROM t WHERE id IN (1, 2",
            "SELECT 2))",
            "SELECT 3"
        ]
    );
    assert_eq!(
        statements("CREATE FUNCTION f(a int; SELECT 2"),
        ["CREATE FUNCTION f(a int", "SELECT 2"]
    );
}

#[test]
fn text_that_does_not_parse_has_the_same_borders() {
    assert_eq!(
        statements("SELEC 1; FROM; , ; \u{a0}; SELECT 2"),
        ["SELEC 1", "FROM", ",", "\u{a0}", "SELECT 2"]
    );
    assert_eq!(
        statements("SELECT 1;\0;SELECT 2"),
        ["SELECT 1", "\0", "SELECT 2"]
    );
}

/// The server says what is wrong with them. Glued to the next statement, they would make that one fail.
#[test]
fn a_psql_command_is_one_line() {
    assert_eq!(
        statements("\\d users\nSELECT 1;\n  \\set x 'a;b' \r\n\\timing\nSELECT 2"),
        [
            "\\d users",
            "SELECT 1",
            "\\set x 'a;b'",
            "\\timing",
            "SELECT 2"
        ]
    );
    assert_eq!(
        statements("SELECT 1 \\gx\nSELECT 2\\watch 5\nSELECT 3 \\g out.txt\n"),
        ["SELECT 1 \\gx", "SELECT 2\\watch 5", "SELECT 3 \\g out.txt"]
    );
    one("SELECT 1 \\; SELECT 2");
    one("SELECT a \\ b");
    assert_eq!(statements("\\"), ["\\"]);
}

/// `pg_dump` writes rows like this.
#[test]
fn rows_behind_copy_are_no_statements() {
    let dump = "COPY t (a, b) FROM stdin;\n1\tit's;\n\\N\t\\.x\n\\.\n\nSELECT 1;";
    assert_eq!(statements(dump), ["COPY t (a, b) FROM stdin", "SELECT 1"]);
    let windows = dump.replace('\n', "\r\n");
    assert_eq!(
        statements(&windows),
        ["COPY t (a, b) FROM stdin", "SELECT 1"]
    );
}

#[test]
fn copy_without_rows_ends_at_its_semicolon() {
    for copy in [
        "COPY t FROM STDIN",
        "COPY t FROM '/tmp/a'",
        "COPY (SELECT 1) TO STDOUT",
    ] {
        let text = format!("{copy};\nSELECT 1;\nCOPY u FROM STDIN; SELECT '\n\\.\n'; SELECT 2");
        assert_eq!(
            statements(&text),
            if copy.ends_with("STDIN") {
                vec![copy, "'; SELECT 2"]
            } else {
                vec![
                    copy,
                    "SELECT 1",
                    "COPY u FROM STDIN",
                    "SELECT '\n\\.\n'",
                    "SELECT 2",
                ]
            },
            "{copy}"
        );
    }
    assert_eq!(
        statements("COPY t FROM STDIN;\nSELECT 1;\nSELECT 2"),
        ["COPY t FROM STDIN", "SELECT 1", "SELECT 2"]
    );
}

#[test]
fn positions_are_bytes() {
    let composed = "-- kho\u{e1}ch h\u{e0}ng đặt\n";
    let decomposed = "-- kho\u{61}\u{301}ch h\u{61}\u{300}ng đ\u{61}\u{323}\u{302}t\n";
    for comment in [composed, decomposed, "/* 🧾👩‍💻 */ "] {
        let text = format!("{comment}SELECT 'ờ;' AS \"tên;\", $é$;$é$;{comment}SELECT 2");
        let first = comment.len();
        let found = split(&text);
        assert_eq!(found[0].range.start(), first);
        assert_eq!(
            statements(&text),
            ["SELECT 'ờ;' AS \"tên;\", $é$;$é$", "SELECT 2"]
        );
    }
}

#[test]
fn the_mark_at_the_start_of_a_file_does_not_run() {
    assert_eq!(
        statements("\u{feff}SELECT 1; SELECT 2"),
        ["SELECT 1", "SELECT 2"]
    );
}
