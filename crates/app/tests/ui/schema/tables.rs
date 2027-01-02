//! A table opens in a tab. Its name can be copied, and a row has its menu.

use super::*;
use crate::tabs::text_of;
use gpui_kit::{
    ClipboardItem, Keystroke, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput,
    test::ClickOptions,
};
use tandem_core::RunTarget;

fn texts(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.desk.read_with(cx, |desk, _| {
        let tabs = desk.workspace().tabs().iter();
        tabs.map(|tab| tab.text.to_string()).collect()
    })
}

fn in_public() -> (Given, &'static str) {
    (shop(), "SELECT * FROM public.orders;")
}

#[gpui_kit::test]
fn enter_opens_a_table_and_runs_it_and_then_its_tab_comes_forward(cx: &mut TestAppContext) {
    let (given, text) = in_public();
    let opened = given.open(cx);
    press(&opened, &["ctrl-1", "right", "right", "right", "right"], cx);
    assert_on(&opened, ORDERS, cx);
    press(&opened, &["enter"], cx);
    assert_eq!(texts(&opened, cx), [text]);
    assert_eq!(opened.connector.statements(), [text.trim_end_matches(';')]);
    opened.look(cx, |window, cx| {
        assert!(window.has_focused_input(cx), "the person is in the tab");
    });

    press(&opened, &["ctrl-1"], cx);
    assert_on(&opened, ORDERS, cx);
    press(&opened, &["down", "enter"], cx);
    assert_eq!(texts(&opened, cx).len(), 2);
    press(&opened, &["ctrl-1", "up", "enter"], cx);
    assert_eq!(texts(&opened, cx).len(), 2, "no second one");
    assert_eq!(
        opened.connector.statements().len(),
        2,
        "nor does it run again"
    );
    opened.desk.read_with(cx, |desk, _| {
        let workspace = desk.workspace();
        assert_eq!(workspace.layout().left, Some(workspace.tabs()[0].id));
    });
}

#[gpui_kit::test]
fn a_double_click_opens_a_view_and_a_partition(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, arrow("1/public/views"), cx);
    double_click(&opened, "1/public/table/open_orders", cx);
    click(&opened, arrow(ORDERS), cx);
    click(&opened, arrow("1/public/table/orders/partitions"), cx);
    double_click(
        &opened,
        "1/public/table/orders/partition/public/orders_2026_02",
        cx,
    );
    assert_eq!(
        texts(&opened, cx),
        [
            "SELECT * FROM public.open_orders;",
            "SELECT * FROM public.orders_2026_02;"
        ]
    );
    assert_eq!(opened.connector.statements().len(), 2);
}

/// A table that somebody makes moves all below it, and the mouse stays where it is.
#[gpui_kit::test]
fn a_double_click_opens_only_what_its_first_click_chose(cx: &mut TestAppContext) {
    const TABLES: [&str; 2] = ["order_notes", "payments"];
    let with = |names: &[&str]| {
        let tables = names.iter().map(|name| table("public", name, &[]));
        Schema {
            relations: relations(tables),
            ..Schema::new("public")
        }
    };
    let given = Given::new().source("orders-dev");
    let is = |schema: Schema| {
        let list = schema_list(std::slice::from_ref(&schema));
        given.connector.set_catalog(list, vec![schema]);
    };
    is(with(&TABLES));
    let connector = given.connector.clone();
    let opened = given.open(cx);
    unfold_public(&opened, cx);
    let row = |name: &str| ElementId::Name(format!("1/public/table/{name}").into());
    let on_payments = opened.look(cx, |window, _| {
        window.find(row("payments")).bounds().center()
    });
    let click = |count: usize, cx: &mut TestAppContext| {
        opened.look(cx, |window, cx| {
            let down = MouseDownEvent {
                position: on_payments,
                click_count: count,
                ..MouseDownEvent::default()
            };
            let up = MouseUpEvent {
                position: on_payments,
                click_count: count,
                ..MouseUpEvent::default()
            };
            window.dispatch_event(PlatformInput::MouseDown(down), cx);
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
        });
    };
    click(1, cx);
    assert_on(&opened, "1/public/table/payments", cx);
    let more = with(&["a_new_one", TABLES[0], TABLES[1]]);
    connector.set_catalog(schema_list(std::slice::from_ref(&more)), vec![more]);
    opened.look(cx, |_, cx| {
        let desk = opened.desk.read(cx);
        let source = desk.workspace().sources().next().unwrap().clone();
        desk.runtime().catalogs().read_all_again(&source);
    });
    opened.pass(cx, TOLD);
    assert_on(&opened, "1/public/table/payments", cx);

    click(2, cx);
    assert_eq!(texts(&opened, cx), [""; 0], "nobody has chosen that one");
    assert_on(&opened, "1/public/table/order_notes", cx);
    click(1, cx);
    click(2, cx);
    assert_eq!(texts(&opened, cx), ["SELECT * FROM public.order_notes;"]);
}

