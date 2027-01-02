//! The masked columns of a source, as a person sees them. Here and not in `tests/ui`, because only the runtime can say
//! which ones there are.

use crate::{
    played,
    strings::masks as text,
    support::{Given, Opened, has_focus},
};
use gpui_kit::{
    ElementId, MouseButton, Role, TestAppContext,
    test::{ClickOptions, TestQueryExt, TestWindowExt},
};
use std::time::Duration;
use tandem_core::{
    AgentMode, ColumnRef, Command, CopiedBy, Environment, MaskReason, MaskRule, MaskedColumn,
    RelationRef, RunError, SourceId,
};
use tandem_runtime::{CatalogScope, Schema};
use tandem_testkit::{Gate, schema_list, script, table};

const SOURCE: SourceId = SourceId::new(1);
const MINUTE: Duration = Duration::from_secs(60);

const CUSTOMERS: (u32, &str) = (10, "customers");
const CONTACT: (u32, &str) = (20, "customer_contact");
const STAFF: (u32, &str) = (30, "staff");

fn relation((number, name): (u32, &str)) -> RelationRef {
    RelationRef {
        number: Some(number),
        schema: Some("public".into()),
        name: name.into(),
    }
}

fn column(table: (u32, &str), number: u32, name: &str) -> ColumnRef {
    ColumnRef {
        relation: relation(table),
        number: Some(number),
        name: name.into(),
    }
}

fn email() -> ColumnRef {
    column(CUSTOMERS, 2, "email")
}

fn phone() -> ColumnRef {
    column(CUSTOMERS, 3, "phone")
}

fn copy(of: ColumnRef, how: CopiedBy) -> MaskReason {
    MaskReason::Copy { of, how }
}

fn masked(column: ColumnRef, why: Vec<MaskReason>) -> MaskedColumn {
    MaskedColumn { column, why }
}

/// What the server says about the tables of [`schema`].
fn list() -> Vec<MaskedColumn> {
    let name = |word: &str| vec![MaskReason::Name(word.into())];
    let of_view = |of| copy(of, CopiedBy::View);
    vec![
        masked(email(), name("email")),
        masked(phone(), name("phone")),
        masked(column(CONTACT, 1, "mail"), vec![of_view(email())]),
        masked(
            column(CONTACT, 2, "mail_or_phone"),
            vec![of_view(email()), of_view(phone())],
        ),
        masked(
            column(CONTACT, 3, "email"),
            vec![MaskReason::Name("email".into()), of_view(email())],
        ),
        masked(column(STAFF, 2, "raw"), vec![MaskReason::NotKnown]),
    ]
}

fn tables() -> Vec<RelationRef> {
    vec![relation(CUSTOMERS), relation(CONTACT), relation(STAFF)]
}

/// The columns of `public`, as the tree has them too.
fn schema() -> Schema {
    let with_number = |(number, name): (u32, &str), columns: &[(&str, &str)]| {
        let mut table = table("public", name, columns);
        table.relation.number = Some(number);
        table.into()
    };
    Schema {
        relations: vec![
            with_number(
                CONTACT,
                &[
                    ("mail", "text"),
                    ("mail_or_phone", "text"),
                    ("email", "text"),
                ],
            ),
            with_number(
                CUSTOMERS,
                &[
                    ("id", "int8"),
                    ("email", "text"),
                    ("phone", "text"),
                    ("note", "text"),
                ],
            ),
            with_number(STAFF, &[("id", "int8"), ("raw", "payload")]),
        ],
        ..Schema::new("public")
    }
}

fn given() -> Given {
    let given = Given::new().source("orders-dev").listens(7433);
    let schemas = vec![schema()];
    given.connector.set_catalog(schema_list(&schemas), schemas);
    given
}

// ------------------------------------------------------------ what a person does and sees

fn says(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    let id = id.into();
    opened.look(cx, |window, _| {
        Some(window.try_find(id)?.label()?.to_owned())
    })
}

fn there(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    opened.look(cx, |window, _| window.try_find(id).is_some())
}

#[track_caller]
fn assert_says(opened: &Opened, id: &'static str, expected: &str, cx: &mut TestAppContext) {
    assert_eq!(says(opened, id, cx).as_deref(), Some(expected), "{id}");
}

#[track_caller]
fn assert_focus(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    let is_there = opened.look(cx, |window, _| has_focus(window, id.clone()));
    assert!(is_there, "{id:?} does not have the focus");
}

fn write(opened: &Opened, words: &str, cx: &mut TestAppContext) {
    for key in words.chars() {
        opened.look(cx, |window, cx| window.press(&key.to_string(), cx));
    }
    opened.settle(cx);
}

