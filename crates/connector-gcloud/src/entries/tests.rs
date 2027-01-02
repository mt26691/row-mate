use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use tandem_testkit::Watch;

use super::{End, Entry, EntryReader, Item, LARGEST};

/// As the printer of gcloud 594.0.0 writes two entries.
const TWO: &str = r#"[
  {
    "insertId": "a1",
    "jsonPayload": {
      "list": [],
      "map": {},
      "message": "lỗi \"quoted\" \\ 🧾 \u0001 [{",
      "none": null,
      "order_id": 9007199254740993,
      "rate": 1e-07,
      "total": 8841.0
    },
    "labels": {
      "b": "1"
    },
    "logName": "projects/shop-dev/logs/stdout",
    "receiveTimestamp": "2027-01-01T02:59:59.9Z",
    "resource": {
      "labels": {
        "location": "asia-southeast1",
        "service_name": "checkout-api"
      },
      "type": "cloud_run_revision"
    },
    "severity": "ERROR",
    "timestamp": "2027-01-01T02:59:59.123456789Z",
    "trace": "projects/shop-dev/traces/4f"
  },
  {
    "insertId": "a2",
    "logName": "projects/shop-dev/logs/stdout",
    "textPayload": "two\nlines",
    "timestamp": "2027-01-01T02:59:59Z"
  }
]
"#;

fn read(bytes: &[u8]) -> (Vec<Item>, End) {
    read_in_pieces([bytes])
}

fn read_in_pieces<'a>(pieces: impl IntoIterator<Item = &'a [u8]>) -> (Vec<Item>, End) {
    let mut reader = EntryReader::new();
    let items = pieces.into_iter().flat_map(|piece| reader.read(piece));
    let items = items.collect();
    (items, reader.finish())
}

fn entry(json: &str) -> Entry {
    let (items, end) = read(format!("[{json}]").as_bytes());
    assert_eq!(end, End::Whole);
    match <[Item; 1]>::try_from(items) {
        Ok([Item::Entry(entry)]) => *entry,
        other => panic!("no entry: {other:?}"),
    }
}

/// An entry with these fields besides its time.
fn with(fields: &str) -> Entry {
    entry(&format!(
        r#"{{{fields}, "timestamp": "2027-01-01T00:00:00Z"}}"#
    ))
}

/// What is in the list, if it is no entry.
fn raw(list: &str) -> Vec<String> {
    let (items, _) = read(list.as_bytes());
    let items = items.into_iter().filter_map(|item| match item {
        Item::Raw(text) => Some(text),
        _ => None,
    });
    items.collect()
}

#[test]
fn an_entry_has_its_fields() {
    let (items, end) = read(TWO.as_bytes());
    assert_eq!(end, End::Whole);
    let [Item::Entry(one), Item::Entry(two)] = &items[..] else {
        panic!("{items:?}");
    };
    assert_eq!(one.insert_id.as_deref(), Some("a1"));
    assert_eq!(
        one.log_name.as_deref(),
        Some("projects/shop-dev/logs/stdout")
    );
    assert_eq!(one.severity.as_deref(), Some("ERROR"));
    assert_eq!(one.service.as_deref(), Some("checkout-api"));
    assert_eq!(one.resource_type.as_deref(), Some("cloud_run_revision"));
    assert_eq!(one.trace.as_deref(), Some("projects/shop-dev/traces/4f"));
    assert_eq!(
        one.message.as_deref(),
        Some("lỗi \"quoted\" \\ 🧾 \u{1} [{")
    );
    assert_eq!(one.time.text, "2027-01-01T02:59:59.123456789Z");

    assert_eq!(two.message.as_deref(), Some("two\nlines"));
    assert_eq!(
        (&two.severity, &two.service, &two.trace, &two.resource_type),
        (&None, &None, &None, &None)
    );
}

