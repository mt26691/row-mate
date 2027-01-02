//! What agents get of a result, as the human reads it, and what the workspace learns of what they have before them. Here
//! and not in `tests/ui`, because only the runtime can say what is known about a result.

use crate::{
    played,
    strings::{agents, gets as text, masks as masks_text},
    support::{Given, Opened, has_focus},
};
use gpui_kit::{
    ClipboardItem, ElementId, Role, ScrollDelta, TestAppContext, point, px,
    test::{TestQueryExt, TestWindowExt},
};
use std::{collections::BTreeMap, time::Duration};
use tandem_core::{
    AgentMode, Answer, CodeRef, ColumnRef, Command, Environment, Look, MaskReason, MaskedColumn,
    Origin, Origins, Output, Outputs, RelationRef, ResultCheck, RunError, RunId, SourceId,
    StatementClass, StatementFacts, StoreError, TabId, UnknownPart,
};
use tandem_testkit::script;

const SOURCE: SourceId = SourceId::new(1);
const STATEMENT: &str = "SELECT * FROM customers";
const WORD: &str = "gets";
const CARD: &str = "gets-card";

fn customers() -> RelationRef {
    RelationRef {
        number: Some(10),
        schema: Some("public".into()),
        name: "customers".into(),
    }
}

fn column(number: u32, name: &str) -> ColumnRef {
    ColumnRef {
        relation: customers(),
        number: Some(number),
        name: name.into(),
    }
}

fn of(name: &str) -> Origins {
    let number = match name {
        "email" => 2,
        "phone" => 3,
        _ => 4,
    };
    [Origin::Column(column(number, name))].into()
}

fn facts(
    outputs: impl Into<Vec<Output>>,
    unknown: impl IntoIterator<Item = UnknownPart>,
) -> StatementFacts {
    StatementFacts {
        class: StatementClass::Read,
        unknown: unknown.into_iter().collect(),
        relations: [customers()].into(),
        outputs: Outputs::Columns(outputs.into()),
        other_uses: Default::default(),
        fills: BTreeMap::new(),
        parameters: BTreeMap::new(),
        undo: Answer::Yes,
        side_effects: Default::default(),
        missing_where: Answer::No,
    }
}

/// `price_with_tax(numeric)`, which nobody has looked into.
fn a_function() -> UnknownPart {
    UnknownPart::Function(CodeRef {
        number: 99,
        signature: "price_with_tax(numeric)".into(),
    })
}

/// With a tab on `orders-dev`, whose statement gives two customers.
fn given() -> Given {
    let given = Given::new().source("orders-dev").listens(7433);
    given.connector.on(
        STATEMENT,
        script().text(
            ["id", "email", "note"],
            &[
                [Some("1"), Some("a@example.com"), None],
                [Some("2"), Some("b@example.com"), Some("calls at noon")],
            ],
        ),
    );
    given
}

fn arrive(opened: &Opened, cx: &mut TestAppContext) {
    for _ in 0..10 {
        opened.pass(cx, Duration::from_millis(4));
    }
}

fn run(opened: &Opened, cx: &mut TestAppContext) -> RunId {
    opened.press("secondary-enter", cx);
    arrive(opened, cx);
    opened.desk.read_with(cx, |desk, _| {
        let tab = desk.workspace().tabs().last().expect("no tab is open");
        tab.run.expect("nothing has run")
    })
}

fn open_with(given: Given, statement: &str, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1_u64), cx));
    opened.look(cx, |window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(statement.to_owned()));
        window.press("secondary-v", cx);
    });
    arrive(&opened, cx);
    opened
}

fn mode(opened: &Opened, mode: AgentMode, cx: &mut TestAppContext) {
    let command = Command::SetAgentMode {
        source: SOURCE,
        mode,
        for_production: true,
    };
    opened.send(cx, command).unwrap();
}

