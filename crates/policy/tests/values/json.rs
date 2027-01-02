//! JSON, wherever it is. What is harmless stays readable, and a masked key hides its value at any depth.

use tandem_core::{ColumnMask, NameRule, Origins};
use tandem_policy::for_agent;

use crate::{each, open};

#[test]
fn a_sensitive_key_hides_its_value_at_any_depth() {
    each(&[
        (
            r#"{"email":"zz","id":7}"#,
            r#"{"email":"[masked:email]","id":7}"#,
        ),
        (
            r#"{ "a": [ { "workEmail": "zz" }, 2 ] }"#,
            r#"{ "a": [ { "workEmail": "[masked:email]" }, 2 ] }"#,
        ),
        // Whatever stands there, also nothing.
        (
            r#"{"phone":null,"pin":1234}"#,
            r#"{"phone":"[masked:phone]","pin":"[masked:pin]"}"#,
        ),
        (
            r#"{"password":{"a":["b",{"id":1}]},"id":2}"#,
            r#"{"password":"[masked:password]","id":2}"#,
        ),
        (
            r#"{"tokens":[],"id":2}"#,
            r#"{"tokens":"[masked:token]","id":2}"#,
        ),
        (
            r#"{"a":1,"email":"x","email":"y"}"#,
            r#"{"a":1,"email":"[masked:email]","email":"[masked:email]"}"#,
        ),
        // The same key in another writing.
        (
            r#"{"\u0065mail":"zz"}"#,
            r#"{"\u0065mail":"[masked:email]"}"#,
        ),
        (r#"{"Mật khẩu":"zz"}"#, r#"{"Mật khẩu":"[masked:matkhau]"}"#),
        (
            "\n[{\"email\":\"a\"}]\t",
            "\n[{\"email\":\"[masked:email]\"}]\t",
        ),
    ]);
    let deep = |value: &str| {
        format!(
            "{}{value}{}",
            r#"{"a":["#.repeat(50_000),
            "]}".repeat(50_000)
        )
    };
    let masked = deep(r#"{"email":"[masked:email]"}"#);
    assert!(open(&deep(r#"{"email":"zz"}"#)) == masked);
}

#[test]
fn what_gives_itself_away_is_masked_behind_a_harmless_key_too() {
    each(&[
        (
            r#"{"note":"ask anna@example.com"}"#,
            r#"{"note":"ask [masked:email]"}"#,
        ),
        (
            r#"{"n":4111111111111111,"m":1}"#,
            r#"{"n":"[masked:card]","m":1}"#,
        ),
        (
            r#"{"anna@example.com":{"id":1}}"#,
            r#"{"[masked:email]":{"id":1}}"#,
        ),
        (
            r#"["a\nanna@example.com\t\"b\""]"#,
            r#"["a\n[masked:email]\t\"b\""]"#,
        ),
        // The rest stays as it was written, whatever it says.
        (
            r#"["\ud83d\udc18 \u0001 \ud83d \q anna\u0040example.com \/"]"#,
            r#"["\ud83d\udc18 \u0001 \ud83d \q [masked:email] \/"]"#,
        ),
    ]);
}

/// A sensitive word in a key says something about the value. The rest of the key can be a secret itself.
#[test]
fn a_sensitive_key_is_looked_into_like_every_other() {
    each(&[
        (
            r#"{"email:anna@example.com":true}"#,
            r#"{"email:[masked:email]":true}"#,
        ),
        (
            r#"{"GET /reset?token=hunter2zq":{"n":3}}"#,
            r#"{"GET /reset?token=[masked:token]":"[masked:token]"}"#,
        ),
        (
            r#"{"postgres://app:hunter2zq@secret.example.com/x":1}"#,
            r#"{"postgres://app:[masked:password]@secret.example.com/x":"[masked:secret]"}"#,
        ),
    ]);
    // Put together here, because whoever searches repositories for keys would stop at it.
    let key = format!("ghp_{}", "4f9QzT7mKd2XwB8cVn5RhL3s");
    let left = open(&format!(r#"{{"token:{key}":{{}}}}"#));
    assert_eq!(left, r#"{"token:[masked:key]":"[masked:token]"}"#);
}

/// `has_phone` is no phone number, and a date is no password.
#[test]
fn a_key_that_only_says_something_about_a_secret_is_open() {
    for value in [
        r#"{"email":true,"wants_phone":false}"#,
        r#"{"usage":{"input_tokens":12,"output_tokens":7}}"#,
        r#"{"email_verified":"2027-01-01","password_changed_at":null}"#,
        r#"{"a":1,"wants_email":true,"note":"zz"#,
        "wants_email=true&x=1",
        "max_tokens: 1024, password_version=3",
    ] {
        assert_eq!(open(value), value);
    }
    each(&[
        // Its value is looked into all the same, and a list is no boolean.
        (
            r#"{"email_verified":"anna@example.com"}"#,
            r#"{"email_verified":"[masked:email]"}"#,
        ),
        (
            r#"{"passwords":[true,"zz"]}"#,
            r#"{"passwords":"[masked:password]"}"#,
        ),
        (
            r#"{"password":"true"}"#,
            r#"{"password":"[masked:password]"}"#,
        ),
        ("password=truely", "password=[masked:password]"),
    ]);
}

#[test]
fn json_in_a_text_in_json_is_read_too() {
    let mut value = r#"{"email":"zz","id":1}"#.to_owned();
    let mut expected = r#"{"email":"[masked:email]","id":1}"#.to_owned();
    for _ in 0..4 {
        value = serde_json::json!({ "body": value, "n": 2 }).to_string();
        expected = serde_json::json!({ "body": expected, "n": 2 }).to_string();
        let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        assert_eq!(read(&open(&value)), read(&expected));
    }
    // JSON that is a text and nothing else.
    each(&[(
        r#""{\"email\":\"zz\"}""#,
        r#""{\"email\":\"[masked:email]\"}""#,
    )]);
}

#[test]
fn json_in_the_middle_of_a_text_is_read_and_the_text_stays() {
    each(&[
        (
            r#"2027-01-01 INFO got {"email":"zz","id":1} from api"#,
            r#"2027-01-01 INFO got {"email":"[masked:email]","id":1} from api"#,
        ),
        (
            "{\"email\":\"a\"}\n{\"phone\":\"b\",\"n\":1}\n",
            "{\"email\":\"[masked:email]\"}\n{\"phone\":\"[masked:phone]\",\"n\":1}\n",
        ),
        (
            r#"{see [below]} {"email":"zz","id":1}"#,
            r#"{see [below]} {"email":"[masked:email]","id":1}"#,
        ),
        (
            r#"retry {"id":1} for anna@example.com"#,
            r#"retry {"id":1} for [masked:email]"#,
        ),
    ]);
}

/// Nobody can say where the value of the key ends.
#[test]
fn with_a_sensitive_key_json_that_cannot_be_read_is_masked_as_a_whole() {
    each(&[
        (r#"{"id":1,"email":"zz"#, "[masked]"),
        (r#"{"id":1,"email":"zz",}"#, "[masked]"),
        (r#"{"id":1,"email":"#, r#"{"id":1,"email":"#),
        (r#"{"id":1} {"email":["zz", 1"#, "[masked]"),
        (r#"{'email': 'zz'}"#, "[masked]"),
        (r#"{'email': zz}"#, "[masked]"),
        (r#"{"email" => "zz"}"#, "[masked]"),
        (r#"{"password"/**/:"hunter2zq"}"#, "[masked]"),
        (r#"{"password"/* the old one */:"hunter2zq"}"#, "[masked]"),
        (r#"{"password":/**/"hunter2zq"}"#, "[masked]"),
        ("{\"password\"://\n\"hunter2zq\"}", "[masked]"),
        (r#"{"password": b'hunter2zq'}"#, "[masked]"),
        (r#"{"password": ('hunter2zq',)}"#, "[masked]"),
        // As an array and a record write it, with quotes doubled or behind a backslash.
        (r#"{"{\"email\": \"zz\"}"}"#, "[masked]"),
        (r#"(1,"{""email"": ""zz""}")"#, "[masked]"),
        (r#"{"(1,\"{\"\"email\"\": 1}\")"}"#, "[masked]"),
        // Without one, it is a text like any other.
        (r#"{"id":1,"note":"zz"#, r#"{"id":1,"note":"zz"#),
    ]);
}

/// The server says that it is JSON, or an array or a record with JSON in it.
#[test]
fn a_column_of_json_shows_nothing_that_cannot_be_read() {
    let json = ColumnMask::Json(Origins::new());
    for (value, expected) in [
        (r#"{"id":1}"#, r#"{"id":1}"#),
        (
            r#" [1, "a", null, true, 1e5] "#,
            r#" [1, "a", null, true, 1e5] "#,
        ),
        ("{}", "{}"),
        ("12", "12"),
        ("null", "null"),
        (r#""a b""#, r#""a b""#),
        (
            r#"{"email":1,"id":1}"#,
            r#"{"email":"[masked:email]","id":1}"#,
        ),
        (r#"{"id":1"#, "[masked]"),
        (r#"{"id":1} x"#, "[masked]"),
        (r#"{"{\"id\": 1}","{\"id\": 2}"}"#, "[masked]"),
        (r#"[0:0]={"{\"id\": 1}"}"#, "[masked]"),
        (r#"(1,"{""id"": 1}")"#, "[masked]"),
        // No JSON at all, from a column of text.
        ("nothing to see", "nothing to see"),
    ] {
        let left = for_agent(Some(value), &json, &NameRule::default());
        assert_eq!(left.unwrap().as_str(), expected, "{value}");
    }
}

/// Whoever packs more often than this hides something.
#[test]
fn what_is_packed_too_often_is_masked_without_being_looked_at() {
    let mut value = "harmless enough".to_owned();
    for _ in 0..20 {
        value = serde_json::to_string(&[value]).unwrap();
    }
    let left = open(&value);
    assert!(
        left.contains("[masked]") && !left.contains("harmless"),
        "{left}"
    );
}