/// The human copies it. Only the space that gcloud puts between the fields is not there.
#[test]
fn the_json_of_an_entry_has_every_field_and_digit() {
    let (items, _) = read(TWO.as_bytes());
    let Item::Entry(one) = &items[0] else {
        panic!("{items:?}");
    };
    assert_eq!(
        one.json,
        r#"{"insertId":"a1","jsonPayload":{"list":[],"map":{},"message":"lỗi \"quoted\" \\ 🧾 \u0001 [{","none":null,"order_id":9007199254740993,"rate":1e-07,"total":8841.0},"labels":{"b":"1"},"logName":"projects/shop-dev/logs/stdout","receiveTimestamp":"2027-01-01T02:59:59.9Z","resource":{"labels":{"location":"asia-southeast1","service_name":"checkout-api"},"type":"cloud_run_revision"},"severity":"ERROR","timestamp":"2027-01-01T02:59:59.123456789Z","trace":"projects/shop-dev/traces/4f"}"#
    );
    let strange = r#"{"a":" \" , : ","a":1.0,"\u0061":-0,"":1E+2,"timestamp":"2027-01-01T00:00:00Z","b\\":[1,2]}"#;
    let wide = strange.replace("\":", "\" :\t").replace(",\"", "\r\n, \"");
    assert_ne!(wide, strange);
    assert_eq!(entry(&wide).json, strange);
}

/// The worst place to cut is inside of a letter or behind a backslash, so all of them are tried.
#[test]
fn the_same_bytes_give_the_same_entries_wherever_they_are_cut() {
    let text = TWO.replace(
        "]\n",
        ", 5, \"a\\\"]\", [1, [\"}\"]], nul l , {\"timestamp\": 5} ]\n",
    );
    let bytes = text.as_bytes();
    let whole = read(bytes);
    assert_eq!(whole.0.len(), 7);
    assert_eq!(whole.1, End::Whole);
    for at in 0..=bytes.len() {
        assert!(
            read_in_pieces([&bytes[..at], &bytes[at..]]) == whole,
            "{at}"
        );
    }
    assert!(read_in_pieces(bytes.chunks(1)) == whole);
}

#[test]
fn an_entry_is_there_with_its_last_byte() {
    let mut reader = EntryReader::new();
    let mut came = Vec::new();
    for (at, byte) in TWO.bytes().enumerate() {
        for item in reader.read(&[byte]) {
            assert!(matches!(item, Item::Entry(_)));
            came.push(at);
        }
    }
    let ends: Vec<_> = TWO.match_indices("\n  }").map(|(at, _)| at + 3).collect();
    assert_eq!(came, ends);
    // Nobody can know of a number whether it goes on.
    let mut reader = EntryReader::new();
    assert_eq!(reader.read(b"[\"a\"").len(), 1);
    assert_eq!(reader.read(b",55").len(), 0);
    assert_eq!(reader.read(b",").len(), 1);
}

#[test]
fn what_is_no_entry_comes_as_it_is_and_the_others_stay() {
    let good = r#"{"textPayload": "a", "timestamp": "2027-01-01T00:00:00Z"}"#;
    for bad in [
        "5",
        "null",
        "\"a, ] \\\" b\"",
        "[]",
        "{}",
        "[1, {\"a\": 2}]",
        "{\"error\": {\"code\": 5}}",
        // A time by the order of fields would make this one an entry.
        "[\"2027-01-01T00:00:00Z\", \"a\"]",
        "{\"timestamp\": 5}",
        "{\"timestamp\": \"yesterday\", \"textPayload\": \"a\"}",
        "{\"timestamp\": null}",
        // And these are no JSON.
        "hello world",
        "{\"textPayload\": NaN, \"timestamp\": \"2027-01-01T00:00:00Z\"}",
        "{\"textPayload\" \"a\", \"timestamp\": \"2027-01-01T00:00:00Z\"}",
        "}}",
    ] {
        let (items, end) = read(format!("[\n  {good},\n  {bad},\n  {good}\n]\n").as_bytes());
        assert_eq!(end, End::Whole, "{bad}");
        let [Item::Entry(_), Item::Raw(found), Item::Entry(_)] = &items[..] else {
            panic!("{bad}: {items:?}");
        };
        assert_eq!(found, bad);
    }
    // Without a comma between them, too.
    assert_eq!(raw(&format!("[oh {good} no]")), ["oh", "no"]);
    assert_eq!(read(format!("[oh{good}{good}no]").as_bytes()).0.len(), 4);
    assert_eq!(raw("[oh \"a, b\" 5]"), ["oh", "\"a, b\"", "5"]);

    let (items, _) = read(b"[{\"a\": \"\xff\"}, 5]");
    assert!(
        items
            == [
                Item::Raw("{\"a\": \"\u{fffd}\"}".into()),
                Item::Raw("5".into())
            ]
    );
}

