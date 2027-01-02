//! Statements made of the cases of the proof, by putting parts of one into another.

use pg_query::protobuf::node::Node as Kind;
use pg_query::protobuf::{Node, SelectStmt, WindowDef};
use pg_query::{DeparseOptions, NodeRef, ParserOptions};

use super::grammar::Dice;
use crate::language::on_the_thread_of_the_parser;

struct Statement {
    tree: Node,
    tables: Vec<String>,
    parts: Vec<Node>,
}

pub(super) struct Cases(Vec<Statement>);

impl Cases {
    pub fn of(texts: Vec<String>) -> Self {
        let statements = on_the_thread_of_the_parser(move || {
            texts
                .iter()
                .filter_map(|text| Statement::of(text))
                .collect()
        });
        Self(statements.unwrap())
    }

    /// Puts up to three parts of others into a statement. `None` if what comes out cannot be written as a text.
    pub fn statement(&self, seed: u64) -> Option<String> {
        let mut dice = Dice::new(seed);
        let into = dice.one(&self.0);
        let mut tree = into.tree.clone();
        // Most names of columns mean something only where the same table is.
        let same: Vec<_> = self
            .0
            .iter()
            .filter(|other| other.tables.iter().any(|table| into.tables.contains(table)))
            .collect();
        for _ in 0..=dice.below(3) {
            let from = if same.is_empty() || dice.below(5) == 0 {
                dice.one(&self.0)
            } else {
                dice.one(&same)
            };
            if from.parts.is_empty() {
                continue;
            }
            let part = dice.one(&from.parts).clone();
            let mut places = 0;
            each(&mut tree, &mut |_| places += 1);
            if places == 0 {
                return None;
            }
            let (place, mut at) = (dice.below(places), 0);
            let mut part = Some(part);
            each(&mut tree, &mut |node| {
                if at == place
                    && let Some(part) = part.take()
                {
                    *node = part;
                }
                at += 1;
            });
        }
        on_the_thread_of_the_parser(move || {
            let text = tree.node?.deparse(DeparseOptions::default()).ok()?;
            // What it writes does not always mean anything.
            pg_query::parse(&text, ParserOptions::DEFAULT)
                .is_ok()
                .then_some(text)
        })
        .flatten()
    }
}

impl Statement {
    fn of(text: &str) -> Option<Self> {
        let parsed = pg_query::parse(text, ParserOptions::DEFAULT).ok()?;
        let mut statements = parsed.protobuf.stmts.clone();
        let mut tree = *statements.pop()?.stmt?;
        if !statements.is_empty() || !matches!(tree.node, Some(Kind::SelectStmt(_))) {
            return None;
        }
        let tables = parsed.protobuf.nodes().into_iter();
        let tables = tables.filter_map(|(node, ..)| match node {
            NodeRef::RangeVar(table) => Some(table.relname.clone()),
            _ => None,
        });
        let tables = tables.collect();
        let mut parts = Vec::new();
        each(&mut tree, &mut |node| parts.push(node.clone()));
        Some(Self {
            tree,
            tables,
            parts,
        })
    }
}