/// The columns of the source are known, and these two are masked.
fn let_agents_in(opened: &Opened, cx: &mut TestAppContext) {
    let why = |word: &str| vec![MaskReason::Name(word.into())];
    let masked = vec![
        MaskedColumn {
            column: column(2, "email"),
            why: why("email"),
        },
        MaskedColumn {
            column: column(3, "phone"),
            why: why("phone"),
        },
    ];
    opened.without_runtime(cx, |cx, opened| {
        mode(opened, AgentMode::Draft, cx);
        played::masked_columns(opened, SOURCE, Ok((masked, vec![customers()])), cx);
    });
    opened.settle(cx);
}

/// Agents see the source, the statement has run, and this is known about it.
fn checked(facts: StatementFacts, cx: &mut TestAppContext) -> (Opened, RunId) {
    let opened = open_with(given(), STATEMENT, cx);
    let_agents_in(&opened, cx);
    let run = run(&opened, cx);
    answer(&opened, run, facts, cx);
    (opened, run)
}

/// This version cannot check anything yet and says so at once. So it is asked again.
fn answer(opened: &Opened, run: RunId, facts: StatementFacts, cx: &mut TestAppContext) {
    opened.without_runtime(cx, |cx, opened| {
        opened.send(cx, Command::CheckResult { run }).unwrap();
        played::result(opened, run, Some(facts), cx);
    });
}

fn says(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    let id = id.into();
    opened.look(cx, |window, _| {
        Some(window.try_find(id)?.label()?.to_owned())
    })
}

#[track_caller]
fn assert_says(opened: &Opened, id: impl Into<ElementId>, expected: &str, cx: &mut TestAppContext) {
    let id = id.into();
    assert_eq!(
        says(opened, id.clone(), cx).as_deref(),
        Some(expected),
        "{id:?}"
    );
}

fn there(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    says(opened, id, cx).is_some()
}

/// Every line of the list in the card.
fn columns(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    (0..20_usize)
        .map_while(|at| says(opened, ("gets-column", at), cx))
        .collect()
}

fn header(opened: &Opened, at: usize, cx: &mut TestAppContext) -> String {
    says(opened, ("col-header", at), cx).unwrap()
}

fn cell(row: u64, column: u64) -> ElementId {
    ("table-cell", row << 32 | column).into()
}

#[track_caller]
fn title_is(opened: &Opened, title: &str, cx: &mut TestAppContext) {
    assert_says(opened, CARD, &format!("{}: {title}", text::TITLE), cx);
}

// ------------------------------------------------------------ the header

/// The own view of the human never changes.
#[gpui_kit::test]
fn a_masked_column_says_so_in_its_header_and_keeps_its_value(cx: &mut TestAppContext) {
    let outputs = [
        Output::Clean,
        Output::Plain(of("email")),
        Output::Json(of("note")),
    ];
    let (opened, _) = checked(facts(outputs, []), cx);
    assert_eq!(header(&opened, 1, cx), "id, text");
    let masked = format!("email, text, {}", text::FOR_AGENTS);
    assert_eq!(header(&opened, 2, cx), masked);
    let partly = format!("note, text, {}", text::PARTLY_FOR_AGENTS);
    assert_eq!(header(&opened, 3, cx), partly);
    assert_says(&opened, cell(0, 2), "a@example.com", cx);
    assert_says(&opened, cell(1, 3), "calls at noon", cx);

    mode(&opened, AgentMode::Off, cx);
    opened.settle(cx);
    assert_eq!(header(&opened, 2, cx), "email, text");
    assert!(!there(&opened, WORD, cx));
}

/// Nobody reads a table whose columns jump because something was found out about them.
#[gpui_kit::test]
fn a_mark_does_not_change_how_wide_a_column_is(cx: &mut TestAppContext) {
    let opened = open_with(given(), STATEMENT, cx);
    let_agents_in(&opened, cx);
    let run = run(&opened, cx);
    let widths = |cx: &mut TestAppContext| {
        opened.look(cx, |window, _| {
            [1, 2, 3_usize].map(|at| window.find(("col-header", at)).bounds())
        })
    };
    let before = widths(cx);
    let all = [of("email"), of("email"), of("phone")].map(Output::Plain);
    answer(&opened, run, facts(all, []), cx);
    assert!(header(&opened, 1, cx).contains(text::FOR_AGENTS));
    assert_eq!(widths(cx), before);
}

// ------------------------------------------------------------ the word and its card