fn open_page(opened: &Opened, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        let right = ClickOptions::new().with_button(MouseButton::Right);
        window.click_with_options(("source", 1_u64), right, cx);
    });
    press(opened, Role::MenuItem, "Masked columns…", cx);
}

/// Presses what is called so, or begins so.
#[track_caller]
fn press(opened: &Opened, role: Role, name: &str, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        let all = window.find_all_by_role(role);
        let mut all = all.into_iter();
        let one = all.find(|one| one.label().is_some_and(|label| label.starts_with(name)));
        let at = one
            .unwrap_or_else(|| panic!("there is no {name:?}"))
            .bounds()
            .center();
        window.drag(at, at, cx);
    });
    opened.settle(cx);
}

fn answer(
    opened: &Opened,
    answer: Result<(Vec<MaskedColumn>, Vec<RelationRef>), RunError>,
    cx: &mut TestAppContext,
) {
    played::masked_columns(opened, SOURCE, answer, cx);
}

/// The list of the schemas comes first, then what is in each. The runtime tells of both, but not twice in one moment.
fn read_schemas(opened: &Opened, cx: &mut TestAppContext) {
    opened.pass(cx, Duration::from_millis(100));
}

/// The page is open and has this list.
fn page_with(
    given: Given,
    list: Vec<MaskedColumn>,
    tables: Vec<RelationRef>,
    cx: &mut TestAppContext,
) -> Opened {
    let opened = given.open(cx);
    opened.without_runtime(cx, |cx, opened| {
        open_page(opened, cx);
        answer(opened, Ok((list, tables)), cx);
    });
    opened.settle(cx);
    opened
}

fn page(cx: &mut TestAppContext) -> Opened {
    page_with(given(), list(), tables(), cx)
}

/// What a screen reader says for each row that is drawn.
fn rows(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.settle(cx);
    opened.look(cx, |window, _| {
        let rows = window.find_all_by_role(Role::ListBoxOption);
        let rows = rows.iter().filter_map(|row| row.label());
        rows.map(str::to_owned).collect()
    })
}

#[track_caller]
fn row_of(opened: &Opened, column: &str, cx: &mut TestAppContext) -> (usize, String) {
    let rows = rows(opened, cx);
    let start = format!("{column}. ");
    let at = rows.iter().position(|row| row.starts_with(&start));
    let at = at.unwrap_or_else(|| panic!("{column} is not in {rows:#?}"));
    (at, rows[at].clone())
}

fn act_on(opened: &Opened, column: &str, cx: &mut TestAppContext) {
    let (at, _) = row_of(opened, column, cx);
    opened.click(("masks-act", at), cx);
}

/// Goes with the Tab key until it is there.
#[track_caller]
fn walk_to(opened: &Opened, id: &'static str, cx: &mut TestAppContext) {
    for _ in 0..60 {
        if opened.look(cx, |window, _| {
            window.try_find(id).is_some() && has_focus(window, id)
        }) {
            return;
        }
        opened.press("tab", cx);
    }
    panic!("no Tab leads to {id}");
}

/// The names in the question, in their order.
fn copies(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    (0..9_usize)
        .map_while(|at| says(opened, ("unmask-copy", at), cx))
        .collect()
}

fn choose(opened: &Opened, label: &str, cx: &mut TestAppContext) {
    press(opened, Role::RadioButton, label, cx);
}

// ------------------------------------------------------------ before there is a list

/// Without it agents get nothing. So nothing here may look as if everything were fine.
#[gpui_kit::test]
fn a_list_that_cannot_be_read_says_so_and_what_comes_of_it(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.without_runtime(cx, |cx, opened| {
        open_page(opened, cx);
        assert_says(opened, "masks-checked", text::CHECKING, cx);
        assert!(there(opened, "masks-read", cx));
        assert!(!there(opened, "masks-none", cx), "nobody knows that yet");
        answer(opened, Err(RunError::ConnectionLost), cx);
        let (what, then) = text::not_read("orders-dev");
        assert_says(opened, "masks-not-read", &format!("{what} {then}"), cx);
        assert_says(opened, "masks-checked", text::NEVER_CHECKED, cx);
        assert!(!there(opened, "masks-none", cx));

        opened.click("masks-try-again", cx);
        assert!(!there(opened, "masks-not-read", cx));
        answer(opened, Ok((list(), tables())), cx);
        assert!(!there(opened, "masks-read", cx));
    });
    assert_eq!(rows(&opened, cx).len(), 6);

    // The next time the last list stays, and says that it is not used.
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-check", cx);
        answer(opened, Err(RunError::ConnectionLost), cx);
    });
    assert!(there(&opened, "masks-last", cx));
    assert_eq!(rows(&opened, cx).len(), 6);
}

