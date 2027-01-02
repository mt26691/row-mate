//! Plays what no connector of the example finds out: which columns are masked, and what is known about a result.
//!
//! The runtime says each time that it cannot do it. This asks once more and answers itself.

use super::catalog;
use gpui_kit::{App, Entity};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, SystemTime},
};
use tandem_app::desk::Desk;
use tandem_core::{
    Answer, CheckOrder, CodeRef, ColumnRef, Command, CopiedBy, Event, FoundColumns, MaskList,
    MaskReason, MaskedColumn, Masks, Origin, Output, Outputs, RelationRef, ResultCheck, Run, RunId,
    SourceChange, SourceId, StatementClass, StatementFacts, UnknownPart,
};
use tandem_runtime::Schema;

/// With `once`, the columns of a source are found only the first time.
pub fn follow(schemas: Vec<Schema>, once: bool, desk: &Entity<Desk>, cx: &mut App) {
    cx.subscribe(desk, move |desk, _: &Event, cx| {
        let workspace = desk.read(cx).workspace();
        let sources = workspace.sources().map(|source| source.id);
        let lists: Vec<_> = sources
            .filter(|source| {
                let columns = workspace.masked_columns(*source);
                columns.is_some_and(|columns| {
                    columns.error().is_some() && !(once && columns.last().is_some())
                })
            })
            .collect();
        let runs = workspace.tabs().iter().filter_map(|tab| tab.run);
        let runs = runs.filter_map(|run| workspace.run(run));
        let failed = runs.filter(|run| matches!(run.check, ResultCheck::Failed));
        let results: Vec<_> = failed.map(|run| (run.id, facts(run, &schemas))).collect();
        if lists.is_empty() && results.is_empty() {
            return;
        }
        desk.update(cx, |desk, cx| {
            for source in lists {
                find_masked(source, &schemas, desk, cx);
            }
            for (run, facts) in results {
                check(run, facts, desk, cx);
            }
        });
    })
    .detach();
}

fn find_masked(
    source: SourceId,
    schemas: &[Schema],
    desk: &mut Desk,
    cx: &mut gpui_kit::Context<Desk>,
) {
    // Refused for a source that agents do not see, and then there is nothing to find.
    if desk.send(Command::FindMasked { source }, cx).is_err() {
        return;
    }
    let masks = desk.workspace().policy(source).masks.clone();
    let relations = schemas.iter().flat_map(|schema| &schema.relations);
    let tables: Vec<_> = relations.map(|one| one.relation.clone()).collect();
    for number in 1..1_000 {
        let order = CheckOrder {
            number,
            masks: masks.clone(),
        };
        let list = MaskList {
            at: SystemTime::now().into(),
            masked: masked(schemas, &masks),
            tables: tables.clone(),
        };
        let change = SourceChange::MaskedColumns {
            order: number,
            found: Ok(FoundColumns::new(&order, list)),
        };
        if desk
            .hear(Command::SourceChanged { source, change }, cx)
            .is_ok()
        {
            return;
        }
    }
}