#[gpui_kit::test]
fn while_agents_do_not_see_the_source_nothing_is_said(cx: &mut TestAppContext) {
    let opened = open_with(given(), STATEMENT, cx);
    run(&opened, cx);
    assert!(there(&opened, "run-state", cx));
    assert!(!there(&opened, WORD, cx));
}

#[gpui_kit::test]
fn what_was_loaded_before_is_shared_by_running_it_again(cx: &mut TestAppContext) {
    let opened = open_with(given(), STATEMENT, cx);
    let before = run(&opened, cx);
    let_agents_in(&opened, cx);
    assert_says(&opened, WORD, text::NOT_SHARED, cx);
    opened.click(WORD, cx);
    let (title, says) = text::loaded_before("orders-dev", true);
    title_is(&opened, &title, cx);
    assert_says(&opened, ("gets-says", 0_usize), &says, cx);

    opened.click("gets-run-again", cx);
    arrive(&opened, cx);
    assert!(!there(&opened, CARD, cx));
    let now = opened.desk.read_with(cx, |desk, _| {
        let workspace = desk.workspace();
        let run = workspace.tabs()[0].run.unwrap();
        workspace.run(run).unwrap().clone()
    });
    assert_ne!(now.id, before);
    assert_ne!(now.check, ResultCheck::NotWanted);
}

#[gpui_kit::test]
fn what_hiding_does_not_reach_is_said_beside_it(cx: &mut TestAppContext) {
    let given = given()
        .agents(&["Claude Code"])
        .tab(1, "", STATEMENT)
        .opened_by_agent();
    let opened = given.open(cx);
    run(&opened, cx);
    let_agents_in(&opened, cx);
    let hide = Command::SetSharing {
        source: SOURCE,
        shares_work: false,
    };
    opened.send(cx, hide).unwrap();
    opened.click(WORD, cx);
    title_is(&opened, &text::hidden("orders-dev").0, cx);
    assert_says(&opened, ("gets-says", 1_usize), agents::THEIR_TABS, cx);
}

#[gpui_kit::test]
fn a_check_that_failed_can_be_tried_again(cx: &mut TestAppContext) {
    let opened = open_with(given(), STATEMENT, cx);
    let_agents_in(&opened, cx);
    let run = run(&opened, cx);
    assert_says(&opened, WORD, text::NOT_SHARED, cx);
    opened.click(WORD, cx);
    title_is(&opened, &text::check_failed().0, cx);
    opened.without_runtime(cx, |cx, opened| {
        opened.click("gets-check-again", cx);
        // The card stays and says how it goes on.
        assert_says(opened, WORD, text::CHECKING, cx);
        title_is(opened, &text::being_checked().0, cx);
        let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
        played::result(opened, run, Some(facts(all, [])), cx);
        assert_says(opened, WORD, "Agents: 1 column masked", cx);
        title_is(opened, "2 rows, 1 of 3 columns masked", cx);
    });
}

/// Each button goes with what it has done, and the card or the rows take the keys.
#[gpui_kit::test]
fn a_button_of_the_card_acts_once(cx: &mut TestAppContext) {
    for (button, rests) in [("gets-check-again", CARD), ("gets-run-again", "table")] {
        let opened = open_with(given(), STATEMENT, cx);
        let is_loaded_before = button == "gets-run-again";
        if !is_loaded_before {
            let_agents_in(&opened, cx);
        }
        run(&opened, cx);
        if is_loaded_before {
            let_agents_in(&opened, cx);
        }
        opened.click(WORD, cx);
        opened.press("tab", cx);
        opened.look(cx, |window, _| assert!(has_focus(window, button)));
        opened.press("enter", cx);
        arrive(&opened, cx);
        let sent = opened.connector.statements();
        for key in ["enter", "space", "enter"] {
            opened.press(key, cx);
            arrive(&opened, cx);
            opened.look(cx, |window, _| {
                assert!(has_focus(window, rests), "{button}")
            });
            assert_eq!(there(&opened, CARD, cx), rests == CARD);
            assert_eq!(opened.connector.statements(), sent);
        }
        opened.close_window(cx);
    }
}

