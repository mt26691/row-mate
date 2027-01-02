//! Which columns are masked. A mask survives whatever happens to a name or a number, and an unmasked column never opens
//! another one.

use std::hint::black_box;
use std::time::{Duration, Instant};
use std::{fs, thread};

use tandem_core::*;

use crate::desk::{Desk, column, last_search, relation, source};

const ONE: SourceId = SourceId::new(1);

fn masks(rules: impl IntoIterator<Item = (ColumnRef, MaskRule)>) -> Masks {
    let rule = |(column, rule)| ColumnRule { column, rule };
    Masks::new(
        NameRule::new(["email", "phone"]),
        rules.into_iter().map(rule),
    )
}

fn now() -> Timestamp {
    Timestamp::from_micros(5)
}

fn by_hand() -> MaskRule {
    MaskRule::Masked { since: now() }
}

fn shown() -> MaskRule {
    MaskRule::Shown { since: now() }
}

fn set(desk: &mut Desk, column: &ColumnRef, wish: MaskWish) -> Applied {
    desk.human(Command::SetMasks {
        source: ONE,
        columns: vec![(column.clone(), wish)],
        seen: vec![],
    })
    .unwrap()
}

fn named(column: &ColumnRef, word: &str) -> MaskedColumn {
    MaskedColumn {
        column: column.clone(),
        why: vec![MaskReason::Name(word.into())],
    }
}

fn copy(column: &ColumnRef, of: &[&ColumnRef]) -> MaskedColumn {
    let why = of.iter().map(|of| MaskReason::Copy {
        of: ColumnRef::clone(of),
        how: CopiedBy::View,
    });
    MaskedColumn {
        column: column.clone(),
        why: why.collect(),
    }
}

// ------------------------------------------------------------ names

#[test]
fn a_word_counts_wherever_it_stands_in_a_name_and_however_it_is_written() {
    let rule = NameRule::new(["Email", "phone"]);
    for name in [
        "email",
        "EMAIL",
        "eMail",
        "work_email",
        "email_2",
        "email2",
        "workEmail",
        "EmailWork",
        "HTTPEmail",
        "Email (work)",
        "work-email",
        "user.email",
        "số_email",
        "e_mail",
        "E-Mail",
    ] {
        assert_eq!(rule.word_in(name), Some("email"), "{name}");
    }
    assert_eq!(rule.word_in("phone_2"), Some("phone"));
    for name in ["", "_", "emailing", "telephone", "mailbox", "số"] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
}

#[test]
fn the_list_that_everyone_starts_with_has_the_words_that_we_promise() {
    let rule = NameRule::default();
    for name in ["email", "phone", "password", "api_key", "client_secret"] {
        assert!(rule.word_in(name).is_some(), "{name}");
    }
    for name in ["id", "created_at", "total", "status", "note"] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
    for (name, word) in [
        ("card_number", "cardnumber"),
        ("cardNumber", "cardnumber"),
        ("PIN", "pin"),
        ("pinCode", "pin"),
        ("tax_id", "taxid"),
        ("employee_tfn", "tfn"),
        ("medicare_no", "medicare"),
        ("so_cccd", "cccd"),
        ("cmnd", "cmnd"),
        ("sdt_2", "sdt"),
        ("so_dien_thoai", "dienthoai"),
        ("mat_khau", "matkhau"),
    ] {
        assert_eq!(rule.word_in(name), Some(word), "{name}");
    }
    for name in [
        "shipping_cost",
        "is_pinned",
        "spin",
        "tax",
        "card_type",
        "address",
        "full_name",
        "dien_tich",
        "mat_hang",
    ] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
}

/// Two words next to each other count as one, so a pair must not become a word of the list by accident.
#[test]
fn everyday_names_with_keys_and_access_and_passes_stay() {
    let rule = NameRule::default();
    for (name, word) in [
        ("accessKey", "accesskey"),
        ("aws_access_key_id", "accesskey"),
        ("PRIVATE_KEYS", "privatekey"),
        ("door_passcode", "passcode"),
        ("old_pwd", "pwd"),
        ("dbPwd", "pwd"),
        // Nothing to hide in these, perhaps, and nobody can tell from the name. `SECURITY.md` says so.
        ("bus_pass_code", "passcode"),
        ("pass_code_review", "passcode"),
        ("is_private_key", "privatekey"),
    ] {
        assert_eq!(rule.word_in(name), Some(word), "{name}");
    }
    for name in [
        "public_key",
        "public_key_access",
        "key_access_count",
        "access_count",
        "last_access_at",
        "access_level_key",
        "access_keyword",
        "primary_key",
        "foreign_key_name",
        "is_private",
        "private_note_key",
        "private_keyboard",
        "pass",
        "bypass_code",
        "passed_code",
        "compass_codes",
        "tests_passed",
        "code_pass_rate",
        "pw_date",
        "cwd",
        "fwd_count",
    ] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
}

