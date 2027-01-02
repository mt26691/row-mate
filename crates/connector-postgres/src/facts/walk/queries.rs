//! What a query reads, and where its values go.

use std::collections::{BTreeMap, BTreeSet};
use std::ptr;

use tandem_connector_api::UnknownPart;

use super::expressions::{is_loose, nodes_in};
use super::{Entry, Found, SELECT, Scope, WRITES, Walk, is_hidden, json, type_of, unwrapped};
use crate::facts::allowed::FIRST_OF_USERS;
use crate::facts::marks::{Columns, Mark, Marks, made};
use crate::tree::{Doubt, Kind, Label, Node, Value};

/// The columns of a result, by number.
pub(super) type Results = BTreeMap<i32, Marks>;

/// The entries of a target list whose values are put side by side, by their number there.
#[derive(Default)]
struct Compared {
    /// For equal ones: in groups, `DISTINCT` and the partitions of windows.
    grouped: BTreeSet<u32>,
    /// For an order, which shows more than equality. `DISTINCT ON` is one too, because it shows the first of each group.
    sorted: BTreeSet<u32>,
}

/// The entries that these clauses name.
fn references(clauses: &Node, label: Label) -> impl Iterator<Item = u32> {
    let clauses = clauses.nodes(label);
    clauses.map(|clause| clause.number(Label::tleSortGroupRef))
}

impl<'a> Walk<'a> {
    /// Remembers every use that is not a plain output.
    pub(super) fn query(&mut self, node: &'a Node<'a>) -> Found<Results> {
        self.deeper(|walk| {
            walk.scopes.push(Scope::of(node));
            let results = walk.in_new_scope(node);
            walk.scopes.pop();
            results
        })
    }

    fn in_new_scope(&mut self, node: &'a Node<'a>) -> Found<Results> {
        self.work(1)?;
        self.code(node)?;
        let command = node.need(Label::commandType)?;
        self.seen.writes |= WRITES.contains(&command);
        if command != SELECT && !WRITES.contains(&command) {
            self.seen.is_no_query = true;
            self.unknown_syntax("a statement that is no query");
            return Ok(Results::new());
        }
        self.with(node)?;
        let conflict = node.node(Label::onConflict);
        let excluded = conflict.map_or(0, |conflict| conflict.number(Label::exclRelIndex));
        self.from(node, excluded)?;
        self.policies(node)?;
        if let Some(joins) = node.get(Label::jointree) {
            self.joins(joins)?;
        }
        let compared = self.orders(node)?;
        let united = node.node(Label::setOperations);
        let united = united.map(|united| self.union(united)).transpose()?;

        let mut results = Results::new();
        for entry in in_order(node, Label::targetList)? {
            let marks = self.node(entry)?;
            let number = entry.number(Label::resno);
            // The target list itself only names the first query of a UNION.
            let more = united.as_ref().and_then(|united| united.get(&number));
            let marks: Marks = more.into_iter().flatten().copied().chain(marks).collect();
            let group: u32 = entry.number(Label::ressortgroupref);
            let is_sorted = group != 0 && compared.sorted.contains(&group);
            if is_sorted || group != 0 && compared.grouped.contains(&group) {
                let seen = if is_sorted {
                    json::read(marks.clone())
                } else {
                    json::grouped(marks.clone())
                };
                self.use_all(&seen);
                self.unknown_types_in(&marks);
            }
            if is_hidden(entry)? {
                self.use_all(&marks);
            } else {
                results.insert(number, marks);
            }
        }
        let is_write = command != SELECT;
        let target = node.number::<usize>(Label::resultRelation).checked_sub(1);
        if is_write {
            // `excluded` holds what the INSERT brought.
            let target = target.ok_or(Doubt::Shape)?;
            self.fill(node, target, excluded.checked_sub(1))?;
        }
        for label in [
            Label::havingQual,
            Label::limitOffset,
            Label::limitCount,
            Label::mergeJoinCondition,
            Label::withCheckOptions,
        ] {
            let marks = self.field(node, label)?;
            self.use_all(&marks);
        }
        for part in node.nodes(Label::mergeActionList).chain(conflict) {
            self.work(1)?;
            self.code(part)?;
            for (label, _, value) in part.fields() {
                // What they fill is a copy, see `fill_from`.
                if !matches!(label, Label::targetList | Label::onConflictSet) {
                    let marks = self.expression(value)?;
                    self.use_all(&marks);
                }
            }
        }
        self.columns_of_joins(node)?;
        if !is_write {
            return Ok(results);
        }
        let target = target.ok_or(Doubt::Shape)?;
        for action in node.nodes(Label::mergeActionList) {
            self.fill(action, target, None)?;
        }
        if let Some(conflict) = conflict {
            self.fill_from(conflict, Label::onConflictSet, target, None)?;
        }
        let mut results = Results::new();
        for entry in node.nodes(Label::returningList) {
            if !is_hidden(entry)? {
                results.insert(entry.number(Label::resno), self.node(entry)?);
            }
        }
        Ok(results)
    }