#[gpui_kit::test]
fn the_card_says_why_and_names_the_others(cx: &mut TestAppContext) {
    let outputs = [
        Output::Clean,
        // Under its own name, so the reason is what somebody wants to know.
        Output::Plain(of("email")),
        Output::Made(of("phone")),
    ];
    let (opened, _) = checked(facts(outputs, []), cx);
    assert_says(&opened, WORD, "Agents: 2 columns masked", cx);
    opened.click(WORD, cx);
    title_is(&opened, "2 rows, 2 of 3 columns masked", cx);
    let expected = [
        "email: Name contains “email”",
        "note: Made from public.customers.phone",
        "1 other: As you see them",
    ];
    assert_eq!(columns(&opened, cx), expected);
    assert_says(&opened, ("gets-says", 0_usize), text::ALWAYS, cx);
}

/// "As you see them" alone would promise too much.
#[gpui_kit::test]
fn without_a_masked_column_the_card_still_says_what_is_replaced(cx: &mut TestAppContext) {
    let (opened, _) = checked(facts(vec![Output::Clean; 3], []), cx);
    assert_says(&opened, WORD, "Agents: no column masked", cx);
    opened.click(WORD, cx);
    title_is(&opened, "2 rows, no column masked", cx);
    assert!(columns(&opened, cx).is_empty());
    assert_says(&opened, ("gets-says", 0_usize), text::NONE_MASKED, cx);
    assert_says(&opened, ("gets-says", 1_usize), text::ALWAYS, cx);
}

#[gpui_kit::test]
fn a_part_that_tandem_does_not_know_is_named(cx: &mut TestAppContext) {
    let outputs = [Output::Clean, Output::Clean, Output::Unknown];
    let (opened, _) = checked(facts(outputs.clone(), [a_function()]), cx);
    assert_says(&opened, WORD, "Agents: 1 column masked", cx);
    opened.click(WORD, cx);
    let why = "Tandem does not know what price_with_tax(numeric) reads";
    assert_eq!(columns(&opened, cx)[0], format!("note: {why}"));
    assert_says(
        &opened,
        ("gets-says", 0_usize),
        text::OTHERWISE_COMPLETE,
        cx,
    );

    // With two of them nobody can say which one it is.
    let unknown = [a_function(), UnknownPart::Syntax("row lock".into())];
    let again = run(&opened, cx);
    answer(&opened, again, facts(outputs, unknown), cx);
    opened.click(WORD, cx);
    assert_eq!(
        columns(&opened, cx)[0],
        format!("note: {}", text::NOT_FOLLOWED)
    );
    let both = says(&opened, ("gets-says", 0_usize), cx).unwrap();
    for part in ["price_with_tax(numeric)", "row lock"] {
        assert!(both.contains(part), "{both}");
    }
}

/// Also if the facts are about another number of columns than there are.
#[gpui_kit::test]
fn of_a_statement_that_nobody_can_follow_no_value_leaves(cx: &mut TestAppContext) {
    let not_known = StatementFacts::not_known(UnknownPart::Tree);
    let (opened, _) = checked(not_known, cx);
    for _ in 0..2 {
        assert_says(&opened, WORD, "Agents: every column masked", cx);
        opened.click(WORD, cx);
        title_is(&opened, &text::nothing_known().0, cx);
        assert!(columns(&opened, cx).is_empty());
        for at in 1..=3 {
            assert!(header(&opened, at, cx).ends_with(text::FOR_AGENTS));
        }
        opened.press("escape", cx);
        let again = run(&opened, cx);
        answer(&opened, again, facts([Output::Clean], []), cx);
    }
}

#[gpui_kit::test]
fn the_card_speaks_of_a_few_columns_and_counts_the_rest(cx: &mut TestAppContext) {
    const WIDE: &str = "SELECT * FROM wide";
    let given = given();
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    given
        .connector
        .on(WIDE, script().text(names, &[[None; 12]]));
    let opened = open_with(given, WIDE, cx);
    let_agents_in(&opened, cx);
    let run = run(&opened, cx);
    let mut outputs = vec![Output::Clean; 2];
    outputs.extend(vec![Output::Plain(of("email")); 10]);
    answer(&opened, run, facts(outputs, []), cx);
    opened.click(WORD, cx);
    title_is(&opened, "1 row, 10 of 12 columns masked", cx);
    let columns = columns(&opened, cx);
    assert_eq!(columns.len(), 9);
    assert_eq!(columns[0], "c: Is public.customers.email");
    assert_eq!(columns[7], text::other_masked(3));
    assert_eq!(columns[8], "2 others: As you see them");
}

