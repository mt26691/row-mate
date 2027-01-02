//! What every review has found, and what was masked in it from then on. Each later version has to mask at least that.
//!
//! Add to this with every repair, and take nothing out. If something may be open again, the line says who decided it.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::open;

/// What is masked stands between `«` and `»`.
const MASKED: &[&str] = &[
    // What the first version found.
    r#"secrets=«["hunter2zq","b"]» user=app"#,
    "«4111111111111111»",
    "paid with «4111 1111 1111 1111» today",
    "«4111-1111-1111-1111»",
    "«4111.1111.1111.1111»",
    "?pay=«4111+1111+1111+1111»",
    "«4111\u{a0}1111\u{a0}1111\u{a0}1111»",
    "«４１１１１１１１１１１１１１１１»",
    "«3782 822463 10005»",
    "«378282246310005»",
    "«30569309025904»",
    "«5555555555554444»,«2223003122003222»",
    "«3530111333300000»",
    "«6011111111111117»",
    "«6205500000000000004»",
    "«9704198526191432198»",
    "«9704 1985 2619 1432 198»",
    "«9704360000000008»",
    "«4111111111111111».0",
    "card«4111111111111111»",
    r#""«4111111111111111»""#,
    "«anna@example.com»",
    "Anna <«anna.b+news@mail.example.com»>, by phone",
    "mailto:«anna@example.com»?subject=hi",
    "to=«anna@example.com»;",
    "'«anna@example.com»'",
    "sent to «anna@example.com».",
    "«anna@example.com»,«bao@example.com.vn»",
    "«anna%40example.com»",
    "?to=«anna%2540example.com»&x=1",
    r#"«anna\u0040example.com»"#,
    r#"«anna\x40example.com»"#,
    "«ａｎｎａ＠ｅｘａｍｐｌｅ．ｃｏｍ»",
    "«anna\u{200b}@example.com»",
    "«аnnа@example.com»",
    "«nguyễn.an@ví-dụ.vn»",
    "«用户@例子.公司»",
    "«o'brien@example.com»",
    "postgres://app:«hunter2»@db.example.com/shop",
    "https://x.example.com/a?token=«abc»&page=2",
    "https://x.example.com/a?access_token=«abc#top»",
    "https://x.example.com/a?sig=«abc%3D»&sv=2",
    "redis://:«hunter2»@cache.example.com:6379",
    "postgres://app:«p@ss»@db.example.com/shop",
    "postgres://app:«hun/ter2»@db.example.com/shop",
    "to postgres://app:«hunter2»",
    "host=db password=«hunter2» user=app",
    "pin=«1»",
    "Server=db;Uid=app;Pwd=«hunter2»;Port=1433",
    r#"password = «'it''s me'» AND secret=«'a\'b'»"#,
    "host=db password=«'hun ter2'» user=app",
    r#"api-key: «"abc def"», a: 1"#,
    "WHERE email = «'zz'» AND id = 1",
    "Authorization: Bearer «abcdef0123456789abcdef»",
    "authorization: basic «YXBwOmh1bnRlcjI=»",
    "«eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Inp6In0.c2lnbmF0dXJl»",
    "token is «eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Inp6In0.c2lnbmF0dXJl», see",
    "«eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Inp6In0»",
    "«eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdW»",
    "«eyJhbGciOiJIUzI1NiIsInR5»",
    "session=«eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Inp6In0.c2lnbmF0dXJl»; a=1",
    "«eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9..iv.text.tag»",
    "«eyJ4NXQiOiJhIn0.c2lnbmF0dXJl»",
    "«anna@example.com» paid with «4111 1111 1111 1111», ref 20270101",
    "token=«x4111 1111 1111 1111», ok",
    "«d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ==»",
    "body=«d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ==» end",
    "«d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbSB24bu»",
    "aGVsbG8gd29ybGQ= «d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ==»",
    "«eyJlbWFpbCI6Inp6In0=»",
    r#"«\x616e6e61406578616d706c652e636f6d»"#,
    r#"{"«\\x616e6e61406578616d706c652e636f6d»",NULL}"#,
    r#"«\xff616e6e61406578616d706c652e636f6d»"#,
    r#"{"email_verified":"«anna@example.com»"}"#,
    r#"{"passwords":«[true,"zz"]»}"#,
    r#"{"password":"«true»"}"#,
    "password=«truely»",
    r#"{"email":"«zz»","id":7}"#,
    r#"{ "a": [ { "workEmail": "«zz»" }, 2 ] }"#,
    r#"{"phone":«null»,"pin":«1234»}"#,
    r#"{"password":«{"a":["b",{"id":1}]}»,"id":2}"#,
    r#"{"tokens":«[]»,"id":2}"#,
    r#"{"a":1,"email":"«x»","email":"«y»"}"#,
    r#"{"\u0065mail":"«zz»"}"#,
    r#"{"Mật khẩu":"«zz»"}"#,
    r#"{"body":"{\"email\":\"«zz»\",\"id\":1}","n":2}"#,
    r#"{"body":"{\"body\":\"{\\\"email\\\":\\\"«zz»\\\",\\\"id\\\":1}\",\"n\":2}","n":2}"#,
    r#""{\"email\":\"«zz»\"}""#,
    r#"2027-01-01 INFO got {"email":"«zz»","id":1} from api"#,
    "{\"email\":\"«a»\"}\n{\"phone\":\"«b»\",\"n\":1}\n",
    r#"{see [below]} {"email":"«zz»","id":1}"#,
    r#"retry {"id":1} for «anna@example.com»"#,
    r#"{"note":"ask «anna@example.com»"}"#,
    r#"{"n":«4111111111111111»,"m":1}"#,
    r#"{"«anna@example.com»":{"id":1}}"#,
    r#"["a\n«anna@example.com»\t\"b\""]"#,
    r#"«{"id":1,"email":"zz»"#,
    r#"«{"id":1,"email":"zz",}»"#,
    r#"«{"id":1} {"email":["zz", 1»"#,
    "«{'email': 'zz'}»",
    "«{'email': zz}»",
    r#"«{"email" => "zz"}»"#,
    r#"«{"password": b'hunter2zq'}»"#,
    r#"«{"password": ('hunter2zq',)}»"#,
    r#"«{"{\"email\": \"zz\"}"}»"#,
    r#"«(1,"{""email"": ""zz""}")»"#,
    r#"«{"(1,\"{\"\"email\"\": 1}\")"}»"#,
    // What the second review brought.
    "password=«E'hunter2 zq'» user=app",
    r#"password = «b"hunter2 zq"», a = 1"#,
    "password            = «'hunter2zq'»",
    "password =                 «hunter2zq»",
    "secret=«/hunter2zq+abc=» x=1",
    "secret/* the old one */=«'hunter2zq'»",
    "PGPASSWORD=«hunter2zq» psql",
    r#"credentials=«{"user":"anna","key":"hunter2zq"»"#,
    "secrets=«['hunter2zq','hunter3zq']»",
    "secrets=«['hunter2zq','hunter3zq'] and more»",
    "secret: «['hunter2zq', 'b']»",
    "secrets: «('hunter2zq', 'b')»",
    "token = «{a: hunter2zq}»",
    "password=«<hunter2zq>» user=app",
    "X-Api-Key: «hunter2zq»",
    "curl -H 'X-Api-Key: «hunter2zq»' https://example.com",
    "Cookie: «session=hunter2zq; theme=dark»\nHost: example.com",
    "set-cookie: «sid=hunter2zq; Path=/; HttpOnly»",
    "Authorization: Token «hunter2zq»",
    "Authorization: Token «token=\"hunter2zq\", nonce=\"b\"»\nHost: a",
    r#""Authorization: Bearer «hunter2zq»" -v"#,
    "Authorization: «hunter2zq»",
    "ALTER ROLE app PASSWORD «'hunter2zq'»",
    "create user app encrypted password «'hunter2 zq'» valid until 'x'",
    "CREATE USER app IDENTIFIED BY «'hunter2zq'»",
    "was «$2b$10$N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy» now",
    "was «$2a$12$N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy» now",
    "was «$argon2id$v=19$m=65536,t=3,p=4$N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy» now",
    "was «$6$rounds=5000$N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy» now",
    "was «SCRAM-SHA-256$4096:N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy$abc=:def=» now",
    "\n[{\"email\":\"«a»\"}]\t",
    r#"{"email:«anna@example.com»":true}"#,
    r#"{"GET /reset?token=«hunter2zq»":«{"n":3}»}"#,
    r#"{"postgres://app:«hunter2zq»@secret.example.com/x":«1»}"#,
    r#"["\ud83d\udc18 \u0001 \ud83d \q «anna\u0040example.com» \/"]"#,
    r#"«{"password"/**/:"hunter2zq"}»"#,
    r#"«{"password"/* the old one */:"hunter2zq"}»"#,
    r#"«{"password":/**/"hunter2zq"}»"#,
    "«{\"password\"://\n\"hunter2zq\"}»",
    // What the third review brought.
    r#"msg="mobile=«no" password="hunter2zq"»"#,
    r#"msg="otp=«no" password="hunter2zq"»"#,
    r#"msg="token=«" password="hunter2zq"»"#,
    r#"«{"msg":"mobile=no","password":"hunter2zq"»"#,
    "«{'msg': 'otp=no', 'password': 'hunter2zq'}»",
    r#"<a href="?token=«x" data-token="hunter2zq"»>"#,
    r#"<a href="?token=«x" data-id="»7" data-token=«"hunter2zq"»>x</a>"#,
    "/*route='%2Fu%2F«anna%40example.com»'*/",
    "/* token%3D«hunter2zq» */",
    "select 1 /*controller='users',traceparent='00-1',email=«'anna%40example.com'»*/",
    "curl -H 'Accept: */*' 'https://example.com/?to=«anna%40example.com»' -H 'Accept: */*'",
    "/*https://example.com/?token%3D«hunter2zq*/»",
    r#"/*«anna\u0040example.com»*/"#,
    "/*«d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNvbQ==»*/",
    r#"/*«\x616e6e61406578616d706c652e636f6d»*/"#,
    "GET /?params[count][token]=«hunter2zq»",
    "run --max-token=«hunter2zq»",
    r#"{"authorization":"ApiKey «hunter2zq»"}"#,
    r#"{"headers":{"Authorization":["ApiKey «hunter2zq»"],"Cookie":["«sid=hunter2zq; a=b»"],"Accept":["*/*"]}}"#,
    r#"{"authorization":"ApiKey «hunter2zq»""#,
    "{'Authorization': 'ApiKey «hunter2zq»', 'Cookie': '«sid=hunter2zq»', 'Accept': '*/*'}",
    r#"{"msg":"{\"authorization\":\"Token «hunter2zq»\",\"n\":1}"}"#,
    "ALTER ROLE app PASSWORD «E'hunter2 zq'» VALID UNTIL 'x'",
    "ALTER ROLE app PASSWORD «U&'hunter2 zq'»",
    "ALTER ROLE app PASSWORD «$$hunter2 zq$$» VALID UNTIL 'x'",
    "ALTER ROLE app PASSWORD «$pw$hunter2 zq$pw$» VALID UNTIL 'x'",
    "ALTER ROLE app PASSWORD «$$hunter2 zq»",
    "password=«$$hunter2 zq$$» user=app",
    // The second review wanted these four masked to the end of the text. Decided in the third: a bracket that closes ends
    // the value, if there is no quote and no other bracket in it.
    "password=«[FILTERED]» user=5",
    "token=«(nil)» err=timeout",
    "WHERE email=«($1)» AND id=($2)",
    "password=«[ab]cd» user=5",
    "password=«{}» user=5",
    "secrets=«['a'] user=5»",
    r#"password=«'hunter2\' AND secret='x'»"#,
    r#""Cookie: «a=\"b\"; sid=hunter2zq»" -v"#,
    r#"password=«"my \"pw\""» user="anna""#,
    r#"msg="mobile=«no" user="»anna" level="info""#,
    r#"{"message":"level=info token=«\"hunter2zq\"» user=\"anna\" dur=5"}"#,
    r#"{"a":"«anna\x40example.com»"}"#,
    r#""«\x616e6e61406578616d706c652e636f6d»""#,
    r#""«anna\x40example.com»""#,
    r#"Cookie: «a={"x":1}; sid=hunter2zq»"#,
    "$1$«SCRAM-SHA-256$4096:N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy$abc:def»",
    "email=«<anna at home>» x",
    // Found by chance on the same day, see `readings.rs`.
    "Authorization: «hunter2zq» was sent",
    "Authorization: «hunter2zq status=401»",
    r#"Authorization: «["hunter2zq", "b"]»"#,
    r#"Cookie: «["sid=hunter2zq"]»"#,
    r#"C:\token\u003d«hunter2zq»"#,
    "/*password/**/=«hunter2zq» */",
    "password=«hunter2%26zq»&page=2",
    r#""{""Authorization"": ""ApiKey «a1b2zq»"", ""id"": 5}""#,
    r#""{""authorization"":""«a1b2zq»""}",7"#,
    r#""{""Cookie"": ""«sid=hunter2zq»""}""#,
    r#""{""X-Api-Key"": ""«hunter2zq»""}""#,
    r#""{""password"": ""«hunter2 zq»""}",7"#,
    // For standard SQL a backslash is a sign like any other, and the two quotes are one.
    r#"password=«'hunter2\'' zq'» user=app"#,
    r#"password=«'hunter2 \u0027 b\'' zq'» user=app"#,
    r#"password=«'hunter2\\\'' zq'» user=app"#,
    // What the fourth review brought.
    "phone=«(555) 123-4567» x=1",
    "phone: «(555) 123-4567», fax",
    "phone=«0412 345 678» user=app",
    "mobile=«+61 (0)412.345.678», x",
    "?phone=«(555)%20123-4567»&page=2",
    "iban=«DE89 3704 0044 0532 0130 00» x",
    // What the fifth review brought.
    "iban=«GB82 WEST 1234 5698 7654 32» x",
    "iban=«NL91 ABNA 0417 1643 00», then",
    "iban=«NL91 ABNA 0417 1643 00». Then 12",
    "iban=«DE89 3704 0044 0532 0130 00»/x",
    "iban=«IE29 AIBK 9311 5212 3456 78»\nGET /x",
    "iban=«MT84 MALT 0110 0001 2345 MTLC AST0 01S»",
    "iban=«FR14 2004 1010 0505 0001 3M02 606» user=app",
    "iban=«gb82 west 1234 5698 7654 32» x=1",
    "iban=«GB82  WEST 123456 98765432» 2027-01-01 10:20",
    "iban=«AT61 1904 3002 3457 3201» user=app",
    "iban=«GB82WEST12345698765432» is 5 days old",
    "?iban=«GB82%20WEST%201234%205698%207654%2032»&page=2",
    "iban=«none» 12 rows",
    "iban=«GB82-WEST-1234» 12 rows",
    "Pwd=«{hunt}}er;2zq}»;Server=x",
    "Pwd=«{hunt}}er;2zq and no end»",
    r#"password=«Some("hunter2zq")» user=5"#,
    r#"password=«Some(\"hunter2zq\")» user=5"#,
    r#"Config { user: "anna", password: «Some("hunter2zq")», port: 5 }"#,
    "password: «Some(\n    \"hunter2zq\",\n)», port: 5",
    r#"password=«Some(Secret("hunter2zq"))» user=5"#,
    r#"password=«String::from("hunter2zq")» user=5"#,
    "token=«SecretStr('hunter2zq')» x",
    "secrets=«ARRAY['hunter2zq','b']» x",
    r#"secrets=«[]string{"hunter2zq", "b"}» x"#,
    r#"secrets=«ARRAY["hunter2zq", 1 + length("b")] x»"#,
    r#"config["password"] = «"hunter2zq"» x"#,
    "config['password'] = «'hunter2zq'» x",
    "«array(1) {\n  [\"password\"]=>\n  string(9) \"hunter2zq\"\n}»",
    r#"["«anna\u002540example.com»"] = 1"#,
    r#"credentials: «{"user":"anna","value":"hunter2zq"»"#,
    r#"{"mobile@shop.example.com":«1»}"#,
    r#"{"line":"msg=\"email=no\" token=\"«hunter2zq»\""}"#,
    r#"{"q":"/* «anna%40example.com» */ SELECT 1"}"#,
    "Accept: */* ref=/?q=«anna%40example.com» Accept: */*",
    "filter[max][token]=«hunter2zq»",
    "count.token=«hunter2zq»",
    "login.total.token=«hunter2zq»",
    "«d3JpdGUgdG8gYW5uYUBleGFtcGxlLmNv\nbSBub3cgYW5kIHRvIG5vYm9keSBlbHNl»\n",
];

