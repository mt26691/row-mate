//! The tree in the sidebar as a person uses it. Each topic has a file below.

mod filter;
mod keys;
mod moving;
mod names;
mod states;
mod system;
mod tables;

use crate::{
    support::{Given, Opened, has_focus, is_on},
    tabs,
};
use gpui_kit::{
    ElementId, Role, TestAppContext,
    component::WindowExt,
    test::{ElementSnapshot, TestQueryExt, TestWindowExt},
};
use std::{sync::Arc, time::Duration};
use tandem_core::{ConnectCause, RelationRef};
use tandem_runtime::{
    CatalogScope, Function, Index, Key, KeyKind, KeyPart, NoAccess, Partition, Partitions,
    Relation, RelationKind, Schema, SchemaInfo, SchemaList, TypeKind, UserType,
};
use tandem_testkit::{Gate, connect_error, database_error, schema_list, script, table};

const SOURCE: (&str, u64) = ("source", 1);
const PUBLIC: &str = "1/public";
const ORDERS: &str = "1/public/table/orders";

/// The catalog is told at most 30 times a second, so nothing is seen at once.
const TOLD: Duration = Duration::from_millis(50);

fn click(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    opened.pass(cx, TOLD);
    opened.click(id, cx);
    opened.pass(cx, TOLD);
}

fn press(opened: &Opened, keys: &[&str], cx: &mut TestAppContext) {
    for key in keys {
        opened.pass(cx, TOLD);
        opened.press(key, cx);
    }
    opened.pass(cx, TOLD);
}

fn says(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    opened.pass(cx, TOLD);
    tabs::says(opened, id, cx)
}

fn there(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    opened.pass(cx, TOLD);
    tabs::there(opened, id, cx)
}

fn double_click(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    opened.pass(cx, TOLD);
    opened.look(cx, |window, cx| window.double_click(id, cx));
    opened.pass(cx, TOLD);
}

fn relations(all: impl IntoIterator<Item = Relation>) -> Vec<Arc<Relation>> {
    all.into_iter().map(Arc::new).collect()
}

fn with_rows(rows: u64, relation: Relation) -> Relation {
    Relation {
        rows: Some(rows),
        ..relation
    }
}

fn of_postgis(name: &str) -> Function {
    Function {
        name: name.into(),
        arguments: "geometry".into(),
        returns: Some("geometry".into()),
        comment: None,
        extension: Some("postgis".into()),
    }
}

fn orders() -> Relation {
    let orders = table(
        "public",
        "orders",
        &[("id", "int8"), ("payment_id", "int8"), ("note", "text")],
    );
    let month = |month: u32| Partition {
        relation: RelationRef {
            number: None,
            schema: Some("public".into()),
            name: format!("orders_2026_{month:02}"),
        },
        bound: format!("FOR VALUES FROM ('2026-{month:02}-01') TO (…)").into(),
        rows: Some(351_200),
        partitions: None,
    };
    Relation {
        keys: vec![
            Key {
                name: "orders_pkey".into(),
                columns: vec!["id".into()],
                kind: KeyKind::Primary,
            },
            Key {
                name: "orders_payment_fk".into(),
                columns: vec!["payment_id".into()],
                kind: KeyKind::Foreign {
                    to: RelationRef {
                        number: None,
                        schema: Some("public".into()),
                        name: "payments".into(),
                    },
                    columns: vec!["id".into()],
                },
            },
        ],
        indexes: vec![Index {
            name: "orders_note".into(),
            parts: vec![KeyPart::Column("note".into())],
            unique: false,
            method: "btree".into(),
            condition: None,
            valid: true,
        }],
        partitions: Some(Partitions {
            by: vec![KeyPart::Column("created_at".into())],
            all: vec![month(1), month(2)],
        }),
        ..with_rows(8_412_345, orders)
    }
}

/// Every kind of thing that a schema can have.
fn public() -> Schema {
    Schema {
        name: "public".into(),
        relations: relations([
            orders(),
            with_rows(640, table("public", "payments", &[("id", "int8")])),
            Relation {
                kind: RelationKind::View,
                ..table("public", "open_orders", &[("id", "int8")])
            },
            Relation {
                extension: Some("postgis".into()),
                ..with_rows(
                    8_500,
                    table("public", "spatial_ref_sys", &[("srid", "int4")]),
                )
            },
        ]),
        functions: Ok(vec![
            Function {
                name: "refund".into(),
                arguments: "order_id bigint, amount numeric".into(),
                returns: Some("void".into()),
                comment: Some("Gives the money back".to_owned().into()),
                extension: None,
            },
            of_postgis("st_area"),
            of_postgis("st_buffer"),
        ]),
        types: Ok(vec![UserType {
            name: "order_state".into(),
            kind: TypeKind::Enum,
            comment: None,
            extension: None,
        }]),
    }
}

fn billing() -> Schema {
    Schema {
        name: "billing".into(),
        relations: relations([table("billing", "invoices", &[("id", "int8")])]),
        functions: Ok(Vec::new()),
        types: Ok(Vec::new()),
    }
}

/// `public`, `billing`, and `audit`, which nobody lets us into.
fn shop() -> Given {
    let given = Given::new().source("orders-dev");
    given
        .connector
        .set_catalog(with_audit(), vec![public(), billing()]);
    given
}

fn with_audit() -> SchemaList {
    let mut list = schema_list(&[public(), billing()]);
    list.schemas.push(SchemaInfo {
        name: "audit".into(),
        is_system: false,
        tables: Some(7),
        comment: None,
        no_access: Some(NoAccess {
            role: "linh_ro".to_owned().into(),
            owner: "dba".to_owned().into(),
            remedy: "GRANT USAGE ON SCHEMA audit TO linh_ro;".to_owned().into(),
        }),
    });
    list
}

fn of(schema: &str) -> CatalogScope {
    CatalogScope::Schema(schema.into())
}

fn arrow(row: &str) -> ElementId {
    ElementId::Name(format!("arrow/{row}").into())
}

/// The source and `public` are unfolded with the mouse.
fn unfold_public(opened: &Opened, cx: &mut TestAppContext) {
    click(opened, arrow("1"), cx);
    click(opened, arrow(PUBLIC), cx);
}

/// What a screen reader says for each row, with its level and whether it is unfolded.
fn rows(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.pass(cx, TOLD);
    drawn(opened, cx)
}

/// The same, without time for anything to happen.
fn drawn(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.look(cx, |window, _| {
        let rows = window.find_all_by_role(Role::TreeItem);
        let line = |row: &ElementSnapshot| {
            let arrow = match row.expanded() {
                None => "",
                Some(true) => "v ",
                Some(false) => "> ",
            };
            format!("{arrow}{}", row.label().unwrap())
        };
        rows.iter().map(line).collect()
    })
}

#[track_caller]
fn assert_on(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    opened.pass(cx, TOLD);
    let is = opened.look(cx, |window, _| {
        let all = window.find_all_by_role(Role::TreeItem);
        let on = all.iter().find(|row| row.selected() == Some(true));
        let on = on.map(|row| row.label().unwrap().to_owned());
        (is_on(window, id.clone()), has_focus(window, "sources"), on)
    });
    assert!(
        is.0,
        "{id:?} is selected, in the focus. (it, focus, selected): {is:?}"
    );
}

/// What a screen reader was told last.
fn told(opened: &Opened, cx: &mut TestAppContext) -> String {
    says(opened, "schema-told", cx).unwrap_or_default()
}

fn copied(cx: &mut TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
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