/// PostgreSQL makes this of every name that was written without quotes.
#[test]
fn a_name_in_one_word_is_taken_apart_if_nothing_is_left_over() {
    let rule = NameRule::default();
    for (name, word) in [
        ("emailaddress", "email"),
        ("phonenumber", "phone"),
        ("accesstoken", "token"),
        ("refreshtoken", "token"),
        ("passwordhash", "password"),
        ("userpassword", "password"),
        ("clientsecret", "secret"),
        ("mobilephone", "mobile"),
        ("creditcardnumber", "cardnumber"),
        ("passportnumber", "passport"),
        ("otpcode", "otp"),
        ("sodienthoai", "dienthoai"),
        ("socccd", "cccd"),
        ("date_of_birth", "dateofbirth"),
        ("dateofbirth", "dateofbirth"),
        ("dateOfBirth", "dateofbirth"),
        ("telephone", "telephone"),
        ("cellphone", "cellphone"),
        ("cell_phone", "cellphone"),
        ("national_id", "nationalid"),
        ("passphrase", "passphrase"),
        ("pass_phrase", "passphrase"),
        ("PGPASSWORD", "password"),
        ("user_phonenumbers", "phone"),
        ("EMAILADDRESSES", "email"),
        ("accesstokens2", "token"),
        ("usersecretkey", "secret"),
        ("sốđiệnthoại", "dienthoai"),
    ] {
        assert_eq!(rule.word_in(name), Some(word), "{name}");
    }
    for name in [
        "phonetic",
        "spinner",
        "microphone",
        "phonebook_entries",
        "passwordless",
        "secretary",
        "pinned",
        "opinion",
        "shipping",
        "emailing",
        "automobile",
        "tokenizer",
        "tokenized",
        "mobility",
        "address",
        "accountnumber",
        "clientcode",
        "userid",
        "sokhong",
        "international_id",
        "date_of_order",
    ] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
    let long = format!("{}token", "key".repeat(1_000_000));
    assert_eq!(rule.word_in(&long), None, "that is no name");
}

/// Agents that cannot see these make people switch the masks off.
#[test]
fn a_name_that_only_says_something_about_a_secret_is_open() {
    let rule = NameRule::default();
    for name in [
        "input_tokens",
        "output_tokens",
        "total_tokens",
        "max_tokens",
        "maxTokens",
        "min_tokens",
        "token_count",
        "tokens_total",
        "total_input_tokens",
        "max_output_tokens",
        "prompt_tokens",
        "promptTokens",
        "completion_tokens",
        "cached_tokens",
        "usage.max_tokens",
        "usage.token_count",
        "params[max_tokens]",
        "llm/token_count",
        "token_version",
        "password_type",
        "email_verified",
        "emailVerified",
        "email_verified_at",
        "is_email_verified",
        "phone_number_verified",
        "password_changed_at",
        "passwordChangedAt",
        "password_updated_at",
        "token_expires_at",
        "access_token_expires_at",
        "password_version",
        "phone_model",
        "phone_type",
        "card_number_type",
        "API_KEY_TYPE",
        "passwordhash_version",
    ] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
    for (name, word) in [
        // The email that somebody has verified, and a token that was put in.
        ("verified_email", "email"),
        ("input_token", "token"),
        ("output_token", "token"),
        ("prompt_token", "token"),
        ("cached_token", "token"),
        ("type_of_token", "token"),
        // One that is counted is called `token_count` and nothing else.
        ("--max-token", "token"),
        ("min_token", "token"),
        ("total_token", "token"),
        ("token_total", "token"),
        ("count_token", "token"),
        ("old_token_count", "token"),
        ("token_count_old", "token"),
        // What something stands in says nothing about it.
        ("params[count][token]", "token"),
        ("max.token", "token"),
        ("max.tokens", "token"),
        ("tokens[count]", "token"),
        ("token.count", "token"),
        ("token/version", "token"),
        ("password.changed_at", "password"),
        ("max_tokens.value", "token"),
        ("password_type[old]", "password"),
        ("total:tokens", "token"),
        // And takes nothing away from a word that goes over both.
        ("api.key", "apikey"),
        ("api[key]", "apikey"),
        ("api.key_type", "apikey"),
        // These count tokens and nothing else.
        ("email_count_input", "email"),
        ("max_password", "password"),
        ("input_email", "email"),
        // Something else follows.
        ("token_type_secret", "secret"),
        ("email_verified_token", "email"),
        ("email_verified_by_phone", "email"),
        ("password_version_old", "password"),
        ("password_changed", "password"),
        ("email_type_email", "email"),
    ] {
        assert_eq!(rule.word_in(name), Some(word), "{name}");
    }
}