    fn scope(&mut self) -> Found<&mut Scope<'a>> {
        self.scopes.last_mut().ok_or(Doubt::Shape)
    }

    /// `WITH`.
    fn with(&mut self, node: &'a Node<'a>) -> Found<()> {
        let mut names = BTreeSet::new();
        for entry in node.nodes(Label::cteList) {
            self.code(entry)?;
            let name = unwrapped(entry.need(Label::ctename)?);
            if !names.insert(name.clone()) {
                self.unknown_syntax("two names in WITH that look the same");
            }
            let query = entry.node(Label::ctequery).ok_or(Doubt::Shape)?;
            let is_recursive = entry.word(Label::cterecursive) == Some("true");
            self.scope()?.with.insert(name.clone(), Results::new());
            // `SEARCH` and `CYCLE`. The server has put them into the query, and only the values that say "seen" stand here.
            for label in [Label::search_clause, Label::cycle_clause] {
                let Some(clause) = entry.node(label) else {
                    continue;
                };
                self.code(clause)?;
                for label in [Label::cycle_mark_value, Label::cycle_mark_default] {
                    let marks = self.field(clause, label)?;
                    self.use_all(&marks);
                }
            }
            // A recursive one sees what is known so far, until nothing new turns up.
            loop {
                let new = self.query(query)?;
                let known = self.scope()?.with.entry(name.clone()).or_default();
                let mut is_same = true;
                for (at, marks) in new {
                    let is_new = !known.contains_key(&at);
                    let column = known.entry(at).or_default();
                    let before = column.len();
                    column.extend(marks);
                    is_same &= !is_new && column.len() == before;
                }
                if is_same || !is_recursive {
                    break;
                }
            }
        }
        Ok(())
    }

    fn from(&mut self, node: &'a Node<'a>, excluded: usize) -> Found<()> {
        for (at, entry) in (1..).zip(node.nodes(Label::rtable)) {
            let is_relation = entry.need(Label::rtekind)? == RELATION;
            let relation = if is_relation {
                entry.number(Label::relid)
            } else {
                0
            };
            self.scope()?.relations.push(relation);
            let columns = self.source(entry, at == excluded)?;
            self.scope()?.from.push(columns);
        }
        Ok(())
    }

    /// Row-level security belongs to the table, not to the statement.
    fn policies(&mut self, node: &'a Node<'a>) -> Found<()> {
        let was_in_policy = std::mem::replace(&mut self.in_policy, true);
        self.in_view += 1;
        for entry in node.nodes(Label::rtable) {
            self.field(entry, Label::securityQuals)?;
        }
        for rights in node.nodes(Label::rteperminfos) {
            self.code(rights)?;
        }
        self.in_view -= 1;
        self.in_policy = was_in_policy;
        Ok(())
    }

    fn joins(&mut self, value: &'a Value<'a>) -> Found<()> {
        match value {
            Value::List(values) => {
                for value in values {
                    self.joins(value)?;
                }
            }
            Value::Node(node) => match node.kind {
                Kind::FROMEXPR | Kind::JOINEXPR => {
                    self.code(node)?;
                    if let Some(condition) = node.node(Label::quals) {
                        self.pairs(condition, None)?;
                    }
                    let marks = self.field(node, Label::quals)?;
                    self.use_all(&marks);
                    for label in [Label::fromlist, Label::larg, Label::rarg] {
                        if let Some(side) = node.get(label) {
                            self.joins(side)?;
                        }
                    }
                }
                Kind::RANGETBLREF => {
                    self.code(node)?;
                }
                _ => self.unknown_syntax("something in FROM"),
            },
            Value::Word(_) | Value::Bytes(_) => {}
        }
        Ok(())
    }

    /// Looks at everything that puts values side by side.
    fn orders(&mut self, node: &'a Node<'a>) -> Found<Compared> {
        let mut compared = Compared::default();
        compared
            .grouped
            .extend(references(node, Label::groupClause));
        compared.sorted.extend(references(node, Label::sortClause));
        let shows_first = node.word(Label::hasDistinctOn) == Some("true");
        let distinct = if shows_first {
            &mut compared.sorted
        } else {
            &mut compared.grouped
        };
        distinct.extend(references(node, Label::distinctClause));
        for label in [
            Label::groupClause,
            Label::distinctClause,
            Label::sortClause,
            Label::windowClause,
            Label::groupingSets,
        ] {
            for clause in node.nodes(label).flat_map(nodes_in) {
                self.work(1)?;
                self.code(clause)?;
            }
        }
        for window in node.nodes(Label::windowClause) {
            let grouped: BTreeSet<_> = references(window, Label::partitionClause).collect();
            let sorted: BTreeSet<_> = references(window, Label::orderClause).collect();
            let mut all = Marks::new();
            for entry in node.nodes(Label::targetList) {
                self.work(1)?;
                let group: u32 = entry.number(Label::ressortgroupref);
                if group != 0 && sorted.contains(&group) {
                    all.extend(json::read(self.field(entry, Label::expr)?));
                } else if group != 0 && grouped.contains(&group) {
                    // Which rows belong together may be seen, and then no key is left.
                    let marks = json::grouped(self.field(entry, Label::expr)?);
                    all.extend(json::without_json(marks));
                }
            }
            let name = window.need(Label::winref)?;
            self.scope()?.windows.insert(name, made(all));
            compared.grouped.extend(grouped);
            compared.sorted.extend(sorted);
            for label in [Label::startOffset, Label::endOffset] {
                let marks = self.field(window, label)?;
                self.use_all(&marks);
            }
        }
        Ok(compared)
    }

    /// The columns of joins and groups that nobody asked for. Nothing may be in them that we have not seen.
    fn columns_of_joins(&mut self, node: &'a Node<'a>) -> Found<()> {
        for at in 0..node.list(Label::rtable).len() {
            let Some(Entry::Waits(columns)) = self.scope()?.from.get(at) else {
                continue;
            };
            for column in columns.iter().filter_map(Value::as_node) {
                self.work(1)?;
                // Most are columns of a table, and then naming them does nothing.
                if column.kind == Kind::VAR {
                    self.looked_at.insert(ptr::from_ref(column));
                } else {
                    self.node(column)?;
                }
            }
        }
        Ok(())
    }

    fn union(&mut self, node: &'a Node<'a>) -> Found<Results> {
        const UNION: &str = "1";
        self.code(node)?;
        if node.kind == Kind::RANGETBLREF {
            let at = node.number::<usize>(Label::rtindex).checked_sub(1);
            let scope = self.scope()?;
            return match at.and_then(|at| scope.from.get(at)) {
                Some(Entry::Known(columns)) => Ok(columns.known.clone()),
                _ => Err(Doubt::Shape),
            };
        }
        let mut results = Results::new();
        for side in [Label::larg, Label::rarg] {
            let side = node.node(side).ok_or(Doubt::Shape)?;
            for (at, marks) in self.deeper(|walk| walk.union(side))? {
                self.work(marks.len() + 1)?;
                results.entry(at).or_default().extend(marks);
            }
        }
        for clause in node.nodes(Label::groupClauses) {
            self.code(clause)?;
        }
        // Everything but UNION ALL compares.
        if node.need(Label::op)? != UNION || node.need(Label::all)? != "true" {
            let is_loose = is_loose(node);
            for marks in results.values() {
                let seen = if is_loose {
                    json::read(marks.clone())
                } else {
                    json::grouped(marks.clone())
                };
                self.use_all(&seen);
                self.unknown_types_in(marks);
            }
        }
        Ok(results)
    }

    /// The columns of one entry in `FROM`.
    fn source(&mut self, node: &'a Node<'a>, is_excluded: bool) -> Found<Entry<'a>> {
        self.code(node)?;
        let relation = node.number(Label::relid);
        let columns = match node.need(Label::rtekind)? {
            RELATION => self.table(node, relation, is_excluded)?,
            SUBQUERY => self.subselect(node, relation)?,
            JOIN => return Ok(Entry::Waits(node.list(Label::joinaliasvars))),
            GROUP => return Ok(Entry::Waits(node.list(Label::groupexprs))),
            FUNCTION => Columns::all_are(made(self.field(node, Label::functions)?)),
            TABLE_FUNCTION => Columns::all_are(made(self.field(node, Label::tablefunc)?)),
            VALUES => self.values(node)?,
            WITH => self.named_in_with(node)?,
            RESULT => Columns::default(),
            _ => {
                self.unknown_syntax("something in FROM");
                odd()
            }
        };
        Ok(Entry::Known(columns))
    }

    fn table(&mut self, node: &'a Node<'a>, number: u32, is_excluded: bool) -> Found<Columns> {
        let kind = node.word(Label::relkind);
        if kind == Some(VIEW) && node.word(Label::inFromCl) != Some("true") {
            // Up to PostgreSQL 15, an expanded view has two entries for itself, and nothing is read from them.
            return Ok(odd());
        }
        let is_read = kind.is_some_and(|kind| ["r", "p", "m", VIEW, "S"].contains(&kind));
        // What an INSERT found in its way, and `excluded` has the row type of the table.
        if !is_read && !(is_excluded && kind == Some("c")) {
            return Ok(self.unknown_relation(number));
        }
        // It computes something, so it uses what it reads.
        self.field(node, Label::tablesample)?;
        self.relation(number)
    }

    /// A subquery, or a view that the server has put in the place of its name.
    fn subselect(&mut self, node: &'a Node<'a>, relation: u32) -> Found<Columns> {
        let query = node.node(Label::subquery).ok_or(Doubt::Shape)?;
        let view = match relation {
            0 => hidden_view(query),
            view => Some(view),
        };
        let Some(view) = view else {
            return Ok(Columns::known(self.query(query)?));
        };
        let own = self.relation(view)?;
        if view < FIRST_OF_USERS {
            // Judged by our list, and not by what is in it.
            let inside = nodes_in(query);
            self.work(inside.len())?;
            self.looked_at.extend(inside.into_iter().map(ptr::from_ref));
            return Ok(own);
        }
        self.in_view += 1;
        let shown = self.query(query)?;
        self.in_view -= 1;
        // What the view computes is not for the statement to decide, so it counts as the value itself.
        let mut columns = own;
        for (at, marks) in shown {
            let marks = marks.into_iter().map(|mark| match mark {
                Mark::Made(source) => Mark::Plain(source),
                mark => mark,
            });
            columns.known.entry(at).or_default().extend(marks);
        }
        Ok(columns)
    }

    fn values(&mut self, node: &'a Node<'a>) -> Found<Columns> {
        let mut columns = Columns::default();
        let mut length = None;
        for row in node.list(Label::values_lists) {
            let Value::List(row) = row else {
                return Err(Doubt::Shape);
            };
            if *length.get_or_insert(row.len()) != row.len() {
                return Err(Doubt::Shape);
            }
            for (at, value) in (1..).zip(row) {
                let marks = self.expression(value)?;
                columns.known.entry(at).or_default().extend(marks);
            }
        }
        Ok(columns)
    }

    fn named_in_with(&mut self, node: &'a Node<'a>) -> Found<Columns> {
        let up: usize = node.number(Label::ctelevelsup);
        let level = up
            .checked_add(1)
            .and_then(|up| self.scopes.len().checked_sub(up));
        let name = unwrapped(node.need(Label::ctename)?);
        let known = level.and_then(|level| self.scopes[level].with.get(&name));
        let Some(known) = known.cloned() else {
            self.unknown_syntax("a name that is in no WITH");
            return Ok(odd());
        };
        let columns = Columns::known(known);
        self.work(columns.size())?;
        Ok(columns)
    }

    fn relation(&mut self, number: u32) -> Found<Columns> {
        self.seen.relations.insert(number);
        let objects = self.objects;
        match objects.relations.get(&number) {
            Some(relation) if relation.is_known => {
                self.work(relation.columns.len())?;
                if relation.has_own_code {
                    self.unknown(UnknownPart::Relation(relation.named.clone()));
                }
                Ok(objects.columns(number, relation))
            }
            _ => Ok(self.unknown_relation(number)),
        }
    }

    fn unknown_relation(&mut self, number: u32) -> Columns {
        self.seen.relations.insert(number);
        if let Some(relation) = self.objects.relations.get(&number) {
            self.unknown(UnknownPart::Relation(relation.named.clone()));
        } else {
            self.missing.relations.insert(number);
        }
        odd()
    }

    fn fill(&mut self, node: &'a Node<'a>, target: usize, excluded: Option<usize>) -> Found<()> {
        self.fill_from(node, Label::targetList, target, excluded)
    }

    /// What a write puts into which column, and into the columns that are generated from it. `RETURNING` then shows it
    /// under that name.
    fn fill_from(
        &mut self,
        node: &'a Node<'a>,
        list: Label,
        target: usize,
        excluded: Option<usize>,
    ) -> Found<()> {
        let relations = &self.scope()?.relations;
        let relation = *relations.get(target).ok_or(Doubt::Shape)?;
        let objects = self.objects;
        for entry in in_order(node, list)? {
            let marks = self.field(entry, Label::expr)?;
            if is_hidden(entry)? {
                continue;
            }
            let marks = json::leaves(marks, type_of(entry)?);
            let marks: Marks = marks
                .into_iter()
                .filter(|mark| !matches!(mark, Mark::Own(_) | Mark::Cast(_) | Mark::Guess))
                .collect();
            if marks.is_empty() {
                continue;
            }
            let number: i32 = entry.number(Label::resno);
            let generated = objects.relations.get(&relation).into_iter();
            let generated = generated.flat_map(|relation| &relation.generated);
            let generated = generated.filter(|(_, from)| *from == number);
            let columns = std::iter::once(number).chain(generated.map(|(to, _)| *to));
            for column in columns {
                // A JSON column has its own masked keys.
                let copied = marks.iter().filter(|mark| !matches!(mark, Mark::Json(_)));
                let mut copied = copied.copied().peekable();
                if copied.peek().is_some() {
                    let filled = self.seen.fills.entry((relation, column)).or_default();
                    filled.extend(copied);
                }
                for at in [Some(target), excluded].into_iter().flatten() {
                    self.arrives(at, column, &marks)?;
                }
            }
        }
        Ok(())
    }

    /// In the row that the statement shows, the column has the masked value itself.
    fn arrives(&mut self, at: usize, column: i32, marks: &Marks) -> Found<()> {
        let Some(Entry::Known(columns)) = self.scope()?.from.get_mut(at) else {
            return Err(Doubt::Shape);
        };
        let rest = columns.rest.clone();
        let known = columns.known.entry(column).or_insert(rest);
        known.extend(marks.iter().map(|mark| match mark {
            Mark::Made(source) => Mark::Plain(*source),
            mark => *mark,
        }));
        Ok(())
    }
}