/// Visits every place where a value can stand, the outer ones first.
fn each(node: &mut Node, visit: &mut impl FnMut(&mut Node)) {
    let Some(kind) = &mut node.node else { return };
    match kind {
        Kind::SelectStmt(query) => query_of(query, visit),
        Kind::ResTarget(column) => value(&mut column.val, visit),
        Kind::SortBy(by) => value(&mut by.node, visit),
        Kind::WindowDef(window) => window_of(window, visit),
        Kind::GroupingSet(set) => values(&mut set.content, visit),
        Kind::CommonTableExpr(with) => inside(&mut with.ctequery, visit),
        Kind::RangeSubselect(from) => inside(&mut from.subquery, visit),
        Kind::RangeFunction(from) => {
            for function in &mut from.functions {
                // Each is a list of a call and its columns.
                if let Some(Kind::List(list)) = &mut function.node
                    && let Some(call) = list.items.first_mut()
                {
                    each(call, visit);
                }
            }
        }
        Kind::JoinExpr(join) => {
            inside(&mut join.larg, visit);
            inside(&mut join.rarg, visit);
            value(&mut join.quals, visit);
        }
        Kind::List(list) => values(&mut list.items, visit),
        Kind::AExpr(operator) => {
            value(&mut operator.lexpr, visit);
            // The right side of `IN` is a list.
            match &mut operator.rexpr {
                Some(right) if matches!(right.node, Some(Kind::List(_))) => each(right, visit),
                right => value(right, visit),
            }
        }
        Kind::BoolExpr(all) => values(&mut all.args, visit),
        Kind::SubLink(link) => {
            value(&mut link.testexpr, visit);
            inside(&mut link.subselect, visit);
        }
        Kind::FuncCall(call) => {
            values(&mut call.args, visit);
            all(&mut call.agg_order, visit);
            value(&mut call.agg_filter, visit);
            if let Some(over) = &mut call.over {
                window_of(over, visit);
            }
        }
        Kind::CaseExpr(case) => {
            value(&mut case.arg, visit);
            all(&mut case.args, visit);
            value(&mut case.defresult, visit);
        }
        Kind::CaseWhen(when) => {
            value(&mut when.expr, visit);
            value(&mut when.result, visit);
        }
        Kind::CoalesceExpr(several) => values(&mut several.args, visit),
        Kind::MinMaxExpr(several) => values(&mut several.args, visit),
        Kind::TypeCast(cast) => value(&mut cast.arg, visit),
        Kind::AArrayExpr(array) => values(&mut array.elements, visit),
        Kind::RowExpr(row) => values(&mut row.args, visit),
        Kind::NullTest(test) => value(&mut test.arg, visit),
        Kind::BooleanTest(test) => value(&mut test.arg, visit),
        Kind::AIndirection(part) => value(&mut part.arg, visit),
        Kind::CollateClause(collate) => value(&mut collate.arg, visit),
        _ => {}
    }
}

fn query_of(query: &mut SelectStmt, visit: &mut impl FnMut(&mut Node)) {
    if let Some(with) = &mut query.with_clause {
        all(&mut with.ctes, visit);
    }
    for side in [&mut query.larg, &mut query.rarg].into_iter().flatten() {
        query_of(side, visit);
    }
    all(&mut query.target_list, visit);
    all(&mut query.from_clause, visit);
    value(&mut query.where_clause, visit);
    values(&mut query.group_clause, visit);
    value(&mut query.having_clause, visit);
    all(&mut query.window_clause, visit);
    all(&mut query.values_lists, visit);
    all(&mut query.sort_clause, visit);
    // `DISTINCT` without `ON` has one that is empty.
    values(&mut query.distinct_clause, visit);
}

fn window_of(window: &mut WindowDef, visit: &mut impl FnMut(&mut Node)) {
    values(&mut window.partition_clause, visit);
    all(&mut window.order_clause, visit);
}

fn value(place: &mut Option<Box<Node>>, visit: &mut impl FnMut(&mut Node)) {
    if let Some(node) = place {
        values(std::slice::from_mut(node.as_mut()), visit);
    }
}

fn values(places: &mut [Node], visit: &mut impl FnMut(&mut Node)) {
    for node in places {
        let is_value = !matches!(
            node.node,
            None | Some(Kind::GroupingSet(_) | Kind::SelectStmt(_))
        );
        if is_value {
            visit(node);
        }
        each(node, visit);
    }
}

fn inside(place: &mut Option<Box<Node>>, visit: &mut impl FnMut(&mut Node)) {
    if let Some(node) = place {
        each(node, visit);
    }
}

fn all(places: &mut [Node], visit: &mut impl FnMut(&mut Node)) {
    for node in places {
        each(node, visit);
    }
}
