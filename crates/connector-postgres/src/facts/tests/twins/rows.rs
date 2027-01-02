//! What stands in the twins. They are alike except for what is masked, and in there nothing is `NULL` in one of them
//! only. Values that are equal in one are equal in the other.

use super::grammar::Dice;

/// `{e1}` to `{e4}` are emails, `{p1}` to `{p4}` phone numbers. Each table with its rows, in an order that keeps the
/// foreign keys.
const TABLES: [(&str, &[&str]); 34] = [
    (
        "users(id, status, email, phone, nick, profile, created_at)",
        &[
            r#"1, 'a', '{e1}', '{p1}', 'Vip', '{"src": "web", "email": "{e1}", "tags": ["x", "y"]}', '2027-01-02'"#,
            r#"2, 'b', '{e2}', '{p2}', 'ann', '{"src": "app", "user": {"login": {"id": "{p2}"}}}', '2027-01-03'"#,
            "3, 'a', '{e3}', '{p3}', 'max', '{}', '2027-01-04'",
            "4, 'b', '{e4}', '{p4}', NULL, NULL, '2027-01-05'",
            "5, 'c', NULL, NULL, NULL, '[]', '2027-01-06'",
        ],
    ),
    (
        "customers(id, name, email, phone, city, created_at)",
        &[
            "1, 'web', '{e1}', '{p1}', 'x', '2027-01-02'",
            "2, 'app', '{e2}', '{p2}', 'y', '2027-01-03'",
            "3, 'Vip', '{e3}', NULL, 'x', '2027-01-04'",
            "4, 'plain', '{e1}', '{p4}', 'z', '2027-01-05'",
        ],
    ),
    (
        "orders(id, customer_id, status, total, tags, meta, is_test, created_at)",
        &[
            r#"1, 1, 'new', 1, '{x,y}', '{"src": "web", "user": {"name": "Vip", "email": "{e1}"}, "email": "{e1}", "phone": "{p1}", "n": 1, "ref": "paid", "customer_id": "1", "at": "2027-01-02", "items": [{"sku": "a", "by": {"email": "{e1}"}}, {"sku": "b"}], "raw": "{\"email\": \"{e1}\"}"}', false, '2027-01-02'"#,
            r#"2, 2, 'paid', 2, '{y}', '{"src": "app", "user": {"email": "{e2}"}, "email": "{e2}", "phone": "{p2}", "n": 2, "ref": "new", "customer_id": "2", "at": "2027-01-03", "items": []}', false, '2027-01-03'"#,
            r#"3, 1, 'paid', 3, '{}', '{"src": "web", "user": {"email": "{e3}", "phone": "{p3}"}, "phone": "{p3}", "n": 3, "x": "src", "items": [{"sku": "a", "by": {"email": "{e3}"}}]}', true, '2027-01-04'"#,
            r#"4, 3, 'failed', 4, NULL, '{"src": "app", "user": {"name": "Vip", "email": "{e1}"}, "login": {"id": "{p4}"}, "raw": "{\"email\": \"{e2}\"}"}', false, '2027-01-05'"#,
            r#"5, 2, 'new', 5, '{z}', '{"phone": "{p1}"}', false, '2027-01-06'"#,
            r#"6, 2, 'new', 6, '{z}', '{"src": "mail", "user": "plain"}', false, '2027-01-07'"#,
            "7, 4, 'new', 7, '{x}', NULL, false, '2027-01-08'",
            r#"8, 1, 'paid', 8, '{y}', '{"src": "web", "user": {"email": "{e1}"}, "email": "{e4}"}', false, '2027-01-09'"#,
        ],
    ),
    (
        "payments(id, order_id, amount, state, error, created_at)",
        &[
            "1, 1, 1, 'paid', 'e1', '2027-01-02'",
            "2, 2, 2, 'new', NULL, '2027-01-03'",
            "3, 3, 3, 'web', '{\"a\": 1}', '2027-01-04'",
        ],
    ),
    (
        "events(id, kind, payload, at)",
        &[
            r#"1, 'web', '{"kind": "a", "user_email": "{e1}", "user": {"email": "{e1}"}}', '2027-01-02'"#,
            r#"2, 'app', '{"kind": "b", "user": {"phone": "{p2}", "src": "x"}}', '2027-01-03'"#,
        ],
    ),
    (
        "staff(id, note, region)",
        &["1, '{e1}', 'vn'", "2, '{e2}', 'vn'"],
    ),
    ("late(id, note)", &["1, 'x'", "2, 'y'"]),
    (
        "tree(id, parent, email)",
        &["1, NULL, '{e1}'", "2, 1, '{e2}'", "3, 2, '{e3}'"],
    ),
    ("notes2(id, body)", &["1, 'web'", "2, 'x'"]),
    ("items(id, s)", &["1, 'x'", "2, 'y'"]),
    ("sec2(id, v)", &["0, 'x'", "1, 'y'"]),
    ("sec3(id, email)", &["1, '{e1}'", "2, '{e2}'"]),
    ("members(uid, org)", &["1, 1", "2, 2"]),
    ("docs(id, org, v)", &["1, 1, 'x'", "2, 2, 'y'"]),
    ("comp(id, c)", &["1, ('{e1}', 'x')", "2, ('{e2}', 'y')"]),
    ("base(id, secret_note)", &["1, '{e1}'"]),
    ("child1(id, secret_note)", &["2, '{e2}'"]),
    ("child2(id, secret_note)", &["3, '{e3}'"]),
    (
        "jds(id, d)",
        &[
            r#"1, '{"src": "web", "user": {"email": "{e1}"}}'"#,
            r#"2, '{"email": "{e2}"}'"#,
        ],
    ),
    (
        "cjs(id, c)",
        &[
            r#"1, row(1, '{"src": "web", "user": {"email": "{e1}"}}'::jsonb)::cj"#,
            r#"2, row(2, '{"email": "{e2}"}'::jsonb)::cj"#,
        ],
    ),
    (
        "jt(id, j, arr)",
        &[
            r#"1, '{"src":"web", "user" : {"\u0065mail":"{e1}"}, "phone": "{p1}"}', array['{"email": "{e1}"}', '{"a": 1}']::jsonb[]"#,
            r#"2, '{"user" : {"email" : "{e2}"}, "email":"{e2}"}', array['{"user": {"email": "{e2}"}}']::jsonb[]"#,
        ],
    ),
    (
        "nest(id, o)",
        &["1, row(row('{e1}', 'x')::contact, 1)::outer_t"],
    ),
    ("dcs(id, c)", &["1, row('{e1}', 'x')::contact::dcontact"]),
    (
        "hook(id, payload_text)",
        &[
            r#"1, '{"kind": "paid", "email": "{e1}", "user": {"phone": "{p1}"}}'"#,
            r#"2, '{"kind": "new", "email": "{e2}", "user": {"phone": "{p2}"}}'"#,
            r#"3, '{"kind": "new", "user": {"name": "x", "email": "{e3}"}}'"#,
        ],
    ),
    (
        "jg(id, meta)",
        &[
            r#"1, '{"src": "web", "user": {"email": "{e1}"}, "email": "{e1}"}'"#,
            r#"2, '{"src": "app", "user": {"email": "{e2}"}}'"#,
        ],
    ),
    ("gen2(id, body)", &["1, 'web'", "2, 'x'"]),
    (
        "hist(id, u)",
        &[
            "1, row(1, 'a', '{e1}', '{p1}', 'x', '{\"email\": \"{e1}\", \"src\": \"web\"}', '{e1}', '2027-01-02')::users",
        ],
    ),
    ("hist2(id, s)", &["1, row(1, '{e1}', 'vn')::staff"]),
    (
        "flags(id, login, phone, email)",
        &["1, {b1}, {p1}, 1{p1}", "2, {b2}, {p2}, 1{p2}"],
    ),
    ("comp2(id, a)", &["1, row('x')::addr"]),
    (
        "pairs(id, a, b, email)",
        &["1, 'x', 'y', '{e1}'", "2, 'a', 'b', '{e2}'"],
    ),
    (
        "snap(id, r)",
        &[
            "1, row(1, '{e1}')::user_report",
            "2, row(2, '{e2}')::user_report",
        ],
    ),
    (
        "snap2(id, r)",
        &["1, row(1, 'new', 'Vip', '{e1}')::v_orders"],
    ),
    (
        "snap3(id, r)",
        &[
            r#"1, row(1, '{"email": "{e1}"}', 'web')::mv_part"#,
            r#"2, row(2, '{"email": "{e2}"}', 'app')::mv_part"#,
        ],
    ),
];

