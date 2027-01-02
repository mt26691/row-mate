//! Values that look a little like a secret and are none. If agents got masks for these, people would switch something off.

use crate::open;

#[test]
fn everyday_values_stay_as_they_are() {
    for value in [
        // Order numbers, and numbers that count.
        "ORD-2027-000123456",
        "4111111111111112",
        "1234567890123456",
        "0.4111111111111111",
        "4111111111111111.25",
        "12 345 678",
        // A bar code, a large id, and a card with a length that hardly any has.
        "4006381333931",
        "4000000000006",
        "4000000000000000006",
        "1152921504606846976",
        // Times in seconds, in microseconds and as people write them.
        "1767225600",
        "1767225600123456",
        "2027-01-01 10:20:30.123456+07",
        "20270101102030",
        // Ids and hashes.
        "4111111111111111a1b2c3d4e5f60718",
        "3f2504e0-4f89-41d3-9a0c-0305e82c3301",
        "41111111-1111-1111-8111-111111111111",
        "4111-1111-1111-1111a0b1",
        "da39a3ee5e6b4b0d3255bfef95601890afd80709",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=",
        "01ARZ3NDEKTSV4RRFFQ69G5FAV",
        "cus_NffrFeUfNV2Hib",
        // Phone numbers in a text are a known limit.
        "+84 90 123 45 67",
        // Signs that emails have too.
        "package@1.4.2",
        "@mention hello",
        "a @ b",
        "git@host",
        "50% @ 10.5",
        // Words that keys begin with.
        "sk-SK",
        "a task-force-of-many-people-in-one-place",
        "hf_transfer",
        "sk-preklad-tejto-stranky",
        "risk-2027-a1b2c3d4e5f6a7b8",
        "SG.",
        "AIza",
        "begin and end",
        // Base64 of a picture, and words that could be base64.
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJ",
        "internationalization",
        // Addresses without a secret.
        "https://example.com:8443/a/b?page=2&sort=name",
        "http://[2001:db8::1]:8080/",
        "http://localhost:8080",
        "https://example.com:8443/@anna/posts",
        "//cdn.example.com/x.js",
        // Settings and code whose names say nothing.
        "host=db port=5432 user=app",
        "a == b && token != c",
        "token == c && token <= d",
        "src/**/*.rs /* all of them */",
        "the cookie: none was set",
        "cookie: none",
        "authorization: not needed",
        "authorization: required",
        r#"{"authorization":"required","cookie":"none"}"#,
        "Accept: */*\nAccept-Language: */*\n",
        "the password it's yours, and the password I'm using",
        "a password costs $5, and another one $6",
        "it costs $12.50, or $2b in all",
        "$1$ and $5$",
        "ALTER ROLE app PASSWORD NULL",
        "one\ntwo\nsix\nten",
        "https://anna@example:8443/a",
        "x::text",
        "{see the other order}",
        "[x] done, [ ] open",
        "{1,2,3}",
        "{\"a b\",c}",
        "(1,\"a b\",)",
        "[2027-01-01,2027-02-01)",
        "'a':1 'b':2",
        "1 day 02:03:04",
        "192.168.0.1/24",
        "08:00:2b:01:02:03",
        "\\xdeadbeef",
        "\\xnothing",
        "\\x6",
        "%",
        "100%41",
        "\\",
        "\"",
        "eyJ",
        "🐘 🐘🐘",
        "\u{0}\u{1}",
    ] {
        assert_eq!(open(value), value);
    }
}