/// Each of these keeps everything back, and says so before it speaks of columns.
#[gpui_kit::test]
fn what_keeps_everything_back_comes_first(cx: &mut TestAppContext) {
    let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
    let (opened, _) = checked(facts(all, []), cx);

    opened.without_runtime(cx, |cx, opened| {
        // Nobody knows which columns are masked.
        opened
            .send(cx, Command::FindMasked { source: SOURCE })
            .unwrap();
        played::masked_columns(opened, SOURCE, Err(RunError::ConnectionLost), cx);
        assert_says(opened, WORD, text::NOT_SHARED, cx);
        opened.click(WORD, cx);
        title_is(opened, &masks_text::not_read("orders-dev").0, cx);
        opened.press("escape", cx);

        // Hiding leaves the schema, and without the list agents do not get that either.
        let hide = Command::SetSharing {
            source: SOURCE,
            shares_work: false,
        };
        opened.send(cx, hide).unwrap();
        opened.click(WORD, cx);
        title_is(opened, &masks_text::not_read("orders-dev").0, cx);
        opened
            .send(cx, Command::FindMasked { source: SOURCE })
            .unwrap();
        played::masked_columns(opened, SOURCE, Ok((Vec::new(), vec![customers()])), cx);
        title_is(opened, &text::hidden("orders-dev").0, cx);
        assert_eq!(header(opened, 2, cx), "email, text");

        opened
            .send(cx, Command::PauseAgents { pause: true })
            .unwrap();
        // It is open and says what holds now.
        title_is(opened, &agents::paused().0, cx);
        assert_says(opened, WORD, text::PAUSED, cx);
        opened
            .send(cx, Command::PauseAgents { pause: false })
            .unwrap();
        opened.click("gets-share", cx);
        let shares = opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().policy(SOURCE).shares_work);
        assert!(shares);
        assert!(there(opened, "gets-open-masked", cx));
    });
}

/// The rows of an earlier run stay below the error of the newest one, and agents get only the newest.
#[gpui_kit::test]
fn rows_of_an_earlier_run_are_not_shared(cx: &mut TestAppContext) {
    let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
    let (opened, _) = checked(facts(all, []), cx);
    opened
        .connector
        .on(STATEMENT, script().fail(RunError::ConnectionLost));
    run(&opened, cx);
    assert!(there(&opened, "rows-before", cx));
    assert_says(&opened, WORD, text::NOT_SHARED, cx);
    opened.click(WORD, cx);
    title_is(&opened, &text::earlier_run().0, cx);
    assert_eq!(header(&opened, 2, cx), "email, text");
}

#[gpui_kit::test]
fn the_card_is_reached_and_left_with_the_keyboard(cx: &mut TestAppContext) {
    let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
    let (opened, _) = checked(facts(all, []), cx);
    opened.click(cell(0, 1), cx);
    opened.press("shift-tab", cx);
    assert!(on(&opened, WORD, cx), "it is next to the rows");
    opened.press("enter", cx);
    assert!(on(&opened, CARD, cx));
    opened.press("tab", cx);
    assert!(on(&opened, "gets-open-masked", cx));
    opened.press("escape", cx);
    assert!(!there(&opened, CARD, cx));
    assert!(
        is_in_rows(&opened, cx),
        "the next arrow key belongs to the rows"
    );
}

fn on(opened: &Opened, id: &'static str, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        window.try_find(id).is_some() && has_focus(window, id)
    })
}

fn is_in_rows(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        let all = window.find_all_by_role(Role::Grid);
        all.iter().any(|grid| grid.focused() == Some(true))
    })
}

