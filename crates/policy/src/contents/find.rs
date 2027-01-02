//! What gives itself away in a text, whatever stands around it.
//!
//! Each search goes over the signs once. Where it has to look back or ahead, it looks at a limited number of signs, or at
//! signs that no other look goes over again. So a long value takes longer in proportion and no more, whatever it holds.

use std::ops::Range;

use tandem_core::NameRule;

use super::view::{LETTER, PIECE};

/// Signs that must not leave, and the name of what they are.
pub(super) type Find<'n> = (Range<usize>, &'n str);

fn is_word(sign: u8) -> bool {
    sign.is_ascii_alphanumeric() || sign == LETTER
}

fn is_letter(sign: u8) -> bool {
    sign.is_ascii_alphabetic() || sign == LETTER
}

/// The signs of base64 as it is used in addresses, and of every key that we know.
fn is_token(sign: u8) -> bool {
    sign.is_ascii_alphanumeric() || matches!(sign, b'_' | b'-')
}

fn is_base64(sign: u8) -> bool {
    is_token(sign) || matches!(sign, b'+' | b'/')
}

fn is_quote(sign: u8) -> bool {
    matches!(sign, b'"' | b'\'' | b'`')
}

fn is_gap(sign: u8) -> bool {
    sign.is_ascii_whitespace()
}

fn sign(signs: &[u8], at: usize) -> Option<u8> {
    signs.get(at).copied()
}

/// Where the signs end that belong to the one here.
fn ahead(signs: &[u8], from: usize, belongs: impl Fn(u8) -> bool) -> usize {
    let rest = signs.get(from..).unwrap_or_default();
    from + rest.iter().take_while(|sign| belongs(**sign)).count()
}

/// Where the signs begin that stand right in front of `to`. Goes back to `from` at most.
fn back(signs: &[u8], from: usize, to: usize, belongs: impl Fn(u8) -> bool) -> usize {
    let before = signs.get(from..to).unwrap_or_default();
    let count = before.iter().rev().take_while(|sign| belongs(**sign));
    to - count.count()
}

// ------------------------------------------------------------ card numbers

/// The first four digits, and how many there are in all. Visa with 13 or 19 digits is left out: hardly any card has such a
/// number, and bar codes and large ids do.
const CARDS: &[(u16, u16, &[usize])] = &[
    (2200, 2204, &[16]),             // Mir
    (2221, 2720, &[16]),             // Mastercard
    (3000, 3059, &[14]),             // Diners Club
    (3095, 3095, &[14]),             //
    (3400, 3499, &[15]),             // American Express
    (3528, 3589, &[16]),             // JCB
    (3600, 3699, &[14]),             // Diners Club
    (3700, 3799, &[15]),             // American Express
    (3800, 3999, &[14]),             // Diners Club
    (4000, 4999, &[16]),             // Visa
    (5018, 5018, &[16]),             // Maestro
    (5020, 5020, &[16]),             //
    (5038, 5038, &[16]),             //
    (5100, 5599, &[16]),             // Mastercard
    (5893, 5893, &[16]),             // Maestro
    (6011, 6011, &[16]),             // Discover
    (6200, 6299, &[16, 17, 18, 19]), // UnionPay
    (6304, 6304, &[16]),             // Maestro
    (6440, 6599, &[16]),             // Discover
    (6759, 6763, &[16]),             // Maestro
    (9704, 9704, &[16, 19]),         // Napas
];

/// How people write one in groups.
const GROUPS: &[&[usize]] = &[
    &[4, 4, 4, 4],
    &[4, 4, 4, 4, 1],
    &[4, 4, 4, 4, 2],
    &[4, 4, 4, 4, 3],
    &[4, 4, 4, 3],
    &[4, 4, 4, 2],
    &[4, 6, 5],
    &[4, 6, 4],
    &[6, 10],
    &[6, 13],
    &[8, 8],
];