/// By the rule for names, and two views whose columns are copies.
fn masked(schemas: &[Schema], masks: &Masks) -> Vec<MaskedColumn> {
    let mut all: BTreeMap<String, MaskedColumn> = BTreeMap::new();
    let mut add = |column: ColumnRef, why: MaskReason| {
        let place = format!("{:?}{}", column.relation.number, column.name);
        let entry = all.entry(place).or_insert_with(|| MaskedColumn {
            column,
            why: Vec::new(),
        });
        entry.why.push(why);
    };
    for relation in schemas.iter().flat_map(|schema| &schema.relations) {
        for column in &relation.columns {
            let column = ColumnRef {
                relation: relation.relation.clone(),
                number: column.number,
                name: column.name.clone(),
            };
            if let Some(why) = masks.reason(&column).filter(|_| !masks.is_shown(&column)) {
                add(column, why);
            }
        }
    }
    let had = column(schemas, "address_book", "reach_at");
    if !masks.is_shown(&had) {
        let until = SystemTime::now() - Duration::from_secs(9 * 24 * 60 * 60);
        let why = MaskReason::HadName {
            name: "phone_2".into(),
            until: Some(until.into()),
        };
        add(had, why);
    }
    for (view, copy, of, how) in [
        ("customer_contact", "mail", "email", CopiedBy::View),
        ("customer_contact", "reach_at", "email", CopiedBy::View),
        ("customer_contact", "reach_at", "phone", CopiedBy::View),
        (
            "customers_by_city",
            "first_contact",
            "email",
            CopiedBy::MaterializedView,
        ),
    ] {
        let (of, copy) = (
            column(schemas, "customers", of),
            column(schemas, view, copy),
        );
        if !masks.is_shown(&of) && !masks.is_shown(&copy) {
            add(copy, MaskReason::Copy { of, how });
        }
    }
    let raw = column(schemas, "webhook_events", "body");
    if !masks.is_shown(&raw) {
        add(raw, MaskReason::NotKnown);
    }
    let mut all: Vec<_> = all.into_values().collect();
    let place = |one: &MaskedColumn| (one.column.relation.name.clone(), one.column.number);
    all.sort_by_key(place);
    all
}

fn column(schemas: &[Schema], table: &str, name: &str) -> ColumnRef {
    let mut relations = schemas.iter().flat_map(|schema| &schema.relations);
    let relation = relations.find(|one| one.relation.name == table);
    let found = relation.and_then(|one| one.columns.iter().find(|column| column.name == name));
    ColumnRef {
        relation: relation.map_or_else(
            || RelationRef {
                number: None,
                schema: None,
                name: table.into(),
            },
            |one| one.relation.clone(),
        ),
        number: found.and_then(|column| column.number),
        name: name.into(),
    }
}

fn check(run: RunId, facts: StatementFacts, desk: &mut Desk, cx: &mut gpui_kit::Context<Desk>) {
    // Refused when nothing may be checked any more.
    if desk.send(Command::CheckResult { run }, cx).is_err() {
        return;
    }
    let order = match desk.workspace().run(run).map(|run| &run.check) {
        Some(ResultCheck::UnderWay(order)) => order.number,
        _ => return,
    };
    let answer = Command::ResultChecked {
        run,
        order,
        facts: Some(Box::new(facts)),
    };
    // Refused if the run has gone in this moment.
    let _ = desk.hear(answer, cx);
}

/// By the words in the statement, as its rows are.
fn facts(run: &Run, schemas: &[Schema]) -> StatementFacts {
    let text = run.text.to_string();
    let of = |name: &str| [Origin::Column(column(schemas, "customers", name))].into();
    let both = ["email", "phone"].map(|name| Origin::Column(column(schemas, "customers", name)));
    let function = UnknownPart::Function(CodeRef {
        number: 90_001,
        signature: "customer_label(bigint)".into(),
    });
    let (outputs, unknown) = match () {
        () if text.contains("customers") => {
            let mut all = vec![Output::Clean; catalog::CUSTOMERS.len()];
            for (at, (name, _)) in catalog::CUSTOMERS.iter().enumerate() {
                all[at] = match *name {
                    "email" | "phone" | "email_domain" => Output::Plain(of(name)),
                    "settings" => Output::Json(of(name)),
                    _ => Output::Clean,
                };
            }
            (all, BTreeSet::new())
        }
        () if text.contains("contacts") => (
            vec![Output::Clean, Output::Made(both.into()), Output::Unknown],
            [function].into(),
        ),
        () if text.contains("orders") => (vec![Output::Clean; 7], BTreeSet::new()),
        () => return StatementFacts::not_known(UnknownPart::Tree),
    };
    StatementFacts {
        class: StatementClass::Read,
        unknown,
        relations: BTreeSet::new(),
        outputs: Outputs::Columns(outputs),
        other_uses: BTreeSet::new(),
        fills: BTreeMap::new(),
        parameters: BTreeMap::new(),
        undo: Answer::Yes,
        side_effects: Default::default(),
        missing_where: Answer::No,
    }
}