/// Something else happens while somebody stands on its button. The card says what holds now, and the next key is for it.
#[gpui_kit::test]
fn the_card_keeps_the_keyboard_when_its_button_goes(cx: &mut TestAppContext) {
    let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
    for what in ["pause", "hide", "disk"] {
        let (opened, _) = checked(facts(all.clone(), []), cx);
        opened.click(cell(0, 1), cx);
        opened.press("shift-tab", cx);
        opened.press("enter", cx);
        opened.press("tab", cx);
        assert!(on(&opened, "gets-open-masked", cx));
        let hide = Command::SetSharing {
            source: SOURCE,
            shares_work: false,
        };
        let command = match what {
            "pause" => Command::PauseAgents { pause: true },
            _ => hide,
        };
        opened.store.fill_disk(what == "disk");
        opened.send(cx, command).unwrap();
        opened.settle(cx);
        let title = match what {
            "pause" => agents::paused().0,
            "hide" => text::hidden("orders-dev").0,
            _ => agents::stopped(StoreError::DiskFull).0,
        };
        title_is(&opened, &title, cx);
        assert!(on(&opened, CARD, cx), "{what}");
        opened.press("escape", cx);
        assert!(!there(&opened, CARD, cx), "{what}");
        assert!(is_in_rows(&opened, cx), "{what}");
        opened.close_window(cx);
    }
}

/// Then there is nothing to say about agents, and the word goes with the card.
#[gpui_kit::test]
fn a_card_that_goes_leaves_the_keyboard_to_the_rows(cx: &mut TestAppContext) {
    let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
    for stands_on in [WORD, CARD, "gets-open-masked"] {
        let (opened, _) = checked(facts(all.clone(), []), cx);
        opened.click(cell(0, 1), cx);
        opened.press("shift-tab", cx);
        if stands_on != WORD {
            opened.press("enter", cx);
        }
        if stands_on == "gets-open-masked" {
            opened.press("tab", cx);
        }
        assert!(on(&opened, stands_on, cx));
        mode(&opened, AgentMode::Off, cx);
        opened.settle(cx);
        assert!(!there(&opened, WORD, cx) && !there(&opened, CARD, cx));
        assert!(is_in_rows(&opened, cx), "{stands_on}");
        opened.close_window(cx);
    }
}

#[gpui_kit::test]
fn the_card_closes_with_a_press_anywhere_else(cx: &mut TestAppContext) {
    let all = [Output::Clean, Output::Plain(of("email")), Output::Clean];
    let (opened, _) = checked(facts(all, []), cx);
    opened.click(WORD, cx);
    assert!(there(&opened, CARD, cx));
    opened.click(WORD, cx);
    assert!(!there(&opened, CARD, cx), "the same press opens it again");
    opened.click(WORD, cx);
    opened.click(cell(1, 1), cx);
    assert!(!there(&opened, CARD, cx));

    opened.click(WORD, cx);
    opened.click("gets-open-masked", cx);
    assert!(there(&opened, "masks", cx));
    assert!(!there(&opened, CARD, cx));
}

#[gpui_kit::test]
fn production_says_the_same_as_every_other_source(cx: &mut TestAppContext) {
    let given = Given::new()
        .source_of("prod-primary", Environment::Production)
        .listens(7433);
    given.connector.on(STATEMENT, script().rows(3));
    let opened = open_with(given, STATEMENT, cx);
    run(&opened, cx);
    assert!(!there(&opened, WORD, cx), "production starts at Off too");
    let_agents_in(&opened, cx);
    assert_says(&opened, WORD, text::NOT_SHARED, cx);
}

// ------------------------------------------------------------ what the workspace learns

fn look(opened: &Opened, tab: TabId, cx: &mut TestAppContext) -> Look {
    opened.pass(cx, Duration::from_millis(250));
    opened.look(cx, |_, _| {});
    opened.pass(cx, Duration::from_millis(250));
    opened.desk.read_with(cx, |desk, _| {
        let look = desk.workspace().look(tab);
        look.map(|look| Look::clone(look)).unwrap_or_default()
    })
}

fn tab(opened: &Opened, cx: &TestAppContext) -> TabId {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].id)
}