pub(super) fn cards(signs: &[u8], finds: &mut Vec<Find<'_>>) {
    let is_digit = |sign: u8| sign.is_ascii_digit();
    let mut from = 0;
    while let Some(first) = signs
        .get(from..)
        .and_then(|rest| rest.iter().position(u8::is_ascii_digit))
    {
        let start = from + first;
        let end = ahead(signs, start, is_digit);
        let found = card(signs, start..end);
        if let Some(card) = found.clone() {
            finds.push((card, "card"));
        }
        from = found.map_or(end, |card| card.end);
    }
}

/// The card number whose first group of digits this is.
fn card(signs: &[u8], first: Range<usize>) -> Option<Range<usize>> {
    if first.len() > 19 || first.len() < 4 || is_in_a_longer_word(signs, &first) {
        return None;
    }
    let mut digits = signs.get(first.clone())?.to_vec();
    if is_card(&digits) && !is_part_of_a_fraction(signs, &first) {
        return Some(first);
    }
    // A form sends `+` for a space.
    let is_between = |sign: u8| matches!(sign, b' ' | b'-' | b'.' | b'+');
    let gap = signs.get(first.end..ahead(signs, first.end, is_between).min(first.end + 3))?;
    let mut groups = vec![first.len()];
    let mut end = first.end;
    while groups.len() < 5 && !gap.is_empty() && signs.get(end..end + gap.len()) == Some(gap) {
        let next = end + gap.len();
        end = ahead(signs, next, |sign| sign.is_ascii_digit());
        if end - next > 13 || end == next {
            return None;
        }
        digits.extend(signs.get(next..end)?);
        groups.push(end - next);
        let is_whole = !is_in_a_longer_word(signs, &(next..end));
        if is_whole && GROUPS.contains(&groups.as_slice()) && is_card(&digits) {
            return Some(first.start..end);
        }
    }
    None
}

fn is_card(digits: &[u8]) -> bool {
    let value = |digits: &[u8]| {
        let digits = digits.iter().map(|digit| u16::from(digit - b'0'));
        digits.fold(0, |value, digit| value * 10 + digit)
    };
    let Some(beginning) = digits.get(..4).map(value) else {
        return false;
    };
    let is_known = CARDS.iter().any(|(from, to, lengths)| {
        (*from..=*to).contains(&beginning) && lengths.contains(&digits.len())
    });
    is_known && fits_its_check_digit(digits)
}

/// By Luhn.
fn fits_its_check_digit(digits: &[u8]) -> bool {
    let sum: u32 = digits.iter().rev().enumerate().fold(0, |sum, (at, digit)| {
        let digit = u32::from(digit - b'0');
        sum + match at % 2 {
            0 => digit,
            _ => digit * 2 / 10 + digit * 2 % 10,
        }
    });
    sum.is_multiple_of(10)
}

/// Hashes and ids have runs of digits too. In those, more digits come behind a few letters from `a` to `f`.
fn is_in_a_longer_word(signs: &[u8], digits: &Range<usize>) -> bool {
    let is_hex = |sign: u8| sign.is_ascii_hexdigit() && !sign.is_ascii_digit();
    let digit_at = |at: Option<usize>| {
        at.and_then(|at| sign(signs, at))
            .is_some_and(|sign| sign.is_ascii_digit())
    };
    let before = back(signs, digits.start.saturating_sub(64), digits.start, is_hex);
    let behind = ahead(signs, digits.end, is_hex).min(digits.end + 64);
    (before < digits.start && digit_at(before.checked_sub(1)))
        || (behind > digits.end && digit_at(Some(behind)))
}

/// `0.4111…` and `4111….25` are numbers to count with. A card number that a spreadsheet has taken for a number ends in
/// `.0`. A comma says nothing, because it stands between the values of a list.
fn is_part_of_a_fraction(signs: &[u8], digits: &Range<usize>) -> bool {
    let is_point = |at: usize| sign(signs, at) == Some(b'.');
    let is_digit = |at: usize| sign(signs, at).is_some_and(|sign| sign.is_ascii_digit());
    let has_whole = digits.start >= 2 && is_point(digits.start - 1) && is_digit(digits.start - 2);
    let fraction = digits.end + 1;
    let zeros = ahead(signs, fraction, |sign| sign == b'0');
    let has_fraction = is_point(digits.end) && is_digit(fraction) && is_digit(zeros);
    has_whole || has_fraction
}