/// What this thread has computed for it, without what the machine did for others. Only Linux counts that, and elsewhere it
/// is the time on the clock.
fn worked(work: impl FnOnce()) -> Duration {
    let counted = || {
        // The number is brought up to date when a thread gives its core away.
        thread::yield_now();
        let counted = fs::read_to_string("/proc/thread-self/schedstat").ok()?;
        let worked = counted.split(' ').next()?.parse().ok()?;
        Some(Duration::from_nanos(worked))
    };
    let (clock, before) = (Instant::now(), counted());
    work();
    match (before, counted()) {
        (Some(before), Some(after)) => after - before,
        _ => clock.elapsed(),
    }
}

/// A key in JSON has every length, and one of a megabyte must not stop anything. Ten times the length takes about ten times
/// as long, and would take a hundred times if each part made us go over the others again.
#[test]
fn a_long_name_takes_no_longer_than_its_length() {
    let rule = NameRule::default();
    for piece in [
        "access_key_",
        "a_",
        "token_id_",
        "eMail",
        "pass",
        "s_",
        "d.o.b",
    ] {
        let time = |many: usize| {
            let name = piece.repeat(many);
            worked(|| {
                black_box(rule.word_in(&name));
            })
        };
        // Tried again if it looks bad, because a core that two threads share is slower for both.
        let is_linear = (0..10).any(|_| time(30_000) < time(3_000) * 40);
        assert!(is_linear, "{piece}");
    }
}

/// `has_phone` is no phone number. What the human has masked stays so.
#[test]
fn a_boolean_is_not_masked_because_of_its_name() {
    let masks = masks([(column(1, 3, "has_phone"), by_hand())]);
    let masked = Some(MaskReason::ByHand { since: now() });
    assert_eq!(masks.reason_of_boolean(&column(1, 3, "has_phone")), masked);
    let other = column(1, 4, "wants_email");
    assert!(masks.reason(&other).is_some());
    assert_eq!(masks.reason_of_boolean(&other), None);
    // Its name was the better reason when the human masked it.
    let had = MaskRule::HadName {
        name: other.name.clone(),
        until: None,
    };
    let masks = self::masks([(other.clone(), had)]);
    assert!(masks.reason_of_boolean(&other).is_some());
}

#[test]
fn a_name_counts_as_it_reads() {
    let rule = NameRule::default();
    for (name, word) in [
        ("Số điện thoại", "dienthoai"),
        ("Mật khẩu", "matkhau"),
        // The same with the accents as characters of their own.
        ("Ma\u{323}\u{302}t kha\u{302}\u{309}u", "matkhau"),
        ("ĐIỆN_THOẠI", "dienthoai"),
        ("ｅｍａｉｌ", "email"),
        ("em\u{200b}ail", "email"),
        // Cyrillic letters.
        ("\u{435}m\u{430}il", "email"),
        ("\u{440}h\u{43e}ne", "phone"),
        // The four letters that Turkish makes of one.
        ("EMAİL", "email"),
        ("emaıl", "email"),
        ("APIKEY", "apikey"),
        ("apıKey", "apikey"),
        ("PİN", "pin"),
        ("doğum_tarihi_BIRTHDATE", "birthdate"),
    ] {
        assert_eq!(rule.word_in(name), Some(word), "{name}");
    }
    for name in ["адрес", "所在地", "số lượng", "\u{200b}", "пин"] {
        assert_eq!(rule.word_in(name), None, "{name}");
    }
}

#[test]
fn the_plural_of_every_word_counts_too_also_in_two_parts() {
    let rule = NameRule::default();
    for word in rule.words() {
        for name in [
            format!("{word}s"),
            format!("old_{word}s"),
            word.to_uppercase(),
        ] {
            assert_eq!(rule.word_in(&name), Some(word.as_str()), "{name}");
        }
    }
    for (name, word) in [
        ("api_keys", "apikey"),
        ("apiKeys", "apikey"),
        ("API_KEYS", "apikey"),
        ("access_tokens", "token"),
        ("accessTokens", "token"),
        ("e_mails", "email"),
        ("card-numbers", "cardnumber"),
        ("birth_dates", "birthdate"),
        ("tax_ids", "taxid"),
    ] {
        assert_eq!(rule.word_in(name), Some(word), "{name}");
    }
    let own = NameRule::new(["salary", "tax", "IBAN", "οδός"]);
    for (name, word) in [("salaries", "salary"), ("taxes", "tax"), ("ibans", "iban")] {
        assert_eq!(own.word_in(name), Some(word), "{name}");
    }
    // A Greek word ends with another letter than it has in large ones.
    assert!(own.word_in("ΟΔΌΣ").is_some());
    for name in ["taxi", "ibanes", "salar", "ies", "salarish"] {
        assert_eq!(own.word_in(name), None, "{name}");
    }
}