#[gpui_kit::test]
fn a_source_without_a_masked_column_says_so(cx: &mut TestAppContext) {
    let opened = page_with(given(), Vec::new(), tables(), cx);
    assert_says(&opened, "masks-none", text::NONE_MASKED, cx);
    opened.click("masks-look-in-all", cx);
    read_schemas(&opened, cx);
    assert_eq!(rows(&opened, cx).len(), 9);
    assert_focus(&opened, "masks-filter", cx);
}

/// Nobody could say which copies go with it, and no list is not the same as a list without copies.
#[gpui_kit::test]
fn without_a_list_nothing_is_unmasked_and_the_page_says_why(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.without_runtime(cx, |cx, opened| {
        open_page(opened, cx);
        assert!(!there(opened, "masks-count", cx), "nobody knows how many");
        answer(opened, Err(RunError::ConnectionLost), cx);
        assert!(!there(opened, "masks-count", cx));
    });
    choose(&opened, text::ALL, cx);
    read_schemas(&opened, cx);
    assert_says(&opened, "masks-count", "9 columns", cx);
    opened.without_runtime(cx, |cx, opened| {
        for is_being_read in [false, true] {
            act_on(opened, "public.customers.email", cx);
            assert!(!there(opened, "unmask", cx), "{is_being_read}");
            let (what, why) = text::not_yet("orders-dev");
            assert_says(opened, "masks-problem", &format!("{what} {why}"), cx);
            if !is_being_read {
                // To hide something is never too early, and then the columns are read again.
                act_on(opened, "public.customers.note", cx);
                assert!(!there(opened, "masks-problem", cx));
            }
        }
        answer(opened, Ok((list(), tables())), cx);
        assert!(!there(opened, "masks-problem", cx), "now it is possible");
        act_on(opened, "public.customers.email", cx);
        assert_eq!(copies(opened, cx), ["public.customer_contact.mail"]);
        assert!(!there(opened, "unmask-doubt", cx));
    });
}

// ------------------------------------------------------------ why a column is masked

#[gpui_kit::test]
fn each_masked_column_says_why_in_words(cx: &mut TestAppContext) {
    let opened = page(cx);
    let of = |reason: &str| format!("{reason}. Enter: Unmask");
    let expected = [
        ("public.customers.email", of("Name contains “email”")),
        ("public.customers.phone", of("Name contains “phone”")),
        (
            "public.customer_contact.mail",
            of("View, made from customers.email"),
        ),
        (
            "public.customer_contact.mail_or_phone",
            of("View, made from customers.email. View, made from customers.phone"),
        ),
        (
            "public.customer_contact.email",
            of("Name contains “email”. View, made from customers.email"),
        ),
        ("public.staff.raw", of(text::NOT_KNOWN)),
    ];
    for (column, why) in expected {
        assert_eq!(row_of(&opened, column, cx).1, format!("{column}. {why}"),);
    }
    assert_says(&opened, "masks-count", "6 columns", cx);
}

/// A name of the server can hold characters that turn or hide what stands beside them.
#[gpui_kit::test]
fn a_name_cannot_make_a_row_look_like_another(cx: &mut TestAppContext) {
    let evil = column(STAFF, 7, "raw\u{202e}liame");
    let why = vec![MaskReason::NotKnown];
    let opened = page_with(given(), vec![masked(evil, why)], tables(), cx);
    let rows = rows(&opened, cx);
    assert!(
        rows[0].contains("U+202E") && !rows[0].contains('\u{202e}'),
        "{rows:?}"
    );
}

// ------------------------------------------------------------ unmasking

fn is_shown(opened: &Opened, column: &ColumnRef, cx: &TestAppContext) -> bool {
    opened.desk.read_with(cx, |desk, _| {
        desk.workspace().policy(SOURCE).masks.is_shown(column)
    })
}

#[gpui_kit::test]
fn unmasking_asks_first_and_names_what_opens_with_it(cx: &mut TestAppContext) {
    let opened = page(cx);
    act_on(&opened, "public.customers.email", cx);
    assert!(!is_shown(&opened, &email(), cx), "nobody has answered");
    assert_says(&opened, "unmask", &text::asks("public.customers.email"), cx);
    // The one with a name of its own stays masked, and so does the one that has the phone number too.
    assert_says(&opened, "unmask-copies", &text::copies_go_with(1), cx);
    let copy = says(&opened, ("unmask-copy", 0_usize), cx);
    assert_eq!(copy.as_deref(), Some("public.customer_contact.mail"));
    assert!(!there(&opened, ("unmask-copy", 1_usize), cx));

    // A key that was meant for the list changes nothing.
    assert_focus(&opened, "unmask-keep", cx);
    opened.press("enter", cx);
    assert!(!there(&opened, "unmask", cx));
    assert!(!is_shown(&opened, &email(), cx));

    act_on(&opened, "public.customers.email", cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("unmask-yes", cx);
        assert!(!there(opened, "unmask", cx));
        assert!(is_shown(opened, &email(), cx));
    });
}