// ------------------------------------------------------------ emails

/// `passwords` are the places of `@` that stand behind a password, in order.
pub(super) fn emails(signs: &[u8], passwords: &[usize], finds: &mut Vec<Find<'_>>) {
    let is_local =
        |sign: u8| is_word(sign) || matches!(sign, b'.' | b'_' | b'%' | b'+' | b'-' | b'\'');
    let mut free = 0;
    for (at, _) in signs.iter().enumerate().filter(|(_, sign)| **sign == b'@') {
        if at < free || passwords.binary_search(&at).is_ok() {
            continue;
        }
        let from = back(signs, free, at, is_local);
        let from = ahead(signs, from, |sign| {
            matches!(sign, b'\'' | b'.' | b'-' | b'%')
        });
        let to = ahead(signs, at + 1, |sign| {
            is_word(sign) || matches!(sign, b'-' | b'.')
        });
        let to = back(signs, at + 1, to, |sign| !is_word(sign));
        let mut labels = signs
            .get(at + 1..to)
            .unwrap_or_default()
            .split(|sign| *sign == b'.');
        let has_host = labels.next().is_some_and(|host| !host.is_empty());
        // So that `package@1.4.2` is none.
        let has_country = labels
            .any(|label| label.len() > 1 && label.first().is_some_and(|sign| is_letter(*sign)));
        if from < at && has_host && has_country {
            finds.push((from..to, "email"));
            free = to;
        }
    }
}

// ------------------------------------------------------------ tokens and keys

struct Form {
    begins: &'static str,
    /// How many signs have to follow at least. Enough to tell it from a word, and fewer than a whole key has, because the
    /// end of a text can be cut off.
    least: usize,
    /// The beginning could be a part of a word. Then it has to stand alone, and both letters and digits have to follow.
    is_word: bool,
    what: &'static str,
}

const fn form(begins: &'static str, least: usize, is_word: bool) -> Form {
    Form {
        begins,
        least,
        is_word,
        what: "key",
    }
}

/// The best known of those that can be told by how they begin. The secret key of AWS, for example, is 40 signs like any
/// other.
const FORMS: &[Form] = &[
    Form {
        what: "token",
        ..form("tdm_", 8, false)
    },
    form("AKIA", 12, true),                      // AWS
    form("ASIA", 12, true),                      //
    form("ABIA", 12, true),                      //
    form("ACCA", 12, true),                      //
    form("AIza", 20, true),                      // Google
    form("GOCSPX-", 8, false),                   //
    form("ya29.", 12, false),                    //
    form("ghp_", 8, false),                      // GitHub
    form("gho_", 8, false),                      //
    form("ghu_", 8, false),                      //
    form("ghs_", 8, false),                      //
    form("ghr_", 8, false),                      //
    form("github_pat_", 8, false),               //
    form("glpat-", 8, false),                    // GitLab
    form("xoxa-", 8, false),                     // Slack
    form("xoxb-", 8, false),                     //
    form("xoxe-", 8, false),                     //
    form("xoxp-", 8, false),                     //
    form("xoxr-", 8, false),                     //
    form("xoxs-", 8, false),                     //
    form("xapp-", 8, false),                     //
    form("hooks.slack.com/services/", 8, false), //
    form("discord.com/api/webhooks/", 8, false), // Discord
    form("sk_live_", 8, false),                  // Stripe
    form("sk_test_", 8, false),                  //
    form("rk_live_", 8, false),                  //
    form("rk_test_", 8, false),                  //
    form("whsec_", 8, false),                    //
    form("sk-", 16, true),                       // OpenAI, Anthropic and others
    form("SG.", 16, true),                       // SendGrid
    form("npm_", 16, true),                      // npm
    form("pypi-", 16, true),                     // PyPI
    form("dop_v1_", 8, false),                   // DigitalOcean
    form("hf_", 16, true),                       // Hugging Face
    form("shpat_", 8, false),                    // Shopify
    form("shpca_", 8, false),                    //
    form("shppa_", 8, false),                    //
    form("shpss_", 8, false),                    //
    form("sq0atp-", 8, false),                   // Square
    form("sq0csp-", 8, false),                   //
    form("lin_api_", 8, false),                  // Linear
    form("ntn_", 16, true),                      // Notion
    form("ATATT3", 12, true),                    // Atlassian
    form("hvs.", 16, true),                      // Vault
    form("dapi", 24, true),                      // Databricks
    form("PMAK-", 16, true),                     // Postman
    form("AGE-SECRET-KEY-", 8, false),           // age
];

