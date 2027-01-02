//! What gives itself away in a column that nothing is known against.

use crate::{each, open};

const HEAD: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9";
const BODY: &str = "eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Inp6In0";

#[test]
fn emails() {
    each(&[
        ("anna@example.com", "[masked:email]"),
        (
            "Anna <anna.b+news@mail.example.com>, by phone",
            "Anna <[masked:email]>, by phone",
        ),
        (
            "mailto:anna@example.com?subject=hi",
            "mailto:[masked:email]?subject=hi",
        ),
        ("to=anna@example.com;", "to=[masked:email];"),
        ("'anna@example.com'", "'[masked:email]'"),
        ("sent to anna@example.com.", "sent to [masked:email]."),
        (
            "anna@example.com,bao@example.com.vn",
            "[masked:email],[masked:email]",
        ),
        // Nobody has to mean harm for these.
        ("anna%40example.com", "[masked:email]"),
        ("?to=anna%2540example.com&x=1", "?to=[masked:email]&x=1"),
        ("anna\\u0040example.com", "[masked:email]"),
        ("anna\\x40example.com", "[masked:email]"),
        ("ａｎｎａ＠ｅｘａｍｐｌｅ．ｃｏｍ", "[masked:email]"),
        ("anna\u{200b}@example.com", "[masked:email]"),
        ("аnnа@example.com", "[masked:email]"),
        ("nguyễn.an@ví-dụ.vn", "[masked:email]"),
        ("用户@例子.公司", "[masked:email]"),
        ("o'brien@example.com", "[masked:email]"),
    ]);
}

#[test]
fn card_numbers() {
    each(&[
        ("4111111111111111", "[masked:card]"),
        (
            "paid with 4111 1111 1111 1111 today",
            "paid with [masked:card] today",
        ),
        ("4111-1111-1111-1111", "[masked:card]"),
        ("4111.1111.1111.1111", "[masked:card]"),
        ("?pay=4111+1111+1111+1111", "?pay=[masked:card]"),
        ("4111\u{a0}1111\u{a0}1111\u{a0}1111", "[masked:card]"),
        ("４１１１１１１１１１１１１１１１", "[masked:card]"),
        ("3782 822463 10005", "[masked:card]"),
        ("378282246310005", "[masked:card]"),
        ("30569309025904", "[masked:card]"),
        (
            "5555555555554444,2223003122003222",
            "[masked:card],[masked:card]",
        ),
        ("3530111333300000", "[masked:card]"),
        ("6011111111111117", "[masked:card]"),
        ("6205500000000000004", "[masked:card]"),
        // Napas, old and new.
        ("9704198526191432198", "[masked:card]"),
        ("9704 1985 2619 1432 198", "[masked:card]"),
        ("9704360000000008", "[masked:card]"),
        // A spreadsheet took it for a number.
        ("4111111111111111.0", "[masked:card].0"),
        ("card4111111111111111", "card[masked:card]"),
        ("\"4111111111111111\"", "\"[masked:card]\""),
    ]);
}

/// What follows is for the reader, as far as anybody can say where the number ends.
#[test]
fn numbers_in_groups_behind_their_name() {
    each(&[
        ("phone=(555) 123-4567 x=5", "phone=[masked:phone] x=5"),
        ("phone=0412 345 678, 5 more", "phone=[masked:phone], 5 more"),
        ("(phone=0412 345 678).", "(phone=[masked:phone])."),
        ("phone=- 5", "phone=[masked:phone]"),
        (
            "phone=0412345678\n2027-01-01 10:20:30 next",
            "phone=[masked:phone]\n2027-01-01 10:20:30 next",
        ),
        ("phone=none 5", "phone=[masked:phone] 5"),
        ("phone=\"0412\" 5", "phone=[masked:phone] 5"),
        ("pin=1234 5", "pin=[masked:pin] 5"),
        ("phone 0412 345 678", "phone 0412 345 678"),
    ]);
}