// ------------------------------------------------------------ one column

#[test]
fn a_mask_by_hand_goes_by_the_numbers_and_by_the_names() {
    let masks = masks([(column(1, 3, "note"), by_hand())]);
    let why = Some(MaskReason::ByHand { since: now() });
    assert_eq!(masks.reason(&column(1, 3, "note")), why);
    assert_eq!(masks.reason(&column(1, 3, "remark")), why, "renamed");
    let restored = ColumnRef {
        relation: RelationRef {
            number: Some(77),
            ..relation(1)
        },
        ..column(1, 9, "note")
    };
    assert_eq!(masks.reason(&restored), why, "restored from a dump");
    assert_eq!(masks.reason(&column(1, 4, "status")), None);
    assert_eq!(masks.reason(&column(2, 3, "status")), None);
}

/// The human has seen one column and said yes to that one.
#[test]
fn an_unmasked_column_opens_no_other_one() {
    let masks = masks([(column(1, 3, "email"), shown())]);
    let in_table = |schema: Option<&str>, name: &str| ColumnRef {
        relation: RelationRef {
            number: Some(1),
            schema: schema.map(Into::into),
            name: name.into(),
        },
        ..column(1, 3, "email")
    };
    assert_eq!(masks.reason(&column(1, 3, "email")), None);
    assert!(masks.is_shown(&column(1, 3, "email")));
    for other in [
        // Dropped and added again under the same name, or a table that took the name.
        column(1, 4, "email"),
        // Renamed, and then it may hold something else.
        column(1, 3, "phone"),
        column(2, 3, "email"),
        // The table with this number has another name, or stands in another schema.
        in_table(Some("public"), "t2"),
        in_table(Some("archive"), "t1"),
        in_table(None, "t1"),
    ] {
        assert!(masks.reason(&other).is_some(), "{other:?}");
        assert!(!masks.is_shown(&other));
    }
    let harmless = column(1, 3, "status");
    assert!(!masks.is_shown(&harmless), "a copy would be open");
}

/// The number says that the human has unmasked it, and the name that they have masked it.
#[test]
fn a_mask_is_found_by_its_name_also_if_an_unmasked_column_had_the_number() {
    let masks = masks([
        (column(1, 3, "email"), shown()),
        (column(1, 5, "note"), by_hand()),
    ]);
    let restored = column(1, 3, "note");
    assert!(matches!(
        masks.reason(&restored),
        Some(MaskReason::ByHand { .. })
    ));
    assert!(!masks.is_shown(&restored));
}

/// The one rule is found by its number and the other by its name.
#[test]
fn of_two_reasons_the_one_of_the_human_counts() {
    let had = MaskRule::HadName {
        name: "email".into(),
        until: Some(now()),
    };
    let masks = masks([
        (column(1, 3, "contact"), had),
        (column(1, 5, "note"), by_hand()),
    ]);
    let why = masks.reason(&column(1, 3, "note"));
    assert_eq!(why, Some(MaskReason::ByHand { since: now() }));
}

/// Otherwise the mask would end with the word.
#[test]
fn what_the_human_has_masked_stays_theirs_whatever_word_gets_into_the_name() {
    let by_hand = masks([(column(1, 3, "note"), by_hand())]);
    let renamed = column(1, 3, "phone");
    assert_eq!(
        by_hand.reason(&renamed),
        Some(MaskReason::ByHand { since: now() })
    );

    let mut desk = Desk::with(vec![source(1)]);
    set(&mut desk, &column(1, 3, "note"), MaskWish::Mask);
    let masks = desk.policy(ONE).masks.clone();
    let list = MaskedColumn {
        column: renamed.clone(),
        why: vec![
            MaskReason::Name("phone".into()),
            masks.reason(&renamed).unwrap(),
        ],
    };
    desk.columns_are_known(ONE, vec![list]);
    let masks = desk.policy(ONE).masks.clone();
    for name in ["phone", "contact"] {
        let why = masks.reason(&column(1, 3, name));
        assert!(matches!(why, Some(MaskReason::ByHand { .. })), "{why:?}");
    }
}