/// A whole key, with what belongs to it behind a dot or a slash.
fn end_of_key(signs: &[u8], from: usize) -> usize {
    let end = ahead(signs, from, |sign| {
        is_base64(sign) || matches!(sign, b'.' | b'~')
    });
    let end = back(signs, from, end, |sign| sign == b'.');
    ahead(signs, end, |sign| sign == b'=').min(end + 2)
}

pub(super) fn keys(signs: &[u8], finds: &mut Vec<Find<'_>>) {
    let begins: [bool; 256] = {
        let mut begins = [false; 256];
        for first in FORMS.iter().filter_map(|form| form.begins.bytes().next()) {
            if let Some(begins) = begins.get_mut(usize::from(first)) {
                *begins = true;
            }
        }
        begins
    };
    let mut free = 0;
    for (at, first) in signs.iter().enumerate() {
        if at < free || begins.get(usize::from(*first)) != Some(&true) {
            continue;
        }
        let rest = signs.get(at..).unwrap_or_default();
        let is_meant = |form: &&Form| {
            let Some(body) = rest.strip_prefix(form.begins.as_bytes()) else {
                return false;
            };
            let body = body.get(..form.least).unwrap_or_default();
            let has = |test: fn(&u8) -> bool| body.iter().any(test);
            let stands_alone = !at
                .checked_sub(1)
                .and_then(|at| sign(signs, at))
                .is_some_and(is_word);
            body.len() == form.least
                && body.iter().all(|sign| is_base64(*sign) || *sign == b'.')
                && (!form.is_word
                    || stands_alone && has(u8::is_ascii_digit) && has(u8::is_ascii_alphabetic))
        };
        if let Some(form) = FORMS.iter().find(is_meant) {
            free = end_of_key(signs, at);
            finds.push((at..free, form.what));
        }
    }
}

/// How a JSON object begins that was written in base64: `{"`, and the same with a space or a line break.
const HEADS: [&[u8]; 4] = [b"eyJ", b"eyAi", b"ewog", b"ew0K"];

/// Login tokens: two or more parts with dots between them, of which the first is an object. One that is cut off in its
/// first part is known by the words in it.
pub(super) fn jwts(signs: &[u8], finds: &mut Vec<Find<'_>>) {
    let mut from = 0;
    while let Some(next) = signs
        .get(from..)
        .and_then(|rest| rest.iter().position(|sign| is_token(*sign)))
    {
        let start = from + next;
        let end = ahead(signs, start, is_token);
        from = end;
        let has_more = sign(signs, end) == Some(b'.') && sign(signs, end + 1).is_some_and(is_token);
        let run = signs.get(start..end).unwrap_or_default();
        let mut heads = run
            .windows(4)
            .enumerate()
            .filter(|(_, four)| HEADS.iter().any(|head| four.starts_with(head)));
        let head = heads.find(|(at, _)| {
            let head = run.get(*at..).unwrap_or_default();
            let head = decoded(head.get(..64).unwrap_or(head));
            let says = |word: &str| head.as_deref().is_some_and(|head| head.contains(word));
            has_more
                || ["\"alg\"", "\"typ\":\"JWT", "\"kid\""]
                    .iter()
                    .any(|word| says(word))
        });
        if let Some((at, _)) = head {
            from = end_of_key(signs, start + at);
            finds.push((start + at..from, "jwt"));
        }
    }
}

