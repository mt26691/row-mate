//! Which statement a cursor means.

use tandem_connector_api::statement_at;

use super::split;

/// Asks for every place in a text. `picture` is the text, and under each line what a cursor in front of each character
/// means: the number of a statement, or `.` for none. The last mark of a line is for its end.
#[track_caller]
fn check(picture: &str) {
    let lines: Vec<&str> = picture.lines().collect();
    let text: Vec<&str> = lines.iter().step_by(2).map(|line| &line[1..]).collect();
    for end in ["\n", "\r\n"] {
        let text = text.join(end);
        let found = split(&text);
        let mut at = 0;
        let mut answer = String::new();
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let mark = |cursor| match statement_at(&found, cursor) {
                Some(one) => {
                    let index = found
                        .iter()
                        .position(|other| other == one)
                        .expect("one of them");
                    char::from_digit(index as u32 + 1, 10).expect("less than ten")
                }
                None => '.',
            };
            answer.push('|');
            answer.push_str(line);
            answer.push_str("\n|");
            answer.extend((0..=line.len()).map(|column| mark(at + column)));
            answer.push('\n');
            at += line.len() + end.len();
        }
        assert_eq!(answer.trim_end(), picture.trim_end(), "with {end:?}");
    }
}

#[test]
fn nothing_in_an_empty_text() {
    check("|\n|.");
    check("|\n|.\n|   \n|....");
}

#[test]
fn the_semicolon_and_the_empty_line_below_mean_the_statement_above() {
    check(
        "\
|SELECT 1;
|1111111111
|
|1
|SELECT 2;
|2222222222
|
|2",
    );
}

/// The caret of `solo-ready` in the design stands behind the semicolon.
#[test]
fn only_one_empty_line() {
    check(
        "\
|
|.
|
|.
|  SELECT 1;  
|11111111111111
|   
|1111
|
|.
|
|.
| SELECT 2
|2222222222
|
|2
|
|.",
    );
}

#[test]
fn between_two_statements_on_one_line() {
    check(
        "\
|SELECT 1;SELECT 2; SELECT 3
|1111111111222222222333333333",
    );
    check(
        "\
|SELECT 1;    SELECT 2
|1111111111111222222222",
    );
}

#[test]
fn a_statement_that_starts_on_the_last_line_of_another() {
    check(
        "\
|SELECT
|1111111
|  1; SELECT
|111112222222
|  2;
|22222",
    );
}

#[test]
fn a_comment_above_belongs_to_the_statement() {
    check(
        "\
|SELECT 1;
|1111111111
|-- two
|2222222
|/* a
|22222
|b */
|22222
|  SELECT 2;
|222222222222",
    );
}

#[test]
fn a_comment_with_an_empty_line_below_belongs_to_nothing() {
    check(
        "\
|-- Reports
|...........
|
|.
|-- one
|1111111
|SELECT 1;
|1111111111
|
|1
|-- nothing
|...........
|
|.
|SELECT 2;
|2222222222",
    );
}

#[test]
fn a_comment_behind_belongs_to_the_statement() {
    check(
        "\
|SELECT 1; -- a
|111111111111111
|SELECT 2; /* a
|222222222222222
|b */
|22222
|
|2
|SELECT 3; /* a */ SELECT 4;
|3333333333333333334444444444",
    );
}

/// Somebody may have just switched off the last condition. Behind a semicolon the same line starts something new.
#[test]
fn a_comment_below_belongs_only_to_an_unfinished_statement() {
    check(
        "\
|SELECT 1
|111111111
|-- AND false
|1111111111111
|
|1
|-- x
|.....",
    );
    check(
        "\
|SELECT 1;
|1111111111
|-- AND false
|.............",
    );
}

#[test]
fn only_comments() {
    check(
        "\
|-- SELECT 1;
|.............
|/* SELECT 2; */
|................",
    );
}

#[test]
fn semicolons_too_many() {
    check(
        "\
|;
|..
|SELECT 1;;
|11111111111
|;
|..
|SELECT 2
|222222222",
    );
}

#[test]
fn what_is_not_finished_is_meant_until_the_end() {
    check(
        "\
|SELECT 'a;
|11111111111
|
|1
|
|1
|SELECT 2;
|1111111111",
    );
}

#[test]
fn rows_behind_copy_mean_the_copy() {
    check(
        "\
|COPY t FROM stdin;
|1111111111111111111
|a;b
|1111
|\\.
|111
|
|1
|SELECT 1
|222222222",
    );
}

#[test]
fn a_psql_command() {
    check(
        "\
|\\d users
|111111111
|SELECT 1 \\gx
|2222222222222
|
|2
|\\q
|333",
    );
}

/// A file from Windows can start with a mark that the editor does not show. A cursor in front of it is at the start.
#[test]
fn the_start_of_a_file_with_a_mark() {
    let found = split("\u{feff}SELECT 1");
    assert_eq!(statement_at(&found, 0), found.first());
}