/// The brackets that close belong to the value, and nothing behind them does.
#[test]
fn texts_in_a_word_with_brackets() {
    each(&[
        (
            r#"User { id: 5, password: Some("zz"), at: 7 }"#,
            "User { id: 5, password: [masked:password], at: 7 }",
        ),
        (
            r#"{password=Some("zz")} ok"#,
            "{password=[masked:password]} ok",
        ),
        ("token=f(g('a', 'b'), 'c').d ok", "token=[masked:token] ok"),
        ("token=f('a') ('b')", "token=[masked:token] ('b')"),
        // Without a text in quotes it was always one.
        ("token=f(a) ok", "token=[masked:token]) ok"),
        (r#"a["id"] = "zz""#, r#"a["id"] = "zz""#),
        (r#"["token"] is "zz""#, r#"["token"] is "zz""#),
        // These only speak about a field.
        (
            r#"no such fields ["email"]: 3 errors"#,
            r#"no such fields ["email"]: 3 errors"#,
        ),
        (
            "no such fields ['email']: 3 errors",
            "no such fields ['email']: 3 errors",
        ),
        (
            r#"no such fields ["id","email"]: "none" ok"#,
            r#"no such fields ["id","email"]: "none" ok"#,
        ),
        (
            r#"token: see what they say ("zz") ok"#,
            r#"token: see what they say ("zz") ok"#,
        ),
    ]);
    // Nobody counts on for ever.
    let many = format!("token=f({}) ok", ["'a'"; 65].join(","));
    assert_eq!(open(&many), "token=[masked:token]");
}

#[test]
fn login_tokens() {
    let whole = format!("{HEAD}.{BODY}.c2lnbmF0dXJl");
    let cases = [
        (whole.clone(), "[masked:jwt]"),
        (
            format!("token is {whole}, see"),
            "token is [masked:jwt], see",
        ),
        // The end was cut off: in the signature, in the second part, in the first.
        (format!("{HEAD}.{BODY}"), "[masked:jwt]"),
        (format!("{HEAD}.eyJzdW"), "[masked:jwt]"),
        (HEAD[..24].to_owned(), "[masked:jwt]"),
        (format!("session={whole}; a=1"), "session=[masked:jwt]; a=1"),
        (format!("{HEAD}..iv.text.tag"), "[masked:jwt]"),
        // {"x5t":"a"}, which no usual word gives away.
        ("eyJ4NXQiOiJhIn0.c2lnbmF0dXJl".to_owned(), "[masked:jwt]"),
    ];
    for (value, expected) in cases {
        assert_eq!(open(&value), expected, "{value}");
    }
}

#[test]
fn keys_and_passwords() {
    // Put together here, because whoever searches repositories for keys would stop at them.
    let key = |begins: &str| format!("{begins}{}", "4f9QzT7mKd2XwB8cVn5RhL3s");
    for begins in [
        "ghp_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "sk_live_",
        "rk_test_",
        "whsec_",
        "sk-proj-",
        "sk-ant-api03-",
        "npm_",
        "hf_",
        "shpat_",
        "AIza",
        "ya29.",
        "GOCSPX-",
        "SG.",
        "hvs.",
        "dop_v1_",
    ] {
        let key = key(begins);
        assert_eq!(open(&key), "[masked:key]", "{begins}");
        assert_eq!(
            open(&format!("use {key} now")),
            "use [masked:key] now",
            "{begins}"
        );
    }
    assert_eq!(open(&format!("AKIA{}", "IOSFODNN7EXAMPLE")), "[masked:key]");
    assert_eq!(open(&key("tdm_")), "[masked:token]");

    let armour = |what: &str| format!("-----{what} RSA PRIVATE KEY-----");
    let (begin, end) = (armour("BEGIN"), armour("END"));
    for (value, expected) in [
        (format!("{begin}\nMIIEow\nAbc=\n{end}"), "[masked:key]"),
        (
            format!("a\n{begin}\\nMIIEow\\n{end}\\nb"),
            "a\n[masked:key]\\nb",
        ),
        // The end was cut off.
        (format!("a {begin}\nMIIEow"), "a [masked:key]"),
    ] {
        assert_eq!(open(&value), expected, "{value}");
    }

    each(&[
        (
            "postgres://app:hunter2@db.example.com/shop",
            "postgres://app:[masked:password]@db.example.com/shop",
        ),
        (
            "https://x.example.com/a?token=abc&page=2",
            "https://x.example.com/a?token=[masked:token]&page=2",
        ),
        (
            "https://x.example.com/a?access_token=abc#top",
            "https://x.example.com/a?access_token=[masked:token]",
        ),
        (
            "https://x.example.com/a?sig=abc%3D&sv=2",
            "https://x.example.com/a?sig=[masked:sig]&sv=2",
        ),
        (
            "redis://:hunter2@cache.example.com:6379",
            "redis://:[masked:password]@cache.example.com:6379",
        ),
        (
            "postgres://app:p@ss@db.example.com/shop",
            "postgres://app:[masked:password]@db.example.com/shop",
        ),
        (
            "postgres://app:hun/ter2@db.example.com/shop",
            "postgres://app:[masked:password]@db.example.com/shop",
        ),
        // The end was cut off.
        (
            "to postgres://app:hunter2",
            "to postgres://app:[masked:password]",
        ),
        // A token and no name.
        (
            "https://4f9QzT7mKd2XwB8cVn5RhL3s@git:8080/a.git",
            "https://[masked:token]@git:8080/a.git",
        ),
        (
            "host=db password=hunter2 user=app",
            "host=db password=[masked:password] user=app",
        ),
        ("pin=1", "pin=[masked:pin]"),
        (
            "Server=db;Uid=app;Pwd=hunter2;Port=1433",
            "Server=db;Uid=app;Pwd=[masked:pwd];Port=1433",
        ),
        (
            "password = 'it''s me' AND secret='a\\'b'",
            "password = [masked:password] AND secret=[masked:secret]",
        ),
        (
            "host=db password='hun ter2' user=app",
            "host=db password=[masked:password] user=app",
        ),
        (
            "api-key: \"abc def\", a: 1",
            "api-key: [masked:apikey], a: 1",
        ),
        (
            "WHERE email = 'zz' AND id = 1",
            "WHERE email = [masked:email] AND id = 1",
        ),
        (
            "Authorization: Bearer abcdef0123456789abcdef",
            "Authorization: Bearer [masked:token]",
        ),
        (
            "authorization: basic YXBwOmh1bnRlcjI=",
            "authorization: basic [masked:password]",
        ),
    ]);
}

/// Nobody knows where these end, so all that stands behind them goes too.
#[test]
fn a_value_that_begins_with_a_bracket_is_masked_to_the_end() {
    each(&[
        (
            r#"credentials={"user":"anna","key":"hunter2zq""#,
            "credentials=[masked:credential]",
        ),
        (
            "secrets=['hunter2zq','hunter3zq']",
            "secrets=[masked:secret]",
        ),
        (
            "secrets=['hunter2zq','hunter3zq'] and more",
            "secrets=[masked:secret]",
        ),
        ("secret: ['hunter2zq', 'b']", "secret: [masked:secret]"),
        ("secrets: ('hunter2zq', 'b')", "secrets: [masked:secret]"),
        ("token = {a: hunter2zq}", "token = [masked:token]"),
        (
            "password=<hunter2zq> user=app",
            "password=[masked:password] user=app",
        ),
        // A whole one ends where it ends.
        (
            r#"secrets=["hunter2zq","b"] user=app"#,
            "secrets=[masked:secret] user=app",
        ),
        // So does one that closes with neither a quote nor another bracket in it.
        (
            "password=[FILTERED] user=5",
            "password=[masked:password] user=5",
        ),
        (
            "token=(nil) err=timeout",
            "token=[masked:token] err=timeout",
        ),
        (
            "WHERE email=($1) AND id=$2",
            "WHERE email=[masked:email] AND id=$2",
        ),
        ("secret={{ vault }} user=5", "secret=[masked:secret]"),
    ]);
}

/// Where a text ends and the next one begins can be read in more ways than one, and then the farther end counts.
#[test]
fn a_text_that_could_end_at_two_places_is_masked_to_the_second() {
    each(&[
        (
            r#"msg="mobile=no" password="hunter2zq""#,
            r#"msg="mobile=[masked:mobile]"#,
        ),
        (
            r#"msg="token=" password="hunter2zq" id=5"#,
            r#"msg="token=[masked:token] id=5"#,
        ),
        // What stands between the two ends goes as well, whatever it is.
        (
            r#"msg="mobile=no" user="anna""#,
            r#"msg="mobile=[masked:mobile]anna""#,
        ),
        (
            "/*route='%2Fu%2Fanna%40example.com'*/ SELECT 1",
            "/*route='%2Fu%2F[masked:email]'*/ SELECT 1",
        ),
        (
            "/* token%3Dhunter2zq */ SELECT 1",
            "/* token%3D[masked:token] */ SELECT 1",
        ),
    ]);
}

/// However far the value stands from its name, and with whatever a language writes in front of it.
#[test]
fn a_value_is_found_behind_its_name_in_every_writing() {
    each(&[
        (
            "password=E'hunter2 zq' user=app",
            "password=[masked:password] user=app",
        ),
        (
            "password = b\"hunter2 zq\", a = 1",
            "password = [masked:password], a = 1",
        ),
        (
            "password            = 'hunter2zq'",
            "password            = [masked:password]",
        ),
        (
            "password =                 hunter2zq",
            "password =                 [masked:password]",
        ),
        ("secret=/hunter2zq+abc= x=1", "secret=[masked:secret] x=1"),
        (
            "secret/* the old one */='hunter2zq'",
            "secret/* the old one */=[masked:secret]",
        ),
        (
            "PGPASSWORD=hunter2zq psql",
            "PGPASSWORD=[masked:password] psql",
        ),
    ]);
}

#[test]
fn logins_in_headers_and_in_sql() {
    each(&[
        ("X-Api-Key: hunter2zq", "X-Api-Key: [masked:key]"),
        (
            "curl -H 'X-Api-Key: hunter2zq' https://example.com",
            "curl -H 'X-Api-Key: [masked:key]' https://example.com",
        ),
        (
            "Cookie: session=hunter2zq; theme=dark\nHost: example.com",
            "Cookie: [masked:cookie]\nHost: example.com",
        ),
        (
            "set-cookie: sid=hunter2zq; Path=/; HttpOnly",
            "set-cookie: [masked:cookie]",
        ),
        (
            "Authorization: Token hunter2zq",
            "Authorization: Token [masked:token]",
        ),
        (
            "Authorization: Token token=\"hunter2zq\", nonce=\"b\"\nHost: a",
            "Authorization: Token [masked:token]\nHost: a",
        ),
        (
            "\"Authorization: Bearer hunter2zq\" -v",
            "\"Authorization: Bearer [masked:token]\" -v",
        ),
        ("Authorization: hunter2zq", "Authorization: [masked:token]"),
        (
            "ALTER ROLE app PASSWORD 'hunter2zq'",
            "ALTER ROLE app PASSWORD [masked:password]",
        ),
        (
            "create user app encrypted password 'hunter2 zq' valid until 'x'",
            "create user app encrypted password [masked:password] valid until 'x'",
        ),
        (
            "CREATE USER app IDENTIFIED BY 'hunter2zq'",
            "CREATE USER app IDENTIFIED BY [masked:password]",
        ),
    ]);
}

#[test]
fn what_is_made_of_a_password_before_it_is_stored() {
    let salted = "N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy";
    for value in [
        format!("$2b$10${salted}"),
        format!("$2a$12${salted}"),
        format!("$argon2id$v=19$m=65536,t=3,p=4${salted}"),
        format!("$6$rounds=5000${salted}"),
        format!("SCRAM-SHA-256$4096:{salted}$abc=:def="),
    ] {
        assert_eq!(open(&format!("was {value} now")), "was [masked:hash] now");
    }
}

#[test]
fn what_is_packed_is_found_as_well() {
    each(&[
        // "write to anna@example.com"
        ("d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ==", "[masked]"),
        (
            "body=d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ== end",
            "body=[masked] end",
        ),
        // Cut off in the middle of the last letter of "về".
        ("d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbSB24bu", "[masked]"),
        // And once more behind something harmless.
        (
            "aGVsbG8gd29ybGQ= d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ==",
            "aGVsbG8gd29ybGQ= [masked]",
        ),
        // {"email":"zz"}
        ("eyJlbWFpbCI6Inp6In0=", "[masked]"),
        ("\\x616e6e61406578616d706c652e636f6d", "[masked]"),
        (
            "{\"\\\\x616e6e61406578616d706c652e636f6d\",NULL}",
            "{\"[masked]\",NULL}",
        ),
        // Inside something that is no text in whole.
        ("\\xff616e6e61406578616d706c652e636f6d", "[masked]"),
    ]);
}

#[test]
fn several_in_one_text_are_masked_each_for_itself() {
    each(&[
        (
            "anna@example.com paid with 4111 1111 1111 1111, ref 20270101",
            "[masked:email] paid with [masked:card], ref 20270101",
        ),
        // One begins in the other and ends behind it.
        ("token=x4111 1111 1111 1111, ok", "token=[masked:token], ok"),
    ]);
}