/// Nobody can switch off that every value is looked into, and nobody finds everything with it.
#[gpui_kit::test]
fn the_question_says_what_leaves_and_promises_neither_more_nor_less(cx: &mut TestAppContext) {
    let opened = page(cx);
    act_on(&opened, "public.customers.phone", cx);
    let question = opened.for_screen_reader(cx).to_string();
    for words in [
        "Phone numbers",
        "What looks like an email address",
        "as far as Tandem recognises it",
        "Cannot be taken back",
    ] {
        assert!(question.contains(words), "{words} in {question}");
    }
    assert!(!there(&opened, "unmask-copies", cx));
}

#[gpui_kit::test]
fn a_copy_says_that_the_original_stays_masked(cx: &mut TestAppContext) {
    let opened = page(cx);
    act_on(&opened, "public.customer_contact.mail", cx);
    let about = says(&opened, ("unmask-about", 1_usize), cx);
    let stays = text::original_stays("public.customers.email");
    assert_eq!(about, Some(stays));
    opened.press("escape", cx);
    act_on(&opened, "public.staff.raw", cx);
    let about = says(&opened, ("unmask-about", 1_usize), cx);
    assert_eq!(about.as_deref(), Some(text::MAY_HAVE_MASKED));
}

#[gpui_kit::test]
fn what_was_unmasked_has_its_own_place_and_can_be_masked_again(cx: &mut TestAppContext) {
    let opened = page(cx);
    act_on(&opened, "public.customers.phone", cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("unmask-yes", cx);
        assert!(
            !rows(opened, cx)
                .iter()
                .any(|row| row.starts_with("public.customers.phone")),
            "it is not masked any more, also before the next list is there"
        );
        choose(opened, text::SHOWN, cx);
        let (_, row) = row_of(opened, "public.customers.phone", cx);
        assert!(row.ends_with("Enter: Mask again"), "{row}");
        act_on(opened, "public.customers.phone", cx);
        assert!(!is_shown(opened, &phone(), cx));
        assert_says(opened, "masks-none", text::NONE_SHOWN, cx);
        assert_says(
            opened,
            "masks-told",
            &text::is_masked_now("public.customers.phone"),
            cx,
        );
        choose(opened, text::MASKED, cx);
        row_of(opened, "public.customers.phone", cx);
    });
}

/// Another person at the same machine, or another window, was faster.
#[gpui_kit::test]
fn a_question_that_is_answered_already_goes(cx: &mut TestAppContext) {
    let opened = page(cx);
    act_on(&opened, "public.customers.phone", cx);
    assert!(there(&opened, "unmask", cx));
    let show = Command::SetMasks {
        source: SOURCE,
        columns: vec![(phone(), tandem_core::MaskWish::Show)],
        seen: Vec::new(),
    };
    opened.send(cx, show).unwrap();
    opened.settle(cx);
    assert!(!there(&opened, "unmask", cx));
}

/// Between a yes and the next list, and after that one failed, the last list is not the whole truth any more.
#[gpui_kit::test]
fn what_was_unmasked_a_moment_ago_counts_in_the_next_question(cx: &mut TestAppContext) {
    for has_failed in [false, true] {
        let opened = page(cx);
        act_on(&opened, "public.customers.email", cx);
        opened.without_runtime(cx, |cx, opened| {
            opened.click("unmask-yes", cx);
            if has_failed {
                answer(opened, Err(RunError::ConnectionLost), cx);
            }
            let rows = rows(opened, cx);
            let is_there = |name: &str| rows.iter().any(|row| row.starts_with(name));
            assert!(
                !is_there("public.customer_contact.mail. "),
                "it is open with its original: {rows:#?}"
            );

            act_on(opened, "public.customer_contact.mail_or_phone", cx);
            let about = says(opened, ("unmask-about", 1_usize), cx);
            let stays = text::original_stays("public.customers.phone");
            assert_eq!(about, Some(stays), "and not the email too");
            assert_eq!(says(opened, ("unmask-about", 2_usize), cx), None);
            opened.press("escape", cx);

            act_on(opened, "public.customers.phone", cx);
            let both = "public.customer_contact.mail_or_phone";
            assert_eq!(copies(opened, cx), [both]);
            let doubt = match has_failed {
                true => text::NOT_READ_AGAIN,
                false => text::BEING_READ_AGAIN,
            };
            assert_says(opened, "unmask-doubt", doubt, cx);
            let question = opened.for_screen_reader(cx).to_string();
            assert!(question.contains(&format!("{both}. {doubt}")), "{question}");
        });
        opened.close_window(cx);
    }
}