/// Somebody has renamed the masked column and given its old name to a new one. The list with the new names has not come
/// yet, and the human unmasks the new one.
#[test]
fn a_mask_does_not_get_lost_when_another_column_takes_the_name() {
    let (old, new) = (column(1, 3, "note"), column(1, 4, "note"));
    let mut desk = Desk::with(vec![source(1)]);
    set(&mut desk, &old, MaskWish::Mask);
    let masks = desk.policy(ONE).masks.clone();
    assert!(masks.reason(&new).is_some(), "it could be the same one");

    set(&mut desk, &new, MaskWish::Show);
    let masks = desk.policy(ONE).masks.clone();
    assert!(masks.is_shown(&new));
    assert!(masks.reason(&old).is_some());
    assert!(masks.reason(&column(1, 3, "remark")).is_some());
}

/// After a restore from a dump, the old numbers belong to nobody. Later somebody else gets them.
#[test]
fn a_mask_moves_to_the_new_number_of_its_column() {
    let mut desk = Desk::with(vec![source(1)]);
    let old = column(1, 3, "note");
    let restored = RelationRef {
        number: Some(9),
        ..relation(1)
    };
    let new = ColumnRef {
        relation: restored.clone(),
        ..old.clone()
    };
    set(&mut desk, &old, MaskWish::Mask);
    let search = desk.human(Command::FindMasked { source: ONE }).unwrap();
    let masks = desk.policy(ONE).masks.clone();
    let list = MaskList {
        at: desk.now,
        masked: vec![MaskedColumn {
            column: new.clone(),
            why: vec![masks.reason(&new).unwrap()],
        }],
        tables: vec![relation(2), restored],
    };
    let order = last_search(&search);
    let found = Ok(FoundColumns::new(
        &CheckOrder {
            number: order,
            masks,
        },
        list,
    ));
    let change = SourceChange::MaskedColumns { order, found };
    desk.system(Command::SourceChanged {
        source: ONE,
        change,
    })
    .unwrap();
    let masks = desk.policy(ONE).masks.clone();
    assert!(masks.reason(&new).is_some());
    assert_eq!(masks.reason(&column(1, 3, "total")), None);
    assert_eq!(masks.columns().count(), 1, "the old one is still there");
}

/// It would come back with the next name otherwise.
#[test]
fn a_mask_by_hand_on_a_column_that_is_masked_by_its_name_stays_with_it() {
    let mut desk = Desk::with(vec![source(1)]);
    set(&mut desk, &column(1, 3, "phone"), MaskWish::Mask);
    let masks = desk.policy(ONE).masks.clone();
    assert!(masks.reason(&column(1, 3, "contact")).is_some());
}

#[test]
fn what_has_no_numbers_goes_by_its_name_alone() {
    let field = ColumnRef {
        relation: RelationRef {
            number: None,
            schema: None,
            name: "jsonPayload".into(),
        },
        number: None,
        name: "email".into(),
    };
    assert!(masks([]).reason(&field).is_some());
    assert!(masks([(field.clone(), shown())]).is_shown(&field));
}

// ------------------------------------------------------------ over time

#[test]
fn a_mask_stays_when_the_column_gets_another_name_and_says_why() {
    let mut desk = Desk::with_agent();
    let before = column(1, 3, "phone");
    desk.columns_are_known(ONE, vec![named(&before, "phone")]);

    // Renamed by somebody else. The connector asks the masks, and finds it by its number.
    desk.wait(Duration::from_secs(60));
    let now = column(1, 3, "contact");
    let why = desk.policy(ONE).masks.reason(&now).expect("it is open");
    let renamed = MaskReason::HadName {
        name: "phone".into(),
        until: None,
    };
    assert_eq!(why, renamed);
    let found = MaskedColumn {
        column: now.clone(),
        why: vec![why],
    };
    desk.columns_are_known(ONE, vec![found.clone()]);
    let since = MaskReason::HadName {
        name: "phone".into(),
        until: Some(desk.now),
    };
    assert_eq!(desk.policy(ONE).masks.reason(&now), Some(since.clone()));

    // The day on which it happened stays, however often somebody looks. A dump and a restore change nothing either.
    desk.wait(Duration::from_secs(60));
    let found = MaskedColumn {
        why: vec![since.clone()],
        ..found
    };
    let again = desk.columns_are_known(ONE, vec![found]);
    assert_eq!(again.effects, [], "nothing new to save");
    let restored = ColumnRef {
        number: Some(9),
        ..now
    };
    assert_eq!(desk.policy(ONE).masks.reason(&restored), Some(since));
}

/// A copy is masked as long as its original, and not for ever because it was one once.
#[test]
fn nobody_remembers_a_copy() {
    let mut desk = Desk::with_agent();
    let (email, copied) = (column(1, 3, "email"), column(2, 1, "contact"));
    let found = vec![named(&email, "email"), copy(&copied, &[&email])];
    desk.columns_are_known(ONE, found);
    assert_eq!(desk.policy(ONE).masks.reason(&copied), None);
}