/// What a text in base64 says, in either of its alphabets. `None` if it is no text. Signs that are missing at the end cost
/// the last characters and nothing else.
pub(super) fn decoded(signs: &[u8]) -> Option<String> {
    let value = |sign: &u8| {
        Some(u32::from(match sign {
            b'A'..=b'Z' => sign - b'A',
            b'a'..=b'z' => sign - b'a' + 26,
            b'0'..=b'9' => sign - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        }))
    };
    let mut bytes = Vec::with_capacity(signs.len() / 4 * 3 + 3);
    for four in signs.chunks(4) {
        let mut bits = 0;
        for sign in four {
            bits = bits << 6 | value(sign)?;
        }
        bits <<= 6 * (4 - four.len());
        let [_, three @ ..] = bits.to_be_bytes();
        bytes.extend(three.iter().take(four.len() * 3 / 4));
        // Pictures and hashes are base64 too, and show within a few signs that they are no text.
        let is_text = |byte: &u8| !byte.is_ascii_control() || byte.is_ascii_whitespace();
        if !three.iter().take(four.len() * 3 / 4).all(is_text) {
            return None;
        }
    }
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        // The last character is not complete.
        Err(error) if error.utf8_error().error_len().is_none() => {
            let end = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(end);
            String::from_utf8(bytes).ok()
        }
        Err(_) => None,
    }
}

/// Everything that is long enough to hold an email and written in base64 or, as PostgreSQL writes bytes, as `\x6869`. With
/// what it says.
pub(super) fn encoded(signs: &[u8]) -> impl Iterator<Item = (Range<usize>, String)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let next = signs.get(from..)?;
            let next = next.iter().position(|sign| is_base64(*sign))?;
            let start = from + next;
            let end = ahead(signs, start, is_base64);
            from = end;
            if let Some(found) = bytes(signs, start) {
                from = found.0.end;
                return Some(found);
            }
            if end - start >= 8
                && let Some(said) = signs.get(start..end).and_then(decoded)
            {
                // What fills up the last four signs.
                let filled = ahead(signs, end, |sign| sign == b'=').min(end + 2);
                return Some((start..filled, said));
            }
        }
    })
}

/// `x` is where the word begins. Not everything in it has to be a text, because a file can have some in the middle.
fn bytes(signs: &[u8], x: usize) -> Option<(Range<usize>, String)> {
    // In an array there are two of them.
    let slash = back(signs, 0, x, |sign| sign == b'\\');
    if slash == x || sign(signs, x) != Some(b'x') {
        return None;
    }
    let end = ahead(signs, x + 1, |sign| sign.is_ascii_hexdigit());
    let digits = signs.get(x + 1..end).filter(|digits| digits.len() >= 10)?;
    let digit = |sign: &u8| char::from(*sign).to_digit(16);
    let (pairs, _) = digits.as_chunks();
    let bytes = pairs
        .iter()
        .map(|[first, second]| u8::try_from(digit(first)? * 16 + digit(second)?).ok());
    let bytes: Option<Vec<u8>> = bytes.collect();
    Some((slash..end, String::from_utf8_lossy(&bytes?).into_owned()))
}

/// `-----BEGIN RSA PRIVATE KEY-----` up to its end, or up to the end of the text.
pub(super) fn private_keys(signs: &[u8], finds: &mut Vec<Find<'_>>) {
    let mut from = 0;
    while let Some(begin) = position(signs, from, b"-----BEGIN ") {
        from = begin + 11;
        let title = signs.get(from..).unwrap_or_default();
        let title = title.get(..40).unwrap_or(title);
        if position(title, 0, b"PRIVATE KEY").is_none() {
            continue;
        }
        let end = position(signs, from, b"-----END ").map(|end| {
            let title = ahead(signs, end + 9, |sign| sign != b'-' && sign != b'\n');
            ahead(signs, title, |sign| sign == b'-')
        });
        from = end.unwrap_or(signs.len());
        finds.push((begin..from, "key"));
    }
}

fn position(signs: &[u8], from: usize, wanted: &[u8]) -> Option<usize> {
    let rest = signs.get(from..)?;
    let at = rest
        .windows(wanted.len())
        .position(|window| window == wanted)?;
    Some(from + at)
}