/// The list that comes while somebody reads the question can name another copy.
#[gpui_kit::test]
fn the_question_follows_the_list(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-check", cx);
        act_on(opened, "public.customers.email", cx);
        assert_says(opened, "unmask-doubt", text::BEING_READ_AGAIN, cx);
        let mut now = list();
        let why = vec![copy(email(), CopiedBy::View)];
        now.push(masked(column(STAFF, 3, "contact"), why));
        answer(opened, Ok((now, tables())), cx);
        assert!(!there(opened, "unmask-doubt", cx));
        let expected = ["public.customer_contact.mail", "public.staff.contact"];
        assert_eq!(copies(opened, cx), expected);
    });
}

/// It was unmasked with its original, somewhere else or a moment ago.
#[gpui_kit::test]
fn the_question_of_a_copy_goes_when_its_original_is_unmasked(cx: &mut TestAppContext) {
    let opened = page(cx);
    act_on(&opened, "public.customer_contact.mail", cx);
    assert!(there(&opened, "unmask", cx));
    opened.without_runtime(cx, |cx, opened| {
        let show = Command::SetMasks {
            source: SOURCE,
            columns: vec![(email(), tandem_core::MaskWish::Show)],
            seen: Vec::new(),
        };
        opened.send(cx, show).unwrap();
        assert!(!there(opened, "unmask", cx));
        assert_focus(opened, "masks-list", cx);
    });
}

// ------------------------------------------------------------ every other column

#[gpui_kit::test]
fn a_column_that_nobody_has_masked_is_masked_without_a_question(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.click("masks-another", cx);
    read_schemas(&opened, cx);
    assert_focus(&opened, "masks-filter", cx);
    write(&opened, "note", cx);
    assert_says(&opened, "masks-count", "1 of 9 columns", cx);
    let (_, row) = row_of(&opened, "public.customers.note", cx);
    assert!(row.contains(text::NOT_MASKED), "{row}");
    opened.without_runtime(cx, |cx, opened| {
        act_on(opened, "public.customers.note", cx);
        let (_, row) = row_of(opened, "public.customers.note", cx);
        assert!(row.contains("Masked by you"), "{row}");
    });
}

#[gpui_kit::test]
fn what_is_not_found_among_the_masked_ones_is_looked_for_in_all(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.click("masks-filter", cx);
    write(&opened, "note", cx);
    assert_says(&opened, "masks-none", &text::none_found("note"), cx);
    opened.click("masks-look-in-all", cx);
    read_schemas(&opened, cx);
    row_of(&opened, "public.customers.note", cx);
}

#[gpui_kit::test]
fn the_keyboard_alone_finds_a_column_and_unmasks_it(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.click("masks-filter", cx);
    write(&opened, "raw", cx);
    opened.press("down", cx);
    assert_focus(&opened, "masks-list", cx);
    opened.press("enter", cx);
    assert_says(&opened, "unmask", &text::asks("public.staff.raw"), cx);
    opened.press("escape", cx);
    assert_focus(&opened, "masks-list", cx);
    opened.press("up", cx);
    assert_focus(&opened, "masks-filter", cx);
}

/// A person with 5,000 tables must find one column, and the window goes on meanwhile.
#[gpui_kit::test]
fn one_column_of_5_000_tables_is_found(cx: &mut TestAppContext) {
    let names: Vec<_> = (0..5_000_u32).map(|at| format!("orders_{at:04}")).collect();
    let made = (1_000..).zip(&names).map(|(number, name)| {
        let columns = [("id", "int8"), ("email", "text"), ("total", "numeric")];
        let mut table = table("public", name, &columns);
        table.relation.number = Some(number);
        table
    });
    let made: Vec<_> = made.collect();
    let tables: Vec<_> = made.iter().map(|table| table.relation.clone()).collect();
    let masked = tables.iter().map(|table| MaskedColumn {
        column: ColumnRef {
            relation: table.clone(),
            number: Some(2),
            name: "email".into(),
        },
        why: vec![MaskReason::Name("email".into())],
    });
    let masked = masked.collect();
    let schemas = vec![Schema {
        relations: made.into_iter().map(Into::into).collect(),
        ..Schema::new("public")
    }];
    let given = Given::new().source("orders-dev").listens(7433);
    given.connector.set_catalog(schema_list(&schemas), schemas);

    let opened = page_with(given, masked, tables, cx);
    assert_says(&opened, "masks-count", "5,000 columns", cx);
    assert!(rows(&opened, cx).len() < 60, "only what is seen is drawn");
    opened.click("masks-another", cx);
    read_schemas(&opened, cx);
    assert_says(&opened, "masks-count", "15,000 columns", cx);
    write(&opened, "4711 total", cx);
    assert_eq!(rows(&opened, cx).len(), 1);
    row_of(&opened, "public.orders_4711.total", cx);
}