#[test]
fn what_the_human_has_unmasked_can_be_masked_again_with_its_old_reason() {
    let mut desk = Desk::with_agent();
    let (email, note) = (column(1, 3, "email"), column(1, 4, "note"));
    desk.columns_are_known(ONE, vec![named(&email, "email")]);
    for (column, by_name) in [(&email, true), (&note, false)] {
        set(&mut desk, column, MaskWish::Mask);
        let masked = desk.policy(ONE).masks.reason(column).unwrap();
        assert_eq!(matches!(masked, MaskReason::Name(_)), by_name);
        set(&mut desk, column, MaskWish::Show);
        assert!(desk.policy(ONE).masks.is_shown(column));
        // A list from before still has it. That changes nothing.
        desk.columns_are_known(ONE, vec![named(column, "email")]);
        assert!(desk.policy(ONE).masks.is_shown(column));

        set(&mut desk, column, MaskWish::Mask);
        assert!(!desk.policy(ONE).masks.is_shown(column));
        let masked = desk.policy(ONE).masks.reason(column).unwrap();
        assert_eq!(matches!(masked, MaskReason::Name(_)), by_name);
    }
}

#[test]
fn other_masks_mean_another_search_and_until_then_agents_get_nothing() {
    let mut desk = Desk::with_agent();
    let known = |desk: &Desk| desk.masked_columns(ONE).unwrap().known().is_some();
    assert!(known(&desk));
    let note = column(1, 4, "note");
    let applied = set(&mut desk, &note, MaskWish::Mask);
    assert!(!known(&desk));
    assert!(desk.masked_columns(ONE).unwrap().last().is_some());
    let Some(Effect::FindMasked { order, .. }) = applied.effects.first() else {
        panic!("{applied:?}")
    };
    assert!(order.masks.reason(&note).is_some());

    // Two at once: only the answer to the last one counts.
    let later = set(&mut desk, &column(1, 5, "other"), MaskWish::Mask);
    let early = desk.found(ONE, order.number, vec![], &[]);
    assert_eq!(early, Err(Rejection::TooLate));
    assert!(!known(&desk));
    desk.found(ONE, last_search(&later), vec![], &[]).unwrap();
    assert!(known(&desk));

    // The same wish again changes nothing.
    assert_eq!(set(&mut desk, &note, MaskWish::Mask).effects, []);
}

/// Nobody has watched the schemas while the source was off.
#[test]
fn a_list_from_before_the_source_was_off_is_not_believed() {
    let mut desk = Desk::with_agent();
    desk.set_mode(1, AgentMode::Off).unwrap();
    let on = desk.set_mode(1, AgentMode::Draft).unwrap();
    let masked = desk.masked_columns(ONE).unwrap();
    assert!(masked.known().is_none() && masked.last().is_some());
    desk.found(ONE, last_search(&on), vec![], &[]).unwrap();
    assert!(desk.masked_columns(ONE).unwrap().known().is_some());
}

#[test]
fn a_search_that_fails_closes_the_source_and_says_why() {
    let mut desk = Desk::with_agent();
    let again = desk.system(Command::FindMasked { source: ONE }).unwrap();
    let masked = desk.masked_columns(ONE).unwrap();
    assert!(masked.is_being_read());
    assert!(masked.known().is_some(), "the masks are the same as before");

    let order = last_search(&again);
    let failed = SourceChange::MaskedColumns {
        order,
        found: Err(RunError::ConnectionLost),
    };
    desk.system(Command::SourceChanged {
        source: ONE,
        change: failed,
    })
    .unwrap();
    let masked = desk.masked_columns(ONE).unwrap();
    assert_eq!(masked.known(), None);
    assert_eq!(masked.error(), Some(&RunError::ConnectionLost));
    assert!(masked.last().is_some() && !masked.is_being_read());
}

/// The runtime asks after every reading of the schemas, and the human whenever they open the menu.
#[test]
fn for_a_source_that_is_off_only_the_human_looks() {
    let mut desk = Desk::with(vec![source(1)]);
    let by_itself = desk.system(Command::FindMasked { source: ONE }).unwrap();
    assert_eq!((by_itself.events, by_itself.effects), (vec![], vec![]));
    let asked = desk.human(Command::FindMasked { source: ONE }).unwrap();
    last_search(&asked);
}