#[gpui_kit::test]
fn the_workspace_knows_the_rows_on_the_screen(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev");
    given.connector.on(STATEMENT, script().rows(400));
    let opened = open_with(given, STATEMENT, cx);
    let id = run(&opened, cx);
    let tab = tab(&opened, cx);
    let seen = look(&opened, tab, cx).visible.unwrap();
    assert_eq!(seen.run, id);
    let rows = seen.cells.rows().to_vec();
    assert_eq!(rows[0], 0);
    assert_eq!(seen.cells.all_rows, rows.len() as u64);
    assert!((5..60).contains(&rows.len()), "{rows:?}");
    assert_eq!(seen.cells.columns()[0], 0);

    opened.look(cx, |window, cx| {
        let down = ScrollDelta::Pixels(point(px(0.), px(-2_400.)));
        window.scroll("rows", down, cx);
    });
    // Not with each step of it.
    opened.pass(cx, Duration::from_millis(50));
    let now = opened.desk.read_with(cx, |desk, _| {
        desk.workspace().look(tab).unwrap().visible.clone().unwrap()
    });
    assert_eq!(now.cells.rows(), rows);
    let below = look(&opened, tab, cx).visible.unwrap();
    assert!(below.cells.rows()[0] > 50, "{below:?}");

    // Another tab is on top, and nobody sees these rows any more.
    opened.press("secondary-t", cx);
    assert_eq!(look(&opened, tab, cx).visible, None);
    opened.press("ctrl-shift-tab", cx);
    assert_eq!(look(&opened, tab, cx).visible, Some(below));
}

#[gpui_kit::test]
fn the_workspace_knows_the_columns_on_the_screen(cx: &mut TestAppContext) {
    const WIDE: &str = "SELECT * FROM wide";
    let names: [String; 40] = std::array::from_fn(|at| format!("a_long_name_{at}"));
    let given = given();
    let row = [[Some("x"); 40]];
    let script = script().text(names.each_ref().map(String::as_str), &row);
    given.connector.on(WIDE, script);
    let opened = open_with(given, WIDE, cx);
    run(&opened, cx);
    let tab = tab(&opened, cx);
    let columns = |cx: &mut TestAppContext| {
        let look = look(&opened, tab, cx).visible.unwrap();
        look.cells.columns().to_vec()
    };
    let first = columns(cx);
    assert!(first[0] == 0 && first.len() < 20, "{first:?}");
    opened.click(cell(0, 1), cx);
    opened.press("end", cx);
    let last = columns(cx);
    assert_eq!(last.last(), Some(&39));
    assert!(last[0] > 20, "{last:?}");
}

#[gpui_kit::test]
fn the_workspace_knows_the_cells_that_somebody_chose(cx: &mut TestAppContext) {
    let opened = open_with(given(), STATEMENT, cx);
    let id = run(&opened, cx);
    let tab = tab(&opened, cx);
    assert_eq!(look(&opened, tab, cx).cells, None, "nobody went there");

    opened.click(cell(1, 2), cx);
    let (run_of, cells) = look(&opened, tab, cx).cells.unwrap();
    assert_eq!(run_of, id);
    assert_eq!(
        (cells.rows(), cells.columns()),
        (&[1_u64][..], &[1_usize][..])
    );
    assert_eq!(cells.all_rows, 1);
    opened.press("right", cx);
    let (_, cells) = look(&opened, tab, cx).cells.unwrap();
    assert_eq!(cells.columns(), [2]);

    // The rows of a new run are others.
    opened.press("secondary-enter", cx);
    arrive(&opened, cx);
    assert_eq!(look(&opened, tab, cx).cells, None);
}

#[gpui_kit::test]
fn the_workspace_knows_what_is_selected_in_the_text(cx: &mut TestAppContext) {
    let opened = open_with(given(), STATEMENT, cx);
    let tab = tab(&opened, cx);
    assert_eq!(look(&opened, tab, cx).text, None);
    opened.press("shift-home", cx);
    let (_, range) = look(&opened, tab, cx).text.unwrap();
    assert_eq!((range.start(), range.end()), (0, STATEMENT.len()));
    opened.press("end", cx);
    assert_eq!(look(&opened, tab, cx).text, None);
}