// ------------------------------------------------------------ new tables

#[gpui_kit::test]
fn a_new_table_is_shown_with_what_is_masked_in_it_until_somebody_has_looked(
    cx: &mut TestAppContext,
) {
    let known = |list: Vec<MaskedColumn>| {
        let of_staff = |one: &MaskedColumn| one.column.relation == relation(STAFF);
        list.into_iter().filter(|one| !of_staff(one)).collect()
    };
    let opened = page_with(given(), known(list()), tables()[..2].to_vec(), cx);
    assert!(
        !there(&opened, "masks-new", cx),
        "the first list is no news"
    );
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-check", cx);
        answer(opened, Ok((list(), tables())), cx);
    });
    let then = text::in_new_tables(1, Some("raw"), false);
    let news = format!("{} {then}", text::new_tables("public.staff", 0));
    assert_says(&opened, "masks-new", &news, cx);

    opened.click("masks-look-at-new", cx);
    read_schemas(&opened, cx);
    let expected = ["public.staff.id", "public.staff.raw"];
    let rows = rows(&opened, cx);
    assert_eq!(rows.len(), 2, "{rows:?}");
    for column in expected {
        row_of(&opened, column, cx);
    }
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-rest", cx);
        assert!(!there(opened, "masks-new", cx));
        assert_focus(opened, "masks-list", cx);
        row_of(opened, "public.staff.raw", cx);
    });
}

// ------------------------------------------------------------ the keyboard

/// Everything that the human has decided about the columns.
fn rules(opened: &Opened, cx: &TestAppContext) -> Vec<(ColumnRef, MaskRule)> {
    opened.desk.read_with(cx, |desk, _| {
        let masks = &desk.workspace().policy(SOURCE).masks;
        let rules = masks
            .columns()
            .map(|one| (one.column.clone(), one.rule.clone()));
        rules.collect()
    })
}

#[track_caller]
fn assert_keys_do_nothing(opened: &Opened, cx: &mut TestAppContext) {
    let now = |opened: &Opened, cx: &TestAppContext| {
        let mode = |desk: &crate::desk::Desk, _: &_| desk.workspace().agent_mode(SOURCE);
        (rules(opened, cx), opened.desk.read_with(cx, mode))
    };
    let before = now(opened, cx);
    opened.press("enter space enter", cx);
    assert_eq!(now(opened, cx), before);
    assert!(!there(opened, "unmask", cx), "it asks about a column");
    let problem = says(opened, "masks-problem", cx);
    assert_eq!(problem, None, "a key was meant for a row");
}

fn tabs(opened: &Opened, cx: &TestAppContext) -> usize {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs().len())
}

/// A button that has done its work goes, or the note with it. Somebody without a mouse goes on beside it, and a second
/// Enter is for nothing.
#[gpui_kit::test]
fn a_button_that_goes_leaves_the_keyboard_beside_every_row(cx: &mut TestAppContext) {
    for (id, which, rests) in [
        ("masks-try-again", text::MASKED, "masks-list"),
        ("masks-try-again", text::ALL, "masks-list"),
        ("masks-try-again", text::SHOWN, "masks"),
        ("masks-let-in", text::MASKED, "masks-list"),
        ("masks-let-in", text::ALL, "masks-list"),
        ("masks-let-in", text::SHOWN, "masks"),
    ] {
        let opened = page(cx);
        choose(&opened, which, cx);
        read_schemas(&opened, cx);
        opened.without_runtime(cx, |cx, opened| {
            opened.click("masks-check", cx);
            answer(opened, Err(RunError::ConnectionLost), cx);
            opened.click("masks-filter", cx);
            walk_to(opened, id, cx);
            opened.press("enter", cx);
            if id == "masks-try-again" {
                assert_keys_do_nothing(opened, cx);
                assert_focus(opened, id, cx);
                let is_off = opened.look(cx, |window, _| window.find(id).disabled());
                assert_eq!(is_off, Some(true));
                assert!(there(opened, "masks-read", cx), "it says what it does");
                answer(opened, Ok((list(), tables())), cx);
            }
            assert!(!there(opened, id, cx));
            assert_focus(opened, rests, cx);
            assert_keys_do_nothing(opened, cx);
            let before = tabs(opened, cx);
            opened.press("secondary-t", cx);
            assert_eq!(tabs(opened, cx), before + 1, "{id}: no shortcut works");
        });
        opened.close_window(cx);
    }
}