#[test]
fn a_new_table_is_new_until_the_human_has_looked_at_it() {
    let mut desk = Desk::with(vec![source(1)]);
    let look = |desk: &mut Desk, tables: &[u32]| {
        let applied = desk.human(Command::FindMasked { source: ONE }).unwrap();
        desk.found(ONE, last_search(&applied), vec![], tables)
            .unwrap();
        desk.policy(ONE).tables.clone().unwrap()
    };
    let first = look(&mut desk, &[1, 2]);
    assert_eq!((first.known.len(), first.new.len()), (2, 0));
    desk.wait(Duration::from_secs(60));
    let since = desk.now;
    let second = look(&mut desk, &[1, 3]);
    assert_eq!(second.known, [1].into(), "2 is gone");
    assert_eq!(second.new, [(3, since)].into());
    desk.wait(Duration::from_secs(60));
    assert_eq!(look(&mut desk, &[1, 3]), second, "it is from then");

    desk.human(Command::SetMasks {
        source: ONE,
        columns: vec![],
        seen: vec![3, 99],
    })
    .unwrap();
    let seen = desk.policy(ONE).tables.clone().unwrap();
    assert_eq!((seen.known, seen.new), ([1, 3].into(), [].into()));
}

// ------------------------------------------------------------ copies

#[test]
fn an_unmasked_original_takes_along_the_copies_that_have_no_other_reason() {
    let (email, phone) = (column(1, 1, "email"), column(1, 2, "phone"));
    let (view, over) = (column(2, 1, "a"), column(3, 1, "b"));
    let (both, over_both) = (column(4, 1, "c"), column(5, 1, "d"));
    let own = column(6, 1, "email");
    let mut with_own = copy(&own, &[&email]);
    with_own.why.push(MaskReason::Name("email".into()));
    let list = MaskList {
        at: now(),
        masked: vec![
            named(&email, "email"),
            named(&phone, "phone"),
            // A view of a view, and the one that is shown first comes last.
            copy(&over, &[&view]),
            copy(&view, &[&email]),
            copy(&both, &[&email, &phone]),
            copy(&over_both, &[&both]),
            with_own,
            MaskedColumn {
                column: column(7, 1, "x"),
                why: vec![MaskReason::NotKnown],
            },
            // No reason at all is no reason to open it.
            copy(&column(8, 1, "y"), &[]),
        ],
        tables: vec![],
    };
    let none = masks([]);
    assert_eq!(list.going_with(&email, &none), [&over, &view]);
    assert!(list.going_with(&phone, &none).is_empty());
    assert_eq!(list.going_with(&both, &none), [&over_both]);
}

/// The list is from before the first yes, and what is made from both opens with the second one.
#[test]
fn what_is_unmasked_since_the_list_counts_for_the_next_question() {
    let (email, phone) = (column(1, 1, "email"), column(1, 2, "phone"));
    let (view, both, over_both) = (column(2, 1, "a"), column(3, 1, "b"), column(4, 1, "c"));
    let list = MaskList {
        at: now(),
        masked: vec![
            named(&email, "email"),
            named(&phone, "phone"),
            copy(&view, &[&email]),
            copy(&both, &[&view, &phone]),
            copy(&over_both, &[&both]),
        ],
        tables: vec![],
    };
    let none = masks([]);
    assert!(list.going_with(&phone, &none).is_empty());
    let email_is_open = masks([(email.clone(), shown())]);
    assert_eq!(
        list.going_with(&phone, &email_is_open),
        [&both, &over_both],
        "and not the copy that is open already"
    );
    // What opens without anybody being asked, and what the question of a copy may not call masked any more.
    let open = list.open_with(&email_is_open, None);
    assert!(open.has(&email) && open.has(&view));
    assert!(!open.has(&phone) && !open.has(&both));
    let open = list.open_with(&email_is_open, Some(&phone));
    assert!(open.has(&phone) && open.has(&over_both));

    // A column with the same number and another name is not the one that somebody has said yes to.
    let renamed = masks([(column(1, 1, "mail"), shown())]);
    assert!(list.going_with(&phone, &renamed).is_empty());
}

#[test]
fn a_copy_that_was_masked_by_hand_since_the_list_stays_masked() {
    let email = column(1, 1, "email");
    let (view, over) = (column(2, 1, "a"), column(3, 1, "b"));
    let list = MaskList {
        at: now(),
        masked: vec![
            named(&email, "email"),
            copy(&view, &[&email]),
            copy(&over, &[&view]),
        ],
        tables: vec![],
    };
    let masks = masks([(view.clone(), by_hand())]);
    assert!(list.going_with(&email, &masks).is_empty());
}

/// A family can name each other as their originals.
#[test]
fn copies_in_a_circle_come_to_an_end() {
    let (one, other) = (column(1, 1, "a"), column(2, 1, "a"));
    let list = MaskList {
        at: now(),
        masked: vec![copy(&one, &[&other]), copy(&other, &[&one])],
        tables: vec![],
    };
    let none = masks([]);
    assert_eq!(list.going_with(&one, &none), [&other]);
    assert!(list.going_with(&column(3, 1, "a"), &none).is_empty());
}