/// The person saw `orders` there, and it has gone before the next picture.
#[gpui_kit::test]
fn a_click_means_the_row_that_was_seen(cx: &mut TestAppContext) {
    let opened = shop().source("billing-dev").open(cx);
    unfold_public(&opened, cx);
    opened.look(cx, |window, cx| {
        let position = window.find(ORDERS).bounds().center();
        let fold = Keystroke::parse("left").unwrap();
        window.dispatch_keystroke(fold, cx);
        let (down, up) = (MouseDownEvent::default(), MouseUpEvent::default());
        let (down, up) = (
            MouseDownEvent {
                position,
                click_count: 1,
                ..down
            },
            MouseUpEvent {
                position,
                click_count: 1,
                ..up
            },
        );
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    });
    assert!(!there(&opened, ORDERS, cx));
    assert_on(&opened, PUBLIC, cx);
    assert_eq!(texts(&opened, cx), [""; 0]);
}

/// What the person has written there is not taken away, and nothing is written over it.
#[gpui_kit::test]
fn a_tab_that_was_changed_stays_and_a_new_one_opens(cx: &mut TestAppContext) {
    let (given, text) = in_public();
    let opened = given.open(cx);
    unfold_public(&opened, cx);
    double_click(&opened, ORDERS, cx);
    opened.look(cx, |window, cx| window.input(" ", cx));
    press(&opened, &["ctrl-1", "enter"], cx);
    let tabs = texts(&opened, cx);
    assert_eq!(tabs.len(), 2);
    assert_ne!(tabs[0], text);
    assert_eq!(tabs[1], text);
}

#[gpui_kit::test]
fn an_unchanged_tab_that_lost_its_rows_runs_again(cx: &mut TestAppContext) {
    let (given, text) = in_public();
    let opened = given.tab(1, "", text).tab(1, "other", "SELECT 1").open(cx);
    assert!(opened.connector.statements().is_empty());
    unfold_public(&opened, cx);
    double_click(&opened, ORDERS, cx);
    assert_eq!(texts(&opened, cx).len(), 2);
    assert_eq!(opened.connector.statements(), [text.trim_end_matches(';')]);
}

/// The names are equal, and the databases are not.
#[gpui_kit::test]
fn the_same_table_of_another_source_has_its_own_tab(cx: &mut TestAppContext) {
    let (given, text) = in_public();
    let opened = given.source("billing-dev").open(cx);
    unfold_public(&opened, cx);
    double_click(&opened, ORDERS, cx);
    click(&opened, arrow("1"), cx);
    click(&opened, arrow("2"), cx);
    click(&opened, arrow("2/public"), cx);
    double_click(&opened, "2/public/table/orders", cx);
    assert_eq!(texts(&opened, cx), [text, text]);
    assert_eq!(text_of(&opened, 1, cx), text);
}

#[gpui_kit::test]
fn the_limit_of_rows_is_the_usual_one(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    double_click(&opened, ORDERS, cx);
    opened.desk.read_with(cx, |desk, _| {
        let workspace = desk.workspace();
        let run = workspace.run(workspace.tabs()[0].run.unwrap()).unwrap();
        assert_eq!(run.limits, tandem_core::RunLimits::default());
        let _ = RunTarget::All;
    });
}