/// How the server writes the kinds of entries in `FROM`. In Python and in the server's source they are numbers as well.
pub(super) const RELATION: &str = "0";
const SUBQUERY: &str = "1";
const JOIN: &str = "2";
const FUNCTION: &str = "3";
const TABLE_FUNCTION: &str = "4";
const VALUES: &str = "5";
const WITH: &str = "6";
const RESULT: &str = "8";
const GROUP: &str = "9";

const VIEW: &str = "v";

/// Columns that nobody can follow.
fn odd() -> Columns {
    Columns::all_are(Marks::from([Mark::Odd]))
}

/// A target list, and the hidden entries first: `SET (a, b) = (SELECT …)` keeps its subquery in one.
fn in_order<'a>(node: &'a Node<'a>, list: Label) -> Found<Vec<&'a Node<'a>>> {
    let (mut hidden, mut others) = (Vec::new(), Vec::new());
    for entry in node.nodes(list) {
        if is_hidden(entry)? {
            hidden.push(entry);
        } else {
            others.push(entry);
        }
    }
    hidden.append(&mut others);
    Ok(hidden)
}

/// Up to PostgreSQL 15 nothing at a subquery says that it was a view. But its first entry is the view itself, and only
/// the server makes one that is not in `FROM`: what a statement calls `old` is.
fn hidden_view(query: &Node) -> Option<u32> {
    let first = query.nodes(Label::rtable).next()?;
    let is_view = first.word(Label::rtekind) == Some(RELATION)
        && first.word(Label::relkind) == Some(VIEW)
        && first.word(Label::inFromCl) != Some("true");
    is_view.then(|| first.number(Label::relid))
}