/// `Authorization: Bearer …` and `Basic …`, which is a name and a password in base64.
pub(super) fn logins(signs: &[u8], finds: &mut Vec<Find<'_>>) {
    let mut from = 0;
    while let Some(next) = signs
        .get(from..)
        .and_then(|rest| rest.iter().position(|sign| matches!(sign, b'B' | b'b')))
    {
        let start = from + next;
        from = start + 1;
        let word = signs.get(start..).unwrap_or_default();
        let is = |wanted: &[u8]| {
            word.get(..wanted.len())
                .is_some_and(|word| word.eq_ignore_ascii_case(wanted))
        };
        let (token, least) = match () {
            () if is(b"bearer ") => (start + 7, 16),
            () if is(b"basic ") => (start + 6, 8),
            () => continue,
        };
        let begins = signs.get(token..token + least);
        if !begins.is_some_and(|begins| begins.iter().all(|sign| is_base64(*sign) || *sign == b'.'))
        {
            continue;
        }
        let end = end_of_key(signs, token);
        let is_login = || {
            let login = signs.get(token..ahead(signs, token, is_base64));
            login
                .and_then(decoded)
                .is_some_and(|login| login.contains(':'))
        };
        if least == 16 || is_login() {
            finds.push((token..end, if least == 16 { "token" } else { "password" }));
            from = end;
        }
    }
}

// ------------------------------------------------------------ addresses with a login

/// The password in `postgres://name:password@host`. Answers with the places of the `@` behind each of them, in order.
pub(super) fn passwords_in_addresses(signs: &[u8], finds: &mut Vec<Find<'_>>) -> Vec<usize> {
    let mut passwords = Vec::new();
    let mut from = 0;
    while let Some(found) = position(signs, from, b"://") {
        let start = found + 3;
        from = start;
        let is_end = |sign: u8| is_gap(sign) || is_quote(sign) || matches!(sign, b'<' | b'>');
        let host_ends = ahead(signs, start, |sign| {
            !is_end(sign) && !matches!(sign, b'/' | b'?' | b'#')
        });
        let server = signs.get(start..host_ends).unwrap_or_default();
        let behind = server.iter().rposition(|sign| *sign == b'@');
        // Behind the name of the server it is a port.
        let login = server.get(..behind.unwrap_or(server.len()));
        let colon = login.and_then(|login| login.iter().position(|sign| *sign == b':'));
        let (secret, at) = match (colon, behind) {
            (Some(colon), Some(at)) => (start + colon + 1, start + at),
            // Somebody who has no name but a long token.
            (None, Some(at)) if at >= 20 => {
                finds.push((start..start + at, "token"));
                continue;
            }
            // A password with a slash in it, which should have been written as `%2F`, or the end of the address is missing.
            (Some(colon), None) => {
                let secret = start + colon + 1;
                let is_port = signs
                    .get(secret..host_ends)
                    .is_some_and(|port| port.iter().all(u8::is_ascii_digit));
                if is_port || server.first() == Some(&b'[') {
                    continue;
                }
                let rest = signs.get(secret..).unwrap_or_default();
                let rest = rest.get(..256).unwrap_or(rest);
                let rest = rest.split(|sign| is_end(*sign)).next().unwrap_or_default();
                match rest.iter().rposition(|sign| *sign == b'@') {
                    Some(at) => (secret, secret + at),
                    None if host_ends == signs.len() => (secret, host_ends),
                    None => continue,
                }
            }
            _ => continue,
        };
        if secret < at {
            finds.push((secret..at, "password"));
        }
        passwords.push(at);
        from = at;
    }
    passwords
}

// ------------------------------------------------------------ names with a value

/// Names that say so in an address or a list of settings. As the name of a column they would not.
const SIGNATURES: [&str; 3] = ["pwd", "sig", "signature"];

