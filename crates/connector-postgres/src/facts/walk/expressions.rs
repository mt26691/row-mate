//! What the value of an expression comes from, and what an expression does.

use std::ptr;

use tandem_connector_api::UnknownPart;

use super::{
    ALL_VALUES, EXISTS, Entry, Found, ONE_VALUE, Parameter, SEVERAL_VALUES, Walk, is_nothing, json,
    type_of,
};
use crate::facts::allowed::{JSON, is_setting_allowed};
use crate::facts::marks::{Columns, Mark, Marks, Place, made};
use crate::tree::{Doubt, Kind, Label, Node, Value};

/// How the server writes the kinds of parameters that we meet: one of whoever sends the statement, and one that stands
/// for a value of `SET (a, b) = (SELECT …)`.
const OF_THE_SENDER: &str = "0";
const OF_SEVERAL: &str = "3";

/// Hands a value on and does nothing with it.
fn hands_on(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::TARGETENTRY | Kind::RANGETBLFUNCTION | Kind::RELABELTYPE
    )
}

/// Picks or collects values, and looks into none of them.
fn chooses(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::CASEEXPR
            | Kind::CASEWHEN
            | Kind::COALESCEEXPR
            | Kind::ARRAYEXPR
            | Kind::ROWEXPR
            | Kind::NAMEDARGEXPR
            | Kind::COLLATEEXPR
    )
}

/// Parts of a query that have a place of their own. Anywhere else they would be looked at with the wrong names.
fn is_part_of_a_query(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::QUERY
            | Kind::RANGETBLENTRY
            | Kind::RTEPERMISSIONINFO
            | Kind::RANGETBLREF
            | Kind::FROMEXPR
            | Kind::JOINEXPR
            | Kind::COMMONTABLEEXPR
            | Kind::CTESEARCHCLAUSE
            | Kind::CTECYCLECLAUSE
            | Kind::SETOPERATIONSTMT
            | Kind::ROWMARKCLAUSE
            | Kind::WINDOWCLAUSE
            | Kind::GROUPINGSET
    )
}

/// What the SQL standard has for JSON, instead of functions.
fn is_about_json(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::JSONBEHAVIOR
            | Kind::JSONCONSTRUCTOREXPR
            | Kind::JSONEXPR
            | Kind::JSONFORMAT
            | Kind::JSONISPREDICATE
            | Kind::JSONRETURNING
            | Kind::JSONTABLEPATH
            | Kind::JSONTABLEPATHSCAN
            | Kind::JSONTABLESIBLINGJOIN
            | Kind::JSONVALUEEXPR
    )
}

impl<'a> Walk<'a> {
    pub(super) fn expression(&mut self, value: &'a Value<'a>) -> Found<Marks> {
        match value {
            Value::Node(node) => self.node(node),
            Value::List(values) => self.all(values),
            Value::Word(_) | Value::Bytes(_) => Ok(Marks::new()),
        }
    }

    /// Of a field that can be missing.
    pub(super) fn field(&mut self, node: &'a Node<'a>, label: Label) -> Found<Marks> {
        node.get(label)
            .map_or_else(|| Ok(Marks::new()), |value| self.expression(value))
    }