#[gpui_kit::test]
fn the_name_is_copied_with_its_schema(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, ORDERS, cx);
    press(&opened, &["ctrl-c"], cx);
    assert_eq!(copied(cx).as_deref(), Some("public.orders"));
    assert_eq!(told(&opened, cx), "The name is copied");
    click(&opened, "1/public/extension/postgis", cx);
    press(&opened, &["ctrl-c"], cx);
    assert_eq!(copied(cx).as_deref(), Some("postgis"));

    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("before".into())));
    click(&opened, "1/public/views", cx);
    press(&opened, &["ctrl-c"], cx);
    assert_eq!(
        copied(cx).as_deref(),
        Some("before"),
        "our own word is no name"
    );
}

/// The names of the entries in the open menu.
fn menu(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.look(cx, |window, _| {
        let items = window.find_all_by_role(Role::MenuItem);
        items
            .iter()
            .map(|item| item.label().unwrap().to_owned())
            .collect()
    })
}

fn choose(opened: &Opened, entry: &str, cx: &mut TestAppContext) {
    tabs::choose(opened, entry, cx);
    opened.pass(cx, TOLD);
}

#[gpui_kit::test]
fn the_menu_opens_by_key_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, ORDERS, cx);
    press(&opened, &["shift-f10"], cx);
    let entries = [
        "Open its rows",
        "Copy its name",
        "Read public again, just now",
    ];
    assert_eq!(menu(&opened, cx), entries);
    press(&opened, &["escape"], cx);
    assert!(menu(&opened, cx).is_empty());
    assert_on(&opened, ORDERS, cx);

    press(&opened, &["shift-f10", "down", "down", "enter"], cx);
    assert_eq!(copied(cx).as_deref(), Some("public.orders"));
    assert_on(&opened, ORDERS, cx);

    press(&opened, &["shift-f10"], cx);
    choose(&opened, "Open its rows", cx);
    assert_eq!(opened.connector.statements().len(), 1);
    opened.look(cx, |window, cx| assert!(window.has_focused_input(cx)));
}

#[gpui_kit::test]
fn the_right_button_opens_the_menu_of_the_row_below_it(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    click(&opened, "1/public/table/payments", cx);
    opened.look(cx, |window, cx| {
        let right = ClickOptions::new().with_button(MouseButton::Right);
        window.click_with_options(PUBLIC, right, cx);
    });
    assert_eq!(
        menu(&opened, cx),
        ["Copy its name", "Read public again, just now"]
    );
    choose(&opened, "Read public again, just now", cx);
    assert_eq!(
        opened.connector.catalogs(),
        [CatalogScope::Schemas, of("public"), of("public")]
    );
    assert_on(&opened, PUBLIC, cx);
    assert_eq!(told(&opened, cx), "public, 2 tables");
}

/// What the tooltip says of this row after the mouse has stood there.
fn tip(opened: &Opened, row: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    let row = row.into();
    opened.look(cx, |window, cx| window.hover("editor-run", cx));
    opened.pass(cx, Duration::from_secs(1));
    assert_eq!(says(opened, "schema-tip", cx), None);
    opened.look(cx, |window, cx| window.hover(row, cx));
    opened.pass(cx, Duration::from_secs(1));
    says(opened, "schema-tip", cx)
}