#[test]
fn the_end_says_whether_something_is_missing() {
    let cases: [(&[u8], usize, End); 11] = [
        (b"[]\n", 0, End::Whole),
        (b" \n[\n]", 0, End::Whole),
        (b"[5]", 1, End::Whole),
        (b"", 0, End::Cut),
        (b"\n", 0, End::Cut),
        (b"[", 0, End::Cut),
        (b"[5,", 1, End::Cut),
        // What has no end is never shown as if it were whole.
        (
            b"[\"a\", {\"timestamp\": \"2027-01-01T00:00:00Z\"",
            1,
            End::Cut,
        ),
        (b"ERROR: [5]", 0, End::NoList),
        (b"{\"error\": [5]}", 0, End::NoList),
        (b"[5] [5]", 1, End::NoList),
    ];
    for (bytes, items, end) in cases {
        let found = read(bytes);
        assert_eq!((found.0.len(), found.1), (items, end), "{bytes:?}");
    }
}

#[test]
fn the_message_comes_from_the_best_place() {
    for (fields, message) in [
        (
            r#""textPayload": "a", "jsonPayload": {"message": "b"}"#,
            "a",
        ),
        (r#""textPayload": "", "jsonPayload": {"message": "b"}"#, "b"),
        (r#""jsonPayload": {"msg": "b", "message": "a"}"#, "a"),
        (r#""jsonPayload": {"a": "x", "msg": "b"}"#, "b"),
        (r#""jsonPayload": {"a": "x", "log": "b\n"}"#, "b\n"),
        (r#""jsonPayload": {"a": "x", "event": "b"}"#, "b"),
        (r#""jsonPayload": {"MESSAGE": "b", "PRIORITY": "6"}"#, "b"),
        (r#""jsonPayload": {"message": " ", "msg": "b"}"#, "b"),
        (
            r#""jsonPayload": {"message": "a"}, "protoPayload": {"methodName": "b"}"#,
            "a",
        ),
        (
            r#""jsonPayload": {"a": 1}, "protoPayload": {"methodName": "b"}"#,
            "b",
        ),
        (
            r#""protoPayload": {"@type": "t", "methodName": "orders.delete", "resourceName": "shops/5", "status": {}}"#,
            "orders.delete shops/5",
        ),
        (
            r#""protoPayload": {"methodName": "orders.delete", "status": {"code": 7, "message": "Denied"}}"#,
            "orders.delete: Denied",
        ),
        (
            r#""protoPayload": {"status": {"message": "Denied"}}"#,
            "Denied",
        ),
        // Without a message, the first fields with their names.
        (
            r#""jsonPayload": {"capture_id": "cap_5"}"#,
            "capture_id: cap_5",
        ),
        (
            r#""jsonPayload": {"@type": "t", "a": null, "b": 9007199254740993, "c": {"d": [1, " x"]}, "e": true, "f": 5}"#,
            r#"b: 9007199254740993, c: {"d":[1," x"]}, e: true"#,
        ),
        (
            r#""jsonPayload": {"message": {"a": 1}}"#,
            r#"message: {"a":1}"#,
        ),
        (r#""protoPayload": {"@type": "t", "host": "a"}"#, "host: a"),
        (
            r#""httpRequest": {"latency": "0.2s", "requestMethod": "GET", "requestUrl": "https://shop.example.com/a", "status": 502}"#,
            "GET 502 https://shop.example.com/a",
        ),
    ] {
        assert_eq!(with(fields).message.as_deref(), Some(message), "{fields}");
    }
    for fields in [
        r#""severity": "INFO""#,
        r#""jsonPayload": {}"#,
        r#""jsonPayload": 5, "protoPayload": "x", "httpRequest": null"#,
        r#""textPayload": "\n""#,
    ] {
        assert_eq!(with(fields).message, None, "{fields}");
    }
}

#[test]
fn long_fields_are_cut_only_if_they_stand_for_a_message() {
    let long = "ế".repeat(200);
    let said = with(&format!(r#""jsonPayload": {{"message": "{long}"}}"#));
    assert_eq!(said.message, Some(long.clone()));
    let first = with(&format!(r#""jsonPayload": {{"a": "{long}", "b": 5}}"#));
    let short = "ế".repeat(120);
    assert_eq!(first.message, Some(format!("a: {short}…, b: 5")));
    assert!(first.json.contains(&long));
}

#[test]
fn the_service_is_the_first_name_that_the_resource_has() {
    for (resource, service) in [
        (
            r#"{"type": "t", "labels": {"container_name": "b", "service_name": "a"}}"#,
            Some("a"),
        ),
        (
            r#"{"type": "t", "labels": {"function_name": "b", "container_name": "a"}}"#,
            Some("a"),
        ),
        (
            r#"{"type": "t", "labels": {"module_id": "b", "function_name": "a"}}"#,
            Some("a"),
        ),
        (r#"{"type": "t", "labels": {"module_id": "a"}}"#, Some("a")),
        (
            r#"{"type": "t", "labels": {"module_id": "a", "service_name": ""}}"#,
            Some("a"),
        ),
        (r#"{"type": "t", "labels": {"zone": "a"}}"#, Some("t")),
        (r#"{"type": "t"}"#, Some("t")),
        (r#"{}"#, None),
        ("5", None),
    ] {
        let entry = with(&format!(r#""resource": {resource}"#));
        assert_eq!(entry.service.as_deref(), service, "{resource}");
    }
    // It is the resource that says it, and not the labels of the program.
    let entry = with(r#""labels": {"service_name": "a"}"#);
    assert_eq!(entry.service, None);
}

#[test]
fn a_time_keeps_its_text_and_the_grid_gets_six_digits() {
    let time = |text: &str| {
        let list = format!(r#"[{{"timestamp": "{text}"}}]"#);
        match read(list.as_bytes()).0.pop() {
            Some(Item::Entry(entry)) => Some(entry.time),
            _ => None,
        }
    };
    for (text, micros) in [
        ("1970-01-01T00:00:00Z", 0),
        ("1970-01-01T00:00:00.000001999Z", 1),
        ("1969-12-31T23:59:59.999999999Z", -1),
        ("2000-02-29T00:00:00Z", 951_782_400_000_000),
        ("2024-12-31T00:00:00Z", 1_735_603_200_000_000),
        ("2027-01-01T02:59:59.123456789Z", 1_798_772_399_123_456),
        ("2027-01-01T02:59:59.1Z", 1_798_772_399_100_000),
        ("0001-01-01T00:00:00Z", -62_135_596_800_000_000),
        ("9999-12-31T23:59:59.999999999Z", 253_402_300_799_999_999),
    ] {
        let time = time(text).expect(text);
        assert_eq!(time.text, text);
        assert_eq!(time.moment.timestamp().micros(), micros, "{text}");
    }
    let moment = |text| time(text).expect(text).moment;
    assert_eq!(
        moment("2027-01-01T02:59:59.12Z"),
        moment("2027-01-01T02:59:59.120Z")
    );
    assert!(moment("2027-01-01T02:59:59.123456788Z") < moment("2027-01-01T02:59:59.123456789Z"));
    assert!(moment("2027-01-01T02:59:59.999999999Z") < moment("2027-01-01T03:00:00Z"));
    for no_time in [
        "",
        "Z",
        "2027-01-01",
        "2027-01-01T02:59:59",
        "2027-01-01T02:59:59.Z",
        "2027-01-01T02:59:59.1234567890Z",
        "2027-01-01T02:59:59.+5Z",
        "2027-01-01T02:59:59+07:00",
        "2027-01-01 02:59:59Z",
        "2027-02-29T00:00:00Z",
        "1900-02-29T00:00:00Z",
        "2027-00-01T00:00:00Z",
        "2027-13-01T00:00:00Z",
        "2027-01-00T00:00:00Z",
        "2027-04-31T00:00:00Z",
        "2027-01-01T24:00:00Z",
        "2027-01-01T00:60:00Z",
        "2027-01-01T00:00:60Z",
        "0000-01-01T00:00:00Z",
        "2027-01-0đT00:00:00Z",
        "２０２７-01-01T00:00:00Z",
    ] {
        assert!(time(no_time).is_none(), "{no_time:?}");
    }
}

#[test]
fn an_entry_may_have_16_mib_and_a_larger_one_is_named_and_skipped() {
    let sized = |size: u64| {
        let frame = r#"{"textPayload":"","timestamp":"2027-01-01T00:00:00Z"}"#;
        let room = size as usize - frame.len();
        let text = "ab\\\"]".repeat(room / 5) + &"c".repeat(room % 5);
        let json = frame.replace(":\"\"", &format!(":\"{text}\""));
        assert_eq!(json.len() as u64, size);
        json
    };
    let largest = sized(LARGEST);
    let list = format!("[{largest},{},5,{}]", sized(LARGEST + 1), sized(60));
    let (items, end) = read_in_pieces(list.as_bytes().chunks(64 * 1024));
    assert_eq!(end, End::Whole);
    let [
        Item::Entry(one),
        Item::TooLarge { bytes },
        Item::Raw(five),
        Item::Entry(_),
    ] = &items[..]
    else {
        panic!("{items:?}");
    };
    assert!(one.json == largest && five == "5");
    assert_eq!(*bytes, LARGEST + 1);
}

/// Somebody could write into a log for as long as he likes.
#[test]
fn what_is_too_large_takes_no_memory() {
    let mut reader = EntryReader::new();
    reader.read(b"[\"");
    let piece = vec![b'a'; 1024 * 1024];
    for _ in 0..18 {
        assert!(reader.read(&piece).is_empty());
        assert!(reader.item.capacity() as u64 <= 2 * LARGEST);
    }
    assert_eq!(reader.item.capacity(), 0);
    let items = reader.read(b"\", 5]");
    let size = 18 * 1024 * 1024 + 2;
    assert!(items == [Item::TooLarge { bytes: size }, Item::Raw("5".into())]);
    assert_eq!(reader.finish(), End::Whole);
}

#[test]
fn a_hundred_thousand_brackets_are_no_trouble() {
    let many = 100_000;
    let (open, close) = ("[".repeat(many), "]".repeat(many));
    assert_eq!(read(open.as_bytes()), (vec![], End::Cut));
    assert_eq!(read(close.as_bytes()), (vec![], End::NoList));
    assert_eq!(raw(&format!("[{open}{close}]")), [open.clone() + &close]);
    let objects = "{\"a\":".repeat(many) + "5" + &"}".repeat(many);
    for deep in [open.clone() + &close, objects] {
        let entry = with(&format!(
            r#""jsonPayload": {{"a": {deep}, "message": "b"}}, "textPayload": {deep}"#
        ));
        assert_eq!(entry.message.as_deref(), Some("b"));
        assert!(entry.json.contains(&deep));
        let first = with(&format!(r#""jsonPayload": {{"a": {deep}}}"#));
        assert_eq!(first.message.map(|text| text.chars().count()), Some(124));
    }
}

/// Every byte is looked at a fixed number of times, however it comes and whatever it is.
#[test]
fn a_large_entry_takes_no_longer_in_small_pieces() {
    let watch = Watch::start();
    let text = "{\"a\":[".repeat(500_000);
    let mut reader = EntryReader::new();
    for piece in [b"[".as_slice()]
        .into_iter()
        .chain(text.as_bytes().chunks(7))
    {
        assert!(reader.read(piece).is_empty());
    }
    assert!(watch.worked() < Duration::from_secs(5));
}

/// It is the text of strangers.
#[test]
fn nothing_of_an_entry_is_in_a_debug() {
    let list = r#"[{"marker": "marker", "timestamp": "2027-01-01T00:00:00Z"}, "marker", marker]"#;
    let (items, _) = read(list.as_bytes());
    assert_eq!(items.len(), 3);
    assert_eq!(
        format!("{items:?}"),
        "[Entry(54 bytes), Raw(8 bytes), Raw(6 bytes)]"
    );
}

fn json() -> impl Strategy<Value = String> {
    let leaf = select(vec![
        "null",
        "true",
        "-1.50",
        "9007199254740993",
        "1e-07",
        "\"\"",
        "\"a\\\\\"",
        "\"[{\\\" ,\"",
        "\"\\u00e9 \\ud83e\\uddfe\"",
        "\"ơ 🧾 : ]\"",
        "\"2027-01-01T00:00:00Z\"",
    ]);
    let leaf = leaf.prop_map(str::to_owned);
    leaf.prop_recursive(4, 24, 4, |inner| {
        let name = select(vec!["a", "message", "timestamp", "jsonPayload", "labels"]);
        prop_oneof![
            vec(inner.clone(), 0..4).prop_map(|all| format!("[{}]", all.join(", "))),
            vec((name, inner), 0..4).prop_map(|all| {
                let all: Vec<_> = all
                    .into_iter()
                    .map(|(name, value)| format!("\n  \"{name}\": {value}"))
                    .collect();
                format!("{{{}\n}}", all.join(","))
            }),
        ]
    })
}

/// Cuts bytes at these places, each as a part of the whole.
fn cut<'a>(bytes: &'a [u8], places: &[u16]) -> Vec<&'a [u8]> {
    let mut places: Vec<_> = places
        .iter()
        .map(|place| bytes.len() * usize::from(*place) / usize::from(u16::MAX))
        .collect();
    places.sort_unstable();
    let mut from = 0;
    let mut pieces = Vec::new();
    for at in places.into_iter().chain([bytes.len()]) {
        pieces.push(&bytes[from..at]);
        from = at;
    }
    pieces
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn every_list_gives_what_is_in_it(all in vec(json(), 0..6), places in vec(any::<u16>(), 0..6)) {
        let list = format!("[\n  {}\n]\n", all.join(",\n  "));
        let (items, end) = read_in_pieces(cut(list.as_bytes(), &places));
        prop_assert_eq!(end, End::Whole);
        prop_assert_eq!(items.len(), all.len());
        for (item, json) in items.iter().zip(&all) {
            match item {
                Item::Raw(text) => prop_assert_eq!(text, json),
                Item::Entry(entry) => {
                    prop_assert!(json.contains(&entry.time.text));
                    let value = |text| serde_json::from_str::<serde_json::Value>(text);
                    prop_assert_eq!(value(&entry.json).ok(), value(json).ok());
                }
                Item::TooLarge { .. } => prop_assert!(false),
            }
        }
    }

    #[test]
    fn random_bytes_break_nothing(
        bytes in vec(prop_oneof![3 => select(b"[]{}\",\\ :5a".to_vec()), 1 => any::<u8>()], 0..300),
        places in vec(any::<u16>(), 0..6),
    ) {
        let list = [b"[", bytes.as_slice()].concat();
        let whole = read(&list);
        prop_assert!(read_in_pieces(cut(&list, &places)) == whole);
        prop_assert!(read_in_pieces(list.chunks(1)) == whole);
        let _ = read(&bytes);
    }
}