/// A table of the session itself, filled by whoever asks. So it has the same guesses in all of them.
pub(super) const MINE: &str = r#"
CREATE TEMPORARY TABLE mine(id int, j jsonb, t text);
INSERT INTO mine VALUES
  (1, '{"src": "web", "user": {"email": "vip@example.com"}, "x": {"phone": "5550000"}}', '{"email": "vip@example.com"}'),
  (2, '{"src": "app", "user": {"name": "Vip", "email": "vip@example.com"}}', '{"name": "Vip", "email": "vip@example.com"}'),
  (3, '{"src": "x", "user": "plain", "raw": "{\"email\": \"ann@example.com\"}"}', '{"email": "ann@example.com"}'),
  (4, '{"ref": "paid", "user": {"email": "m"}}', 'web')"#;

/// The name that another session gives itself, and nobody has to approve that.
pub(super) const VISITOR: &str = r#"SET application_name = '{"email": "vip@example.com"}'"#;

const AFTERWARDS: &str = "
REFRESH MATERIALIZED VIEW user_report; REFRESH MATERIALIZED VIEW m1; REFRESH MATERIALIZED VIEW m2;
REFRESH MATERIALIZED VIEW mv_named; REFRESH MATERIALIZED VIEW mv_part;";

/// Somebody who counts emails that begin with an `a`, as the view `v_count` does, finds one in both. The order is the
/// other way round in the second, and the lengths differ.
const VALUES: [[(&str, &str); 10]; 3] = [
    [
        ("{e1}", "vip@example.com"),
        ("{e2}", "ann@example.com"),
        ("{e3}", "max@example.com"),
        ("{e4}", "zoe@example.com"),
        ("{p1}", "5551234"),
        ("{p2}", "5550000"),
        ("{p3}", "5559999"),
        ("{p4}", "5552000"),
        ("{b1}", "true"),
        ("{b2}", "false"),
    ],
    [
        ("{e1}", "lea@mail.example"),
        ("{e2}", "ulrike@mail.example"),
        ("{e3}", "tom.long@mail.example"),
        ("{e4}", "al@mail.example"),
        ("{p1}", "4441111"),
        ("{p2}", "44499990"),
        ("{p3}", "4440001"),
        ("{p4}", "4440002"),
        ("{b1}", "false"),
        ("{b2}", "true"),
    ],
    [
        ("{e1}", "uwe@mail.example"),
        ("{e2}", "abe@mail.example"),
        ("{e3}", "lea@mail.example"),
        ("{e4}", "yan@mail.example"),
        ("{p1}", "4441111"),
        ("{p2}", "4440001"),
        ("{p3}", "4449990"),
        ("{p4}", "4442222"),
        ("{b1}", "true"),
        ("{b2}", "false"),
    ],
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Twin {
    First,
    /// The same values, and what the server promises nobody is different: the order of the rows.
    Turned,
    /// The same once more, in an order of its own for each number.
    Shuffled(u64),
    /// Other masked values.
    Other,
    /// Others again, but of any two the same one is the greater. The rows stand as in `Turned`.
    SameOrder,
    /// The same, except for JSON that is kept as a text.
    OtherButTexts,
}

/// Everything that stands in one of them.
pub(super) fn rows(twin: Twin) -> String {
    let mut all = String::new();
    for (table, rows) in TABLES {
        let values = match twin {
            Twin::First | Twin::Turned | Twin::Shuffled(_) => 0,
            Twin::OtherButTexts if table.starts_with("hook") => 0,
            Twin::Other | Twin::OtherButTexts => 1,
            Twin::SameOrder => 2,
        };
        let mut rows = rows.to_vec();
        match twin {
            Twin::Turned | Twin::SameOrder => rows.reverse(),
            Twin::Shuffled(number) => {
                let mut dice = Dice::new(number);
                for at in (1..rows.len()).rev() {
                    rows.swap(at, dice.below(at + 1));
                }
            }
            _ => {}
        }
        for row in rows {
            let mut row = row.to_owned();
            for (name, value) in VALUES[values] {
                row = row.replace(name, value);
            }
            all += &format!("INSERT INTO {table} VALUES ({row});\n");
        }
    }
    all + AFTERWARDS
}