#[gpui_kit::test]
fn a_tooltip_says_only_what_the_row_does_not(cx: &mut TestAppContext) {
    const LONG: &str = "payment_attempts_of_the_partner_before_2019";
    let given = Given::new().source("orders-dev");
    let noted = Relation {
        comment: Some("One row for each refund".to_owned().into()),
        ..table("public", "refunds", &[])
    };
    let public = Schema {
        name: "public".into(),
        relations: relations([
            table("public", "don", &[("id", "int8")]),
            table("public", LONG, &[]),
            with_rows(640, table("public", "payments", &[])),
            noted,
        ]),
        functions: Ok(Vec::new()),
        types: Ok(Vec::new()),
    };
    let list = schema_list(&[public.clone(), billing()]);
    given.connector.set_catalog(list, vec![public, billing()]);
    let opened = given.tab(1, "orders", "SELECT 1").open(cx);
    assert_eq!(tip(&opened, SOURCE, cx), None, "it was never read");

    unfold_public(&opened, cx);
    click(&opened, arrow("1/public/table/don"), cx);
    let mut tip = |row: &'static str| tip(&opened, row, cx);
    assert_eq!(tip("1/public/table/don"), None);
    assert_eq!(tip("1/public/table/don/column/id"), None);
    assert_eq!(
        tip("1/public/table/refunds").as_deref(),
        Some("One row for each refund")
    );
    assert_eq!(
        tip("1/public/table/payments").as_deref(),
        Some("payments, table, about 640 rows"),
        "what the number counts"
    );
    assert_eq!(tip(PUBLIC).as_deref(), Some("public, schema, 4 tables"));
    let all = "payment_attempts_of_the_partner_before_2019, table";
    assert_eq!(
        tip("1/public/table/payment_attempts_of_the_partner_before_2019").as_deref(),
        Some(all)
    );
}

/// The message stands where the tooltip would.
#[gpui_kit::test]
fn a_tooltip_does_not_lie_over_the_message_of_its_row(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev");
    let mut list = schema_list(&[public(), billing()]);
    list.schemas[1].comment = Some("What partners owe".to_owned().into());
    given.connector.set_catalog(list, vec![public(), billing()]);
    let opened = given.tab(1, "orders", "SELECT 1").open(cx);
    click(&opened, arrow("1"), cx);
    assert_eq!(
        tip(&opened, "1/billing", cx).as_deref(),
        Some("billing, schema, 1 table. What partners owe")
    );

    let error = connect_error(ConnectCause::ClosedPort);
    opened.connector.lose_connections();
    opened.connector.on_connect(script().fail(error));
    click(&opened, arrow("1/billing"), cx);
    let last = rows(&opened, cx).pop().unwrap();
    assert!(last.starts_with("billing could not be read"), "{last}");
    assert_eq!(tip(&opened, "1/billing", cx), None);
}

#[gpui_kit::test]
fn words_of_ours_have_no_tooltip(cx: &mut TestAppContext) {
    let (given, never) = (shop(), Gate::new());
    let reads = given.connector.clone();
    reads.on_catalog(CatalogScope::Schemas, script().hold(&never));
    let opened = given.tab(1, "orders", "SELECT 1").open(cx);
    click(&opened, arrow("1"), cx);
    assert_eq!(rows(&opened, cx)[1], "Reading the schemas…");
    assert_eq!(tip(&opened, "1/…", cx), None);
}

/// Most people press the button before the tooltip has come.
#[gpui_kit::test]
fn a_tooltip_does_not_lie_over_the_menu(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    for row in [ElementId::from(PUBLIC), SOURCE.into()] {
        opened.look(cx, |window, cx| window.hover(row.clone(), cx));
        opened.look(cx, |window, cx| {
            let right = ClickOptions::new().with_button(MouseButton::Right);
            window.click_with_options(row.clone(), right, cx);
        });
        opened.pass(cx, Duration::from_secs(1));
        assert!(!menu(&opened, cx).is_empty(), "{row}");
        assert_eq!(says(&opened, "schema-tip", cx), None, "{row}");
        press(&opened, &["escape"], cx);
    }
}

/// Nobody can open what is closed for him, and reading it again helps only after somebody has done something.
#[gpui_kit::test]
fn a_menu_offers_only_what_can_be_done(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    click(&opened, arrow("1"), cx);
    for (row, entries) in [
        ("1/billing", vec!["Copy its name", "Read billing"]),
        ("1/audit", vec!["Copy its name"]),
    ] {
        click(&opened, row, cx);
        press(&opened, &["shift-f10"], cx);
        assert_eq!(menu(&opened, cx), entries, "{row}");
        press(&opened, &["escape"], cx);
    }
    press(&opened, &["home", "shift-f10"], cx);
    assert_eq!(
        menu(&opened, cx),
        [
            "New tab here",
            "Read the schema again, just now",
            "Edit…",
            "Copy…",
            "Group…",
            "Close idle sessions",
            "Remove…"
        ],
        "what `sidebar` has for a source"
    );
}
