//! Follows every value through the tree of a statement, from the columns it is read from to where it ends up.
//!
//! This is `knowledge/proof/statement_tree.py` once more, and the two are compared with each other. Whatever is changed
//! here is changed there as well, with a case that shows why.

mod expressions;
mod json;
mod queries;
mod stored;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ptr;

use tandem_connector_api::UnknownPart;

use self::expressions::nodes_in;
use super::marks::{Columns, Mark, Marks, Source};
use super::objects::{Missing, Objects, code_ref};
use crate::tree::{Doubt, Kind, Label, NOTHING, Node, Value};

/// More than the reader lets through, because a column of a join can lead to another join.
const DEPTH: usize = 400;

/// How many steps a walk may take: nodes that it looks at, and marks that it carries on.
///
/// Of 14 shapes, the slowest that stays below took 0.25 s in a release build on a busy machine, with the reading of its
/// tree. What the walk finds took 36 MB at 250,000 steps.
pub(super) const WORK: usize = 400_000;

type Found<T> = Result<T, Doubt>;

/// What a statement does, still with the numbers of the server.
#[derive(Debug, Default)]
pub(super) struct Seen {
    pub unknown: BTreeSet<UnknownPart>,
    pub relations: BTreeSet<u32>,
    /// What is masked and used for more than being shown.
    pub uses: BTreeSet<Source>,
    /// `None` if nothing says which of its queries gives the result.
    pub outputs: Option<Vec<Marks>>,
    /// It is neither a query nor a change of rows.
    pub is_no_query: bool,
    pub writes: bool,
    /// By relation and column.
    pub fills: BTreeMap<(u32, i32), Marks>,
    pub parameters: BTreeMap<u32, Parameter>,
}

#[derive(Debug, Default)]
pub(super) struct Parameter {
    /// Relation and column.
    pub compared_with: BTreeSet<(u32, i32)>,
    pub is_used_otherwise: bool,
}

/// Looks at all queries of a statement. If something is missing, the rest means nothing. `given` has the values of `$1`,
/// `$2` and so on, and nothing for one that nobody has told us.
pub(super) fn walk(
    queries: &[Node],
    given: &[Option<String>],
    objects: &Objects,
) -> Found<(Seen, Missing)> {
    let mut walk = Walk {
        objects,
        given,
        seen: Seen::default(),
        missing: Missing::default(),
        scopes: Vec::new(),
        in_policy: false,
        in_view: 0,
        compared: HashSet::new(),
        paired: HashSet::new(),
        looked_at: HashSet::new(),
        stands: None,
        subquery: None,
        depth: 0,
        work: 0,
    };
    for query in queries {
        walk.statement(query)?;
    }
    // Names are the only nodes that nobody has to look at.
    let mut nodes = queries.iter().flat_map(nodes_in);
    let is_open = |node: &Node| node.kind != Kind::ALIAS && !walk.has_looked_at(node);
    if walk.seen.unknown.is_empty() && nodes.any(is_open) {
        walk.unknown_syntax("something that nobody has looked at");
    }
    Ok((walk.seen, walk.missing))
}

/// Something in `FROM`.
#[derive(Clone)]
enum Entry<'a> {
    Known(Columns),
    /// The columns of a join and of a grouping name others, which can come later. So they wait until somebody asks.
    Waits(&'a [Value<'a>]),
}

/// One query while it is looked at, with what the queries inside of it can name.
struct Scope<'a> {
    query: &'a Node<'a>,
    from: Vec<Entry<'a>>,
    /// The number of the relation, or 0, for each of `from`.
    relations: Vec<u32>,
    with: HashMap<String, BTreeMap<i32, Marks>>,
    /// What decides the order of each window.
    windows: HashMap<&'a str, Marks>,
    /// The values of `SET (a, b) = (SELECT …)`.
    several: HashMap<i64, Marks>,
}

impl<'a> Scope<'a> {
    fn of(query: &'a Node<'a>) -> Self {
        Self {
            query,
            from: Vec::new(),
            relations: Vec::new(),
            with: HashMap::new(),
            windows: HashMap::new(),
            several: HashMap::new(),
        }
    }
}