/// It fails once more, and whoever has pressed it can do so again at once.
#[gpui_kit::test]
fn the_list_can_be_read_again_and_again_with_enter(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.without_runtime(cx, |cx, opened| {
        open_page(opened, cx);
        answer(opened, Err(RunError::ConnectionLost), cx);
        walk_to(opened, "masks-try-again", cx);
        for _ in 0..3 {
            opened.press("enter", cx);
            assert!(there(opened, "masks-read", cx));
            answer(opened, Err(RunError::ConnectionLost), cx);
            assert!(there(opened, "masks-not-read", cx));
            assert_focus(opened, "masks-try-again", cx);
        }
        assert_eq!(rules(opened, cx), []);
    });
}

/// The same for the schemas, which are read apart from the list.
#[gpui_kit::test]
fn a_schema_can_be_read_again_with_enter(cx: &mut TestAppContext) {
    let public = || CatalogScope::Schema("public".into());
    let given = given();
    let fails = script().fail(RunError::ConnectionLost);
    given.connector.on_catalog(public(), fails);
    let connector = given.connector.clone();
    let opened = page_with(given, list(), tables(), cx);
    choose(&opened, text::ALL, cx);
    read_schemas(&opened, cx);
    opened.click("masks-filter", cx);
    walk_to(&opened, "masks-read-again", cx);
    let gate = Gate::new();
    connector.on_catalog(public(), script().hold(&gate));
    opened.press("enter", cx);
    assert_focus(&opened, "masks-read-again", cx);
    assert_keys_do_nothing(&opened, cx);
    gate.open();
    read_schemas(&opened, cx);
    assert!(!there(&opened, "masks-read-again", cx));
    assert_eq!(rows(&opened, cx).len(), 9);
    assert_keys_do_nothing(&opened, cx);
}

/// It goes by itself, while somebody stands on it.
#[gpui_kit::test]
fn a_note_that_is_over_leaves_the_keyboard_beside_every_row(cx: &mut TestAppContext) {
    for (has_list, rests) in [(false, "masks"), (true, "masks-list")] {
        let opened = given().open(cx);
        opened.without_runtime(cx, |cx, opened| {
            open_page(opened, cx);
            if has_list {
                answer(opened, Ok((list(), tables())), cx);
                opened.click("masks-check", cx);
            }
            answer(opened, Err(RunError::ConnectionLost), cx);
            walk_to(opened, "masks-try-again", cx);
            opened
                .send(cx, Command::FindMasked { source: SOURCE })
                .unwrap();
            assert!(!there(opened, "masks-try-again", cx));
            assert_focus(opened, rests, cx);
            assert_keys_do_nothing(opened, cx);
        });
        opened.close_window(cx);
    }
}

/// The button goes while the question lies over it. Without a focus no key says anything.
#[gpui_kit::test]
fn whoever_stays_finds_a_focus_also_if_its_button_has_gone(cx: &mut TestAppContext) {
    let opened = given().tab(1, "", "SELECT 1").open(cx);
    opened.without_runtime(cx, |cx, opened| {
        open_page(opened, cx);
        answer(opened, Err(RunError::ConnectionLost), cx);
        opened.store.fill_disk(true);
        opened.click("masks-filter", cx);
        walk_to(opened, "masks-try-again", cx);
        let hide = Command::SetSharing {
            source: SOURCE,
            shares_work: false,
        };
        opened.send(cx, hide).unwrap();
        opened.pass(cx, Duration::from_secs(1));
        assert!(!opened.wants_to_close(cx));
        opened.pass(cx, Duration::from_secs(1));
        assert!(there(opened, "quit-question", cx));
        opened
            .send(cx, Command::FindMasked { source: SOURCE })
            .unwrap();
        answer(opened, Ok((list(), tables())), cx);

        opened.press("escape", cx);
        assert!(!there(opened, "quit-question", cx));
        opened.look(cx, |window, cx| {
            let focus = window.focused(cx).expect("nobody has the focus");
            assert!(focus.is_rendered(window));
        });
        assert_keys_do_nothing(opened, cx);
        let before = tabs(opened, cx);
        opened.press("secondary-t", cx);
        assert_eq!(tabs(opened, cx), before + 1, "no shortcut works");
    });
}