/// The value behind a sensitive name, as in `?token=…`, `password='…'` and `email: "…"`.
///
/// The answer is `true` for a name in quotes, as JSON has it. What is whole JSON was read before this, so here is JSON that
/// is cut off or stands in the value of something else. Nobody knows where the value of its key ends.
pub(super) fn named<'n>(signs: &[u8], names: &'n NameRule, finds: &mut Vec<Find<'n>>) -> bool {
    let object = signs.iter().position(|sign| *sign == b'{');
    let mut free = 0;
    for (at, separator) in signs.iter().enumerate() {
        if at < free || !matches!(separator, b'=' | b':') {
            continue;
        }
        let before = at.checked_sub(1).and_then(|at| sign(signs, at));
        let behind = sign(signs, at + 1);
        let (is_assigned, value) = match (separator, before, behind) {
            // `==` and `::` in code, and `//` in an address. In `!=` and `:=` no name ends at the last sign.
            (_, _, Some(b'/')) | (b'=', _, Some(b'=')) => continue,
            (b':', Some(b':'), _) | (b':', _, Some(b':')) => continue,
            (b'=', _, Some(b'>')) | (b':', _, Some(b'=')) => (true, at + 2),
            _ => (*separator == b'=', at + 1),
        };
        let near = at.saturating_sub(8).max(free);
        let name_ends = back(signs, near, at, is_gap);
        // JSON in JSON has a backslash in front of each quote.
        let quoted = back(signs, free, name_ends, |sign| {
            is_quote(sign) || sign == b'\\'
        });
        let between = signs.get(quoted..name_ends).unwrap_or_default();
        let is_quoted = between.iter().any(|sign| is_quote(*sign));
        let name = match is_quoted {
            true => {
                back(signs, quoted.saturating_sub(200), quoted, |sign| {
                    !is_quote(sign)
                })..quoted
            }
            false => back(signs, quoted.saturating_sub(64), quoted, is_in_name)..quoted,
        };
        let name: String = signs
            .get(name.clone())
            .unwrap_or_default()
            .iter()
            .map(|sign| match sign.is_ascii() {
                true => char::from(*sign),
                false => char::REPLACEMENT_CHARACTER,
            })
            .collect();
        let is_signature = || {
            let word = name.rsplit(['-', '_', '[', '.']).next().unwrap_or_default();
            SIGNATURES
                .into_iter()
                .find(|name| word.trim_end_matches(']').eq_ignore_ascii_case(name))
        };
        let Some(word) = names.word_in(&name).or_else(is_signature) else {
            continue;
        };
        let value = ahead(signs, value, |sign| is_gap(sign) || sign == b'\\').min(value + 8);
        let Some(first) = sign(signs, value) else {
            continue;
        };
        let is_json = is_quote(first)
            || first.is_ascii_digit()
            || matches!(first, b'{' | b'[' | b'-' | PIECE);
        if is_quoted
            && (*separator == b':' || behind == Some(b'>'))
            && (is_json || object.is_some_and(|object| object < at))
        {
            return true;
        }
        let is_shut = is_quote(first) || first == PIECE;
        if !is_assigned && !is_shut {
            continue;
        }
        let end = match is_quote(first) {
            true => end_of_quoted(signs, value, first),
            false => ahead(signs, value, |sign| {
                !is_gap(sign)
                    && !is_quote(sign)
                    && !matches!(
                        sign,
                        b'&' | b';' | b',' | b'<' | b'>' | b')' | b']' | b'}' | b'|'
                    )
            }),
        };
        if value < end {
            finds.push((value..end, word));
            free = end;
        }
    }
    false
}

fn is_in_name(sign: u8) -> bool {
    is_word(sign) || matches!(sign, b'_' | b'-' | b'.' | b'[' | b']' | PIECE)
}

/// Behind the closing quote. Two of them in a row, or one behind a backslash, are a part of the value.
fn end_of_quoted(signs: &[u8], start: usize, quote: u8) -> usize {
    let mut at = start + 1;
    loop {
        match sign(signs, at) {
            None => return signs.len(),
            Some(b'\\') => at += 2,
            Some(here) if here == quote && sign(signs, at + 1) == Some(quote) => at += 2,
            Some(here) if here == quote => return at + 1,
            Some(_) => at += 1,
        }
    }
}