    /// The hidden ones first, because `SET (a, b) = (SELECT …)` keeps its subquery in one.
    fn all(&mut self, values: &'a [Value<'a>]) -> Found<Marks> {
        let hides = |value: &Value| {
            let word = value.as_node().and_then(|node| node.word(Label::resjunk));
            word == Some("true")
        };
        let (hidden, others): (Vec<_>, Vec<_>) = values.iter().partition(|value| hides(value));
        let mut all = Marks::new();
        for value in hidden.into_iter().chain(others) {
            let marks = self.expression(value)?;
            self.work(marks.len())?;
            all.extend(marks);
        }
        Ok(all)
    }

    pub(super) fn node(&mut self, node: &'a Node<'a>) -> Found<Marks> {
        self.work(1)?;
        let is_known = self.code(node);
        let mut marks = self.deeper(|walk| walk.value(node))?;
        let (kind, of_type) = (node.kind, type_of(node)?);
        self.work(marks.len())?;

        if !hands_on(kind) && !matches!(kind, Kind::VAR | Kind::SUBLINK) {
            self.use_made(&marks);
        }
        if !hands_on(kind) && !chooses(kind) {
            let compares = !matches!(
                kind,
                Kind::VAR | Kind::SUBLINK | Kind::NULLTEST | Kind::FIELDSELECT
            );
            let makes_json = JSON.contains(&of_type) || is_about_json(kind);
            for mark in &marks {
                match mark {
                    Mark::Own(number) if compares => self.unknown_type(*number),
                    Mark::Cast(number) if makes_json => self.unknown_type(*number),
                    _ => {}
                }
            }
        }
        // The value has another type now.
        marks.retain(|mark| match mark {
            Mark::Own(_) => !matches!(kind, Kind::RELABELTYPE | Kind::NULLTEST | Kind::FIELDSELECT),
            Mark::Cast(_) => !matches!(
                kind,
                Kind::COERCEVIAIO | Kind::OPEXPR | Kind::SCALARARRAYOPEXPR
            ),
            _ => true,
        });
        let traits = self.traits_of(of_type);
        marks.extend(traits.is_own.then_some(Mark::Own(of_type)));
        marks.extend(traits.has_own_cast.then_some(Mark::Cast(of_type)));
        if !is_known && !self.counts(node) {
            marks.insert(Mark::Odd);
        }
        if marks.iter().any(|mark| mark.is_json()) {
            self.with_json.insert(ptr::from_ref(node));
        }
        Ok(marks)
    }

    /// Taking the next number of a sequence is not for a read, but the number itself says nothing about anybody.
    fn counts(&self, node: &Node) -> bool {
        node.kind == Kind::NEXTVALUEEXPR
            || self.built_in(node.number(Label::funcid)) == Some("nextval")
    }

    /// Looks at the node alone, and not at what is in it. `false` if something in it is not known.
    pub(super) fn code(&mut self, node: &'a Node<'a>) -> bool {
        let mut is_known = true;
        let mut made = Vec::new();
        for (label, value) in node.fields() {
            match label {
                Label::funcid
                | Label::aggfnoid
                | Label::winfnoid
                | Label::startInRangeFunc
                | Label::endInRangeFunc
                | Label::tsmhandler => match node.number(*label) {
                    0 => {}
                    number => is_known &= self.function(number),
                },
                Label::opno | Label::eqop | Label::sortop | Label::cycle_mark_neop => {
                    match node.number(*label) {
                        0 => {}
                        number => is_known &= self.operator(number),
                    }
                }
                Label::opnos => {
                    for number in node.numbers(*label) {
                        is_known &= self.operator(number);
                    }
                }
                // Making a value of a type runs the code of that type.
                Label::consttype | Label::paramtype | Label::funcresulttype | Label::typid => {
                    made.push(node.number(*label));
                }
                Label::resulttype
                    if !matches!(node.kind, Kind::RELABELTYPE | Kind::FIELDSELECT) =>
                {
                    made.push(node.number(*label));
                }
                Label::funccoltypes => made.extend(node.numbers(*label)),
                // Of XMLTABLE.
                Label::coltypes if node.kind == Kind::TABLEFUNC => {
                    made.extend(node.numbers(*label));
                }
                Label::utilityStmt if !is_nothing(Some(value)) => {
                    self.unknown_syntax("a statement that is no query");
                    is_known = false;
                }
                Label::rowMarks if !is_nothing(Some(value)) => {
                    self.unknown_syntax(LOCK);
                    is_known = false;
                }
                Label::hasForUpdate if node.word(*label) == Some("true") => {
                    self.unknown_syntax(LOCK);
                    is_known = false;
                }
                _ => {}
            }
        }
        for number in made {
            if self.traits_of(number).is_own {
                self.unknown_type(number);
                is_known = false;
            }
        }
        match node.kind {
            Kind::VAR => {
                let number = node.number(Label::vartype);
                if self.traits_of(number).is_strange {
                    self.unknown_type(number);
                    is_known = false;
                }
            }
            Kind::NEXTVALUEEXPR => {
                self.unknown_syntax("the next number of a sequence");
                is_known = false;
            }
            _ => {}
        }
        is_known
    }

    fn value(&mut self, node: &'a Node<'a>) -> Found<Marks> {
        match node.kind {
            Kind::VAR => return self.column(node),
            Kind::PARAM => return self.parameter(node),
            Kind::CONST | Kind::CASETESTEXPR => return Ok(Marks::new()),
            Kind::SUBLINK => return self.subquery(node),
            kind if is_part_of_a_query(kind) => {
                self.unknown_syntax("a part of a query where none belongs");
                return Ok(Marks::from([Mark::Odd]));
            }
            Kind::OPEXPR | Kind::SCALARARRAYOPEXPR => self.comparison(node)?,
            _ => {}
        }
        let mut marks = Marks::new();
        for (_, value) in node.fields() {
            let more = self.expression(value)?;
            self.work(more.len())?;
            marks.extend(more);
        }
        if self.reads_json(node)? && !marks.iter().any(|mark| mark.is_json()) {
            marks.insert(Mark::Json(Place::Text));
        }
        match node.kind {
            // `rank()` shows the order of what it sorts by.
            Kind::WINDOWFUNC => {
                let window = node.need(Label::winref)?;
                let scope = self.scopes.last().ok_or(Doubt::Shape)?;
                marks.extend(scope.windows.get(window).into_iter().flatten());
            }
            Kind::FUNCEXPR
                if self.built_in(node.number(Label::funcid)) == Some("current_setting") =>
            {
                if let Setting::NotKnown(name) = setting(node)? {
                    self.unknown(UnknownPart::Setting(name));
                    marks.insert(Mark::Odd);
                }
            }
            _ => {}
        }
        Ok(match node.kind {
            kind if hands_on(kind) => marks,
            kind if chooses(kind) => made(marks),
            _ => self.out_of_json(node, made(marks))?,
        })
    }

    /// Whether it makes a JSON value out of a column. Nobody knew that the text in it was JSON.
    fn reads_json(&mut self, node: &'a Node<'a>) -> Found<bool> {
        let reads = match node.kind {
            Kind::COERCEVIAIO => self.traits_of(type_of(node)?).has_json,
            Kind::JSONVALUEEXPR => true,
            Kind::JSONCONSTRUCTOREXPR => {
                is_nothing(node.get(Label::func)) && node.list(Label::args).len() == 1
            }
            _ => false,
        };
        if !reads {
            return Ok(false);
        }
        let inside = nodes_in(node);
        self.work(inside.len())?;
        Ok(inside.iter().any(|node| node.kind == Kind::VAR))
    }

    fn parameter(&mut self, node: &'a Node<'a>) -> Found<Marks> {
        match node.word(Label::paramkind) {
            Some(OF_THE_SENDER) if !self.compared.contains(&ptr::from_ref(node)) => {
                self.parameter_of(node)?.is_used_otherwise = true;
            }
            Some(OF_SEVERAL) => {
                let scope = self.scopes.last().ok_or(Doubt::Shape)?;
                let marks = scope.several.get(&node.number(Label::paramid)).cloned();
                return Ok(marks.unwrap_or_else(|| Marks::from([Mark::Odd])));
            }
            _ => {}
        }
        Ok(Marks::new())
    }

    fn parameter_of(&mut self, node: &Node) -> Found<&mut Parameter> {
        let number = node.need(Label::paramid)?;
        let number = number.parse().map_err(|_| Doubt::Shape)?;
        Ok(self.seen.parameters.entry(number).or_default())
    }

    /// Remembers a parameter that is compared directly with one column.
    fn comparison(&mut self, node: &'a Node<'a>) -> Found<()> {
        const BOOL: u32 = 16;
        let [left, right] = node.list(Label::args) else {
            return Ok(());
        };
        if node.kind == Kind::OPEXPR && node.number::<u32>(Label::opresulttype) != BOOL {
            return Ok(());
        }
        for (column, value) in [(left, right), (right, left)] {
            let Some(column) = column.as_node().map(unlabelled) else {
                continue;
            };
            if column.kind != Kind::VAR || JSON.contains(&column.number(Label::vartype)) {
                continue;
            }
            let Some(relation) = self.relation_behind(column) else {
                continue;
            };
            let at = column.number(Label::varattno);
            for value in single_values(value) {
                if value.kind == Kind::PARAM && value.need(Label::paramkind)? == OF_THE_SENDER {
                    self.compared.insert(ptr::from_ref(value));
                    let parameter = self.parameter_of(value)?;
                    parameter.compared_with.insert((relation, at));
                }
            }
        }
        Ok(())
    }

    /// The table that a column is read from, if it is read from one.
    fn relation_behind(&self, column: &Node) -> Option<u32> {
        let (level, at) = self.entry_of(column)?;
        let relation = self.scopes[level].relations[at];
        (relation != 0).then_some(relation)
    }

    /// Which query has the column, and what in its `FROM`.
    fn entry_of(&self, column: &Node) -> Option<(usize, usize)> {
        let up: usize = column.number(Label::varlevelsup);
        let level = self.scopes.len().checked_sub(up.checked_add(1)?)?;
        let at = column.number::<usize>(Label::varno).checked_sub(1)?;
        (at < self.scopes[level].from.len()).then_some((level, at))
    }

    fn column(&mut self, node: &'a Node<'a>) -> Found<Marks> {
        let Some((level, at)) = self.entry_of(node) else {
            self.unknown_syntax("a column from nowhere");
            return Ok(Marks::from([Mark::Odd]));
        };
        if let Entry::Waits(columns) = self.scopes[level].from[at] {
            // A query further out does not see what the queries in it have.
            let inner = self.scopes.split_off(level + 1);
            let columns = self.numbered(columns)?;
            self.scopes.extend(inner);
            self.scopes[level].from[at] = Entry::Known(columns);
        }
        let Entry::Known(columns) = &self.scopes[level].from[at] else {
            return Err(Doubt::Shape);
        };
        match node.number(Label::varattno) {
            0 => {
                let (size, marks) = (columns.size(), made(columns.row()));
                self.work(size)?;
                self.use_made(&marks);
                Ok(marks)
            }
            number => Ok(columns.at(number).clone()),
        }
    }

    /// The values of a list as the columns 1, 2 and so on.
    fn numbered(&mut self, values: &'a [Value<'a>]) -> Found<Columns> {
        let mut columns = Columns::default();
        for (at, value) in (1..).zip(values) {
            columns.known.insert(at, self.expression(value)?);
        }
        Ok(columns)
    }

    fn subquery(&mut self, node: &'a Node<'a>) -> Found<Marks> {
        let columns = self.query(node.node(Label::subselect).ok_or(Doubt::Shape)?)?;
        let tested = self.field(node, Label::testexpr)?;
        let all: Marks = columns.values().flatten().copied().collect();
        match node.need(Label::subLinkType)? {
            SEVERAL_VALUES => {
                let first = node.number::<i64>(Label::subLinkId) << 16;
                let columns = columns.into_iter();
                let columns = columns.map(|(at, marks)| (first | i64::from(at), marks));
                let scope = self.scopes.last_mut().ok_or(Doubt::Shape)?;
                scope.several.extend(columns);
                Ok(Marks::new())
            }
            // Only whether there is a row.
            EXISTS => Ok(Marks::new()),
            ONE_VALUE | ALL_VALUES => Ok(all),
            _ => {
                let mut marks = made(&all | &tested);
                if !self.tests_only_equality(node)? {
                    marks = marks.into_iter().map(json::looked_into).collect();
                }
                self.use_all(&marks);
                self.unknown_types_in(&marks);
                Ok(marks)
            }
        }
    }

    /// `= ANY (…)` does, and `< ANY (…)` does not.
    fn tests_only_equality(&mut self, node: &'a Node<'a>) -> Found<bool> {
        let mut tests = vec![node.node(Label::testexpr).ok_or(Doubt::Shape)?];
        while let Some(test) = tests.pop() {
            self.work(1)?;
            match test.kind {
                Kind::BOOLEXPR => tests.extend(test.nodes(Label::args)),
                Kind::OPEXPR if self.compares_texts(test) => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}

const LOCK: &str = "a lock on rows";

/// Without the nodes that only give a value another type.
fn unlabelled<'n, 'a>(mut node: &'n Node<'a>) -> &'n Node<'a> {
    while node.kind == Kind::RELABELTYPE
        && let Some(inside) = node.node(Label::arg)
    {
        node = inside;
    }
    node
}

/// A value, or the values of an array that the statement writes out.
pub(super) fn single_values<'n, 'a>(value: &'n Value<'a>) -> Vec<&'n Node<'a>> {
    let Some(node) = value.as_node().map(unlabelled) else {
        return Vec::new();
    };
    if node.kind == Kind::ARRAYEXPR {
        let elements = node.list(Label::elements).iter();
        return elements.flat_map(single_values).collect();
    }
    vec![node]
}

/// The node, and every one in it.
pub(super) fn nodes_in<'n, 'a>(node: &'n Node<'a>) -> Vec<&'n Node<'a>> {
    let mut all = vec![node];
    let mut at = 0;
    while let Some(node) = all.get(at).copied() {
        for (_, value) in node.fields() {
            collect(value, &mut all);
        }
        at += 1;
    }
    all
}

/// The nodes in a value, but not those in them.
fn collect<'n, 'a>(value: &'n Value<'a>, all: &mut Vec<&'n Node<'a>>) {
    match value {
        Value::Node(node) => all.push(node),
        Value::List(values) => values.iter().for_each(|value| collect(value, all)),
        Value::Word(_) | Value::Bytes(_) => {}
    }
}

enum Setting {
    /// Anybody may see it.
    Known,
    /// `None` if the name is only known while the statement runs, or cannot be one.
    NotKnown(Option<String>),
}

/// The parameter of the server that `current_setting` names.
fn setting(call: &Node) -> Found<Setting> {
    let name = call.nodes(Label::args).next().ok_or(Doubt::Shape)?;
    let Some(Value::Bytes(bytes)) = name.get(Label::constvalue) else {
        return Ok(Setting::NotKnown(None));
    };
    let name = str::from_utf8(json::text_in(bytes)).unwrap_or_default();
    if is_setting_allowed(name) {
        return Ok(Setting::Known);
    }
    // A statement can have anything there, and what is no name is a value.
    let is_in_name = |byte: u8| byte.is_ascii_alphanumeric() || b"_.$".contains(&byte);
    let is_name = (1..64).contains(&name.len()) && name.bytes().all(is_in_name);
    Ok(Setting::NotKnown(is_name.then(|| name.to_owned())))
}