// ------------------------------------------------------------ a database that is built again

/// Another column has the old number, and the one that the human has masked is not there yet.
#[test]
fn a_mask_waits_for_its_column_while_another_one_has_its_number() {
    let mut desk = Desk::with_agent();
    let (note, status) = (column(1, 3, "note"), column(1, 3, "status"));
    set(&mut desk, &note, MaskWish::Mask);
    let why = vec![desk.policy(ONE).masks.reason(&status).unwrap()];
    desk.columns_are_known(
        ONE,
        vec![MaskedColumn {
            column: status.clone(),
            why,
        }],
    );
    let masks = desk.policy(ONE).masks.clone();
    assert!(masks.reason(&status).is_some(), "it could be the same one");
    let found = column(7, 1, "note");
    let found = ColumnRef {
        relation: RelationRef {
            number: Some(7),
            ..relation(1)
        },
        ..found
    };
    assert!(masks.reason(&found).is_some(), "the mask is lost");

    // Now both are found, and the old number means nothing any more.
    let why = vec![masks.reason(&found).unwrap()];
    desk.columns_are_known(
        ONE,
        vec![MaskedColumn {
            column: found.clone(),
            why,
        }],
    );
    let masks = desk.policy(ONE).masks.clone();
    assert!(masks.reason(&found).is_some());
    assert!(masks.reason(&column(1, 3, "note")).is_some(), "by its name");
}

/// Views of views, and the one that opens first stands last. Going through the list once for each of them would take
/// minutes.
#[test]
fn a_long_chain_of_copies_is_followed_in_one_go() {
    const LONG: u32 = 20_000;
    let at = |table: u32| column(table, 1, "a");
    let mut masked: Vec<_> = (1..LONG)
        .map(|table| copy(&at(table), &[&at(table - 1)]))
        .collect();
    masked.reverse();
    masked.push(named(&at(0), "a"));
    let list = MaskList {
        at: now(),
        masked,
        tables: vec![],
    };
    let begun = Instant::now();
    assert_eq!(list.going_with(&at(0), &masks([])).len(), LONG as usize - 1);
    assert!(begun.elapsed() < Duration::from_secs(5));
}

/// Many tables with a lot of masked columns. Preparing the answer is the work of another thread, and applying it happens
/// on the one that draws.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "only a release build says anything about speed: cargo test --release -p tandem-core thousands -- --nocapture"
)]
fn a_list_with_thousands_of_masked_columns_does_not_stop_the_window() {
    for count in [2_000_u32, 20_000] {
        let mut desk = Desk::with_agent();
        let columns = (0..count).map(|at| column(at / 10, at % 10, "email"));
        let tables: Vec<u32> = (0..count / 10).collect();
        let masked: Vec<_> = columns.map(|column| named(&column, "email")).collect();
        for round in ["the first", "the same again"] {
            let search = desk.human(Command::FindMasked { source: ONE }).unwrap();
            let order = last_search(&search);
            let list = MaskList {
                at: desk.now,
                masked: masked.clone(),
                tables: tables.iter().map(|table| relation(*table)).collect(),
            };
            let masks = desk.policy(ONE).masks.clone();
            let start = Instant::now();
            let number = order;
            let found = FoundColumns::new(&CheckOrder { number, masks }, list);
            let prepared = start.elapsed();
            let change = SourceChange::MaskedColumns {
                order,
                found: Ok(found),
            };
            let command = Command::SourceChanged {
                source: ONE,
                change,
            };
            let now = desk.now;
            let envelope = Envelope::new(CommandId::new(1_000_000), Actor::System, now, command);
            let mut workspace = Workspace::clone(&desk);
            let start = Instant::now();
            let applied = workspace.apply(envelope, &desk.gate).unwrap();
            let applied_in = start.elapsed();
            println!(
                "{count} masked, {round}: prepared in {prepared:?}, applied in {applied_in:?}"
            );
            // A hundred times what it takes here. It was 7 to 11 ms when all of it happened in there.
            assert!(applied_in < Duration::from_millis(2), "{applied_in:?}");
            drop(applied);
            desk.columns_are_known(ONE, masked.clone());
        }
        // The human masks one more.
        let start = Instant::now();
        let note = column(1, 50, "note");
        desk.human(Command::SetMasks {
            source: ONE,
            columns: vec![(note, MaskWish::Mask)],
            seen: vec![],
        })
        .unwrap();
        let took = start.elapsed();
        println!("{count} masked, and one more by hand, with the checks of the test: {took:?}");
    }
}