struct Walk<'a> {
    objects: &'a Objects,
    given: &'a [Option<String>],
    seen: Seen,
    missing: Missing,
    /// The innermost comes last.
    scopes: Vec<Scope<'a>>,
    in_policy: bool,
    /// Above zero, conditions belong to a view or a policy, and whoever sends the statement cannot change them.
    in_view: usize,
    /// The parameters that were compared with a column where they stand.
    compared: HashSet<*const Node<'a>>,
    /// The comparisons that only ask whether two stored texts are the same.
    paired: HashSet<*const Node<'a>>,
    /// Every node that was looked at.
    looked_at: HashSet<*const Node<'a>>,
    /// What a `CASETESTEXPR` stands for: the value behind `CASE`, the element of an array, or the JSON value of a function.
    stands: Option<Marks>,
    /// The columns of the subquery that is compared with something.
    subquery: Option<queries::Results>,
    depth: usize,
    work: usize,
}

impl<'a> Walk<'a> {
    fn work(&mut self, steps: usize) -> Found<()> {
        self.work += steps;
        if self.work > WORK {
            return Err(Doubt::TooMuch);
        }
        Ok(())
    }

    fn deeper<T>(&mut self, look: impl FnOnce(&mut Self) -> Found<T>) -> Found<T> {
        if self.depth == DEPTH {
            return Err(Doubt::TooDeep);
        }
        self.depth += 1;
        let found = look(self);
        self.depth -= 1;
        found
    }

    fn unknown(&mut self, part: UnknownPart) {
        self.seen.unknown.insert(part);
    }

    fn has_looked_at(&self, node: &Node<'a>) -> bool {
        self.looked_at.contains(&ptr::from_ref(node))
    }

    /// In our own words, never in those of the statement.
    fn unknown_syntax(&mut self, what: &str) {
        self.unknown(UnknownPart::Syntax(what.to_owned()));
    }

    fn unknown_type(&mut self, number: u32) {
        let part = UnknownPart::Type(self.objects.type_ref(number));
        self.unknown(part);
    }

    /// Something masked is used for more than being shown.
    fn use_all(&mut self, marks: &Marks) {
        if self.in_view == 0 {
            let used = marks.iter().filter_map(|mark| match mark {
                Mark::Part(_) => None,
                mark => mark.source(),
            });
            self.seen.uses.extend(used);
        }
    }

    /// The same for what was computed. That is a use even if nobody looks at the result: it can fail, or return no row.
    fn use_made(&mut self, marks: &Marks) {
        let made = marks.iter().filter(|mark| matches!(mark, Mark::Made(_)));
        self.use_all(&made.copied().collect());
    }

    /// Every type of the user's own among them is used for more than being shown.
    fn unknown_types_in(&mut self, marks: &Marks) {
        for mark in marks {
            if let Mark::Own(number) = mark {
                self.unknown_type(*number);
            }
        }
    }

    /// Whether calling it is fine.
    fn function(&mut self, number: u32) -> bool {
        if self.is_function_fine(number) {
            return true;
        }
        let known = self.objects.functions.get(&number);
        let part = code_ref(number, known.map(|known| known.signature.clone()));
        self.unknown(UnknownPart::Function(part));
        false
    }

    /// The same for what stands behind an operator.
    fn operator(&mut self, number: u32) -> bool {
        let Some(known) = self.objects.operators.get(&number) else {
            self.missing.operators.insert(number);
            return false;
        };
        if self.is_function_fine(known.function) {
            return true;
        }
        let part = code_ref(number, Some(known.signature.clone()));
        self.unknown(UnknownPart::Operator(part));
        false
    }

    fn is_function_fine(&mut self, number: u32) -> bool {
        let Some(known) = self.objects.functions.get(&number) else {
            self.missing.functions.insert(number);
            return false;
        };
        known.is_known || self.in_policy && known.is_steady
    }

    /// The name of a function that PostgreSQL brings along.
    fn built_in(&self, number: u32) -> Option<&'a str> {
        if number >= super::allowed::FIRST_OF_USERS {
            return None;
        }
        let known = self.objects.functions.get(&number)?;
        Some(&known.name)
    }

    fn traits_of(&mut self, number: u32) -> super::objects::Traits {
        if number != 0 && number != SOME_ARRAY && !self.objects.types.contains_key(&number) {
            self.missing.types.insert(number);
        }
        self.objects.traits_of(number)
    }

    /// The query that gives the result says what the columns show.
    fn statement(&mut self, query: &'a Node<'a>) -> Found<()> {
        let outputs = self.query(query)?;
        if query.need(Label::canSetTag)? != "true" {
            return Ok(());
        }
        if self.seen.outputs.is_some() {
            return Err(Doubt::Shape);
        }
        let list = if query.need(Label::commandType)? == SELECT {
            Label::targetList
        } else {
            Label::returningList
        };
        let mut types = HashMap::new();
        for entry in query.nodes(list) {
            types.insert(entry.number::<i32>(Label::resno), type_of(entry)?);
        }
        let mut all = Vec::new();
        for (at, marks) in (1..).zip(outputs) {
            // Otherwise nobody knows which column of the result is which.
            if at != marks.0 {
                return Err(Doubt::Shape);
            }
            let of_type = types.get(&at).copied().unwrap_or_default();
            let mut marks = json::leaves(marks.1, of_type);
            marks.remove(&Mark::Guess);
            if marks.contains(&Mark::Odd) {
                self.unknown(UnknownPart::Column);
            }
            all.push(marks);
        }
        self.seen.outputs = Some(all);
        Ok(())
    }
}