/// What was done to a row takes it out of the list, and the next one stands where it was.
#[gpui_kit::test]
fn a_row_that_goes_leaves_the_keyboard_to_none(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-filter", cx);
        write(opened, "customers.phone", cx);
        opened.press("enter enter", cx);
        assert!(there(opened, "unmask", cx), "the first row was chosen");
        // The safe answer changes nothing, and one more Enter asks again.
        opened.press("enter", cx);
        assert!(!there(opened, "unmask", cx));
        assert_focus(opened, "masks-list", cx);
        opened.press("enter", cx);
        assert!(there(opened, "unmask", cx));

        opened.press("shift-tab", cx);
        assert_focus(opened, "unmask-yes", cx);
        opened.press("enter", cx);
        assert!(is_shown(opened, &phone(), cx));
        assert_keys_do_nothing(opened, cx);
        answer(opened, Ok((list(), tables())), cx);
        assert_keys_do_nothing(opened, cx);
    });
}

/// The first arrow key chooses the row that stands there, and then the keys are for it again.
#[gpui_kit::test]
fn an_arrow_key_goes_on_from_where_nothing_is_chosen(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-filter", cx);
        walk_to(opened, "masks-let-in", cx);
        opened.press("enter", cx);
        assert_focus(opened, "masks-list", cx);
        assert_keys_do_nothing(opened, cx);
        opened.press("down enter", cx);
        assert!(there(opened, "unmask", cx));
        let first = says(opened, "question-title", cx).unwrap();
        assert!(first.contains("customer_contact"), "{first}");
    });
}

/// A button leads to the field, and nobody has looked for anything yet.
#[gpui_kit::test]
fn enter_in_the_empty_field_masks_nothing(cx: &mut TestAppContext) {
    let opened = page_with(given(), Vec::new(), tables(), cx);
    opened.click("masks-filter", cx);
    walk_to(&opened, "masks-look-in-all", cx);
    opened.press("enter", cx);
    read_schemas(&opened, cx);
    assert_eq!(rows(&opened, cx).len(), 9);
    assert_focus(&opened, "masks-filter", cx);
    assert_keys_do_nothing(&opened, cx);
}

/// This one stays and waits, and so does the keyboard.
#[gpui_kit::test]
fn check_again_keeps_the_keyboard(cx: &mut TestAppContext) {
    let opened = page(cx);
    opened.without_runtime(cx, |cx, opened| {
        walk_to(opened, "masks-check", cx);
        opened.press("enter", cx);
        assert_focus(opened, "masks-check", cx);
        answer(opened, Ok((list(), tables())), cx);
        assert_focus(opened, "masks-check", cx);
    });
}

// ------------------------------------------------------------ the page itself

#[gpui_kit::test]
fn a_source_has_one_page_and_it_goes_with_the_source(cx: &mut TestAppContext) {
    let opened = page(cx);
    open_page(&opened, cx);
    let pages = opened.look(cx, |window, _| {
        let tabs = window.find_all_by_role(Role::Tab);
        let tabs = tabs.iter().filter_map(|tab| tab.label());
        let name = text::page("orders-dev");
        tabs.filter(|label| label.starts_with(&name)).count()
    });
    assert_eq!(pages, 1);
    act_on(&opened, "public.customers.phone", cx);
    opened
        .send(
            cx,
            Command::RemoveSource {
                source: SOURCE,
                leave_password: false,
            },
        )
        .unwrap();
    opened.settle(cx);
    assert!(!there(&opened, "masks", cx));
    assert!(!there(&opened, "unmask", cx));
}

#[gpui_kit::test]
fn off_is_said_on_the_page_and_ended_there(cx: &mut TestAppContext) {
    let opened = page(cx);
    let (what, then) = text::off("orders-dev");
    assert_says(&opened, "masks-off", &format!("{what} {then}"), cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("masks-let-in", cx);
        assert!(!there(opened, "masks-off", cx));
        let mode = opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().agent_mode(SOURCE));
        assert_eq!(mode, AgentMode::Draft);
    });
}

#[gpui_kit::test]
fn production_keeps_its_edge(cx: &mut TestAppContext) {
    let given = Given::new()
        .source_of("prod-primary", Environment::Production)
        .listens(7433);
    let opened = page_with(given, list(), tables(), cx);
    assert_says(&opened, "masks-environment", "Production", cx);
    assert_says(&opened, "masks-checked", &text::checked(MINUTE), cx);
}