/// Masked once, and open now. With who decided it.
const OPENED: &[(&str, &str)] = &[
    (
        r#"{"email":true,"wants_phone":false}"#,
        "second review: a boolean is never masked because of its name",
    ),
    (
        "wants_email=true&x=1",
        "second review: a boolean is never masked because of its name",
    ),
    (
        r#"{"usage":{"input_tokens":12,"output_tokens":7}}"#,
        "second review: these count tokens",
    ),
    (
        r#"{"email_verified":"2027-01-01","password_changed_at":null}"#,
        "second review: these say something about a secret",
    ),
    (
        "max_tokens: 1024, password_version=3",
        "second review, and the third for the plural alone",
    ),
    (
        "run --max-tokens=1024 --token-count=7",
        "third review: the plural, and exactly token_count",
    ),
    (
        "prompt_tokens=12 completion_tokens=7 cached_tokens=3",
        "third review: open like input_tokens",
    ),
    (
        r#"{"usage":{"prompt_tokens":12,"completion_tokens":7,"cached_tokens":3}}"#,
        "third review: open like input_tokens",
    ),
    (
        "token_version=3 password_type=scram",
        "third review: these say something about a secret",
    ),
];

/// The same for one with a key in it, which is put together here, or others would take it for one of ours.
#[test]
fn a_key_in_the_name_of_something_stays_masked() {
    let key = ["ghp", "abcdefgh12345678"].join("_");
    let left = open(&format!(r#"{{"token:{key}":{{"uses":3}}}}"#));
    assert_eq!(left, r#"{"token:[masked:key]":"[masked:token]"}"#);
}

/// The text without its marks, and the places that were between them.
fn unmarked(line: &str) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut marked = Vec::new();
    let mut parts = line.split('«');
    text.push_str(parts.next().unwrap());
    for part in parts {
        let (inside, behind) = part.split_once('»').expect("a mark has an end");
        marked.push(text.len()..text.len() + inside.len());
        text.push_str(inside);
        text.push_str(behind);
    }
    (text, marked)
}

/// Whether `left` can be `text` with masks in it, and nothing else, and one over each of these places.
fn covers(text: &str, marked: &[Range<usize>], left: &str) -> bool {
    // Every place up to which `text` can have been read by now.
    let mut read: BTreeSet<usize> = [0].into();
    let mut rest = left;
    loop {
        let mask = rest.split_once("[masked").map(|(kept, behind)| {
            let (_, behind) = behind.split_once(']').unwrap();
            // A number becomes a text.
            let quotes = kept.strip_suffix('"').zip(behind.strip_prefix('"'));
            quotes.unwrap_or((kept, behind))
        });
        let kept = mask.map_or(rest, |(kept, _)| kept);
        let is_kept = |at: &usize| {
            let part = *at..at + kept.len();
            let is_open = |mark: &Range<usize>| mark.start < part.end && part.start < mark.end;
            text[*at..].starts_with(kept) && !marked.iter().any(is_open)
        };
        read = read.into_iter().filter(is_kept).collect();
        read = read.into_iter().map(|at| at + kept.len()).collect();
        let Some((_, behind)) = mask else {
            return read.contains(&text.len());
        };
        let Some(first) = read.first().copied() else {
            return false;
        };
        read = (first + 1..=text.len()).collect();
        read.retain(|at| text.is_char_boundary(*at));
        rest = behind;
    }
}

#[test]
fn what_was_masked_once_stays_masked() {
    for line in MASKED {
        let (text, marked) = unmarked(line);
        let left = open(&text);
        assert!(!marked.is_empty(), "{line} has no marks");
        assert!(covers(&text, &marked, &left), "{line}\n{left}");
    }
    for (text, decided) in OPENED {
        assert_eq!(open(text), *text, "{decided}");
    }
}

/// The comparison has to see what it is there for.
#[test]
fn a_place_that_is_open_is_noticed() {
    let (text, marked) = unmarked("a=«zz» b=«yy», c");
    for (left, is_covered) in [
        ("a=[masked:a] b=[masked:b], c", true),
        ("a=[masked:a], c", true),
        ("[masked]", true),
        ("a=\"[masked:a]\" b=[masked], c", true),
        ("a=zz b=[masked:b], c", false),
        ("a=[masked:a] b=yy, c", false),
        ("a=[masked:a]z b=[masked:b], c", false),
        ("a=[masked:a] b=[masked:b]", true),
        ("a=[masked:a] b=[masked:b], d", false),
        ("a=[masked:a] b=, c", false),
        ("", false),
    ] {
        assert_eq!(covers(&text, &marked, left), is_covered, "{left}");
    }
}