/// How the server writes the kinds of queries.
const SELECT: &str = "1";
const WRITES: [&str; 4] = ["2", "3", "4", "5"];

/// An array of something. Python says -1.
const SOME_ARRAY: u32 = u32::MAX;

/// The type of the value of an expression, and 0 if nobody says it.
fn type_of(node: &Node) -> Found<u32> {
    const BOOL: u32 = 16;
    const INT4: u32 = 23;
    const TYPE: [Label; 16] = [
        Label::vartype,
        Label::consttype,
        Label::paramtype,
        Label::funcresulttype,
        Label::opresulttype,
        Label::resulttype,
        Label::aggtype,
        Label::wintype,
        Label::casetype,
        Label::coalescetype,
        Label::minmaxtype,
        Label::array_typeid,
        Label::row_typeid,
        Label::refrestype,
        Label::typeId,
        Label::typid,
    ];
    match node.kind {
        Kind::TARGETENTRY => {
            return match node.get(Label::expr) {
                Some(Value::Node(node)) => type_of(node),
                _ => Ok(0),
            };
        }
        Kind::SUBLINK => match node.need(Label::subLinkType)? {
            ONE_VALUE => {
                let query = node.node(Label::subselect).ok_or(Doubt::Shape)?;
                for entry in query.nodes(Label::targetList) {
                    if !is_hidden(entry)? {
                        return type_of(entry);
                    }
                }
                return Ok(0);
            }
            ALL_VALUES => return Ok(SOME_ARRAY),
            SEVERAL_VALUES => return Ok(0),
            _ => return Ok(BOOL),
        },
        Kind::BOOLEXPR
        | Kind::NULLTEST
        | Kind::BOOLEANTEST
        | Kind::DISTINCTEXPR
        | Kind::SCALARARRAYOPEXPR
        | Kind::ROWCOMPAREEXPR
        | Kind::JSONISPREDICATE => return Ok(BOOL),
        Kind::GROUPINGFUNC => return Ok(INT4),
        Kind::SQLVALUEFUNCTION => return Ok(node.number(Label::r#type)),
        Kind::JSONCONSTRUCTOREXPR | Kind::JSONEXPR => {
            return type_of(node.node(Label::returning).ok_or(Doubt::Shape)?);
        }
        _ => {}
    }
    let mut labels = TYPE.into_iter();
    let label = labels.find(|label| node.get(*label).is_some());
    Ok(label.map_or(0, |label| node.number(label)))
}

/// The kinds of subqueries in an expression: `EXISTS`, `(SELECT …)`, `SET (a, b) = (SELECT …)` and `ARRAY(SELECT …)`.
/// The others compare.
const EXISTS: &str = "0";
const ONE_VALUE: &str = "4";
const SEVERAL_VALUES: &str = "5";
const ALL_VALUES: &str = "6";

/// How the server writes the kinds of parameters that we meet: one of whoever sends the statement, a column of the
/// subquery that is compared with something, and a value of `SET (a, b) = (SELECT …)`.
const OF_THE_SENDER: &str = "0";
const OF_SUBQUERY: &str = "2";
const OF_SEVERAL: &str = "3";

/// Whether the server needs this column for itself and does not show it.
fn is_hidden(entry: &Node) -> Found<bool> {
    Ok(entry.need(Label::resjunk)? == "true")
}

/// The same name, whichever way the server has wrapped its line: that also happens inside of a name.
fn unwrapped(name: &str) -> String {
    name.replace("\\\n", "\\ ").replace("\\\t", "\\ ")
}

fn is_nothing(value: Option<&Value>) -> bool {
    matches!(value, None | Some(Value::Word(NOTHING)))
}
