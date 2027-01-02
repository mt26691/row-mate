//! Statements that nobody has thought of. Every function and operator that the server itself calls immutable can be in
//! them, with arguments of its own types, and so can every form of a query that compares, groups or sorts.

use crate::facts::tests::{PostgresSession, ask};

/// The same numbers every time, for the same seed.
pub(super) struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % end
    }

    pub fn one<'t, T>(&mut self, all: &'t [T]) -> &'t T {
        &all[self.below(all.len())]
    }

    /// Once in so many times.
    fn in_one_of(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Type {
    Bool,
    Int,
    Text,
    Json,
    Jsonb,
    Texts,
    Jsonbs,
}

/// What a column of a query can be. `json` is not among them, because nothing groups or sorts by it.
const TYPES: [Type; 8] = [
    Type::Bool,
    Type::Int,
    Type::Int,
    Type::Text,
    Type::Text,
    Type::Jsonb,
    Type::Texts,
    Type::Jsonbs,
];

impl Type {
    fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Text => "text",
            Self::Json => "json",
            Self::Jsonb => "jsonb",
            Self::Texts => "text[]",
            Self::Jsonbs => "jsonb[]",
        }
    }
}

/// What a function takes or gives back: one of our types, and how it gets there.
#[derive(Clone, Copy)]
enum Slot {
    Is(Type),
    /// Another type of the server that has the value of one of ours.
    As(Type, &'static str),
    Any,
    AnyArray,
}

fn slot(name: &str) -> Option<Slot> {
    Some(match name {
        "boolean" => Slot::Is(Type::Bool),
        "integer" => Slot::Is(Type::Int),
        "text" => Slot::Is(Type::Text),
        "json" => Slot::Is(Type::Json),
        "jsonb" => Slot::Is(Type::Jsonb),
        "text[]" => Slot::Is(Type::Texts),
        "jsonb[]" => Slot::Is(Type::Jsonbs),
        "bigint" => Slot::As(Type::Int, "bigint"),
        "smallint" => Slot::As(Type::Int, "smallint"),
        "numeric" => Slot::As(Type::Int, "numeric"),
        "double precision" => Slot::As(Type::Int, "float8"),
        "name" => Slot::As(Type::Text, "name"),
        "\"char\"" => Slot::As(Type::Text, "\"char\""),
        "character" => Slot::As(Type::Text, "bpchar"),
        "character varying" => Slot::As(Type::Text, "varchar"),
        "bytea" => Slot::As(Type::Text, "bytea"),
        "jsonpath" => Slot::As(Type::Text, "jsonpath"),
        "tsvector" => Slot::As(Type::Text, "tsvector"),
        "xml" => Slot::As(Type::Text, "xml"),
        "\"any\"" | "anyelement" | "anynonarray" | "anycompatible" | "anycompatiblenonarray" => {
            Slot::Any
        }
        "anyarray" | "anycompatiblearray" => Slot::AnyArray,
        _ => return None,
    })
}

struct Call {
    name: String,
    takes: Vec<Slot>,
    gives: Slot,
    is_operator: bool,
}

/// A statement under way. Each source has a name of its own.
struct Scope {
    columns: Vec<(String, Type)>,
}

pub(super) struct Grammar {
    functions: Vec<Call>,
    aggregates: Vec<Call>,
    windows: Vec<Call>,
    /// The texts of JSON values as they stand in the first of the twins, and some that lie between them.
    guesses: Vec<String>,
}

const TABLES: [(&str, &[(&str, Type)]); 13] = [
    (
        "orders",
        &[
            ("id::int", Type::Int),
            ("meta", Type::Jsonb),
            ("meta", Type::Jsonb),
            ("status::text", Type::Text),
            ("tags", Type::Texts),
        ],
    ),
    (
        "customers",
        &[
            ("id::int", Type::Int),
            ("name", Type::Text),
            ("city", Type::Text),
            ("email", Type::Text),
        ],
    ),
    (
        "users",
        &[
            ("id", Type::Int),
            ("profile", Type::Jsonb),
            ("phone", Type::Text),
        ],
    ),
    (
        "hook",
        &[
            ("id", Type::Int),
            ("payload_text::jsonb", Type::Jsonb),
            ("payload_text::json", Type::Json),
            ("payload_text::json", Type::Json),
        ],
    ),
    (
        "jt",
        &[("id", Type::Int), ("j", Type::Json), ("arr", Type::Jsonbs)],
    ),
    (
        "jg",
        &[
            ("id", Type::Int),
            ("meta", Type::Jsonb),
            ("who", Type::Text),
            ("src", Type::Text),
            ("contact", Type::Text),
        ],
    ),
    (
        "v_json",
        &[
            ("id::int", Type::Int),
            ("who", Type::Jsonb),
            ("whot", Type::Text),
        ],
    ),
    (
        "mv_part",
        &[
            ("id::int", Type::Int),
            ("u", Type::Text),
            ("src", Type::Text),
        ],
    ),
    (
        "events",
        &[
            ("id::int", Type::Int),
            ("kind", Type::Text),
            ("payload", Type::Jsonb),
        ],
    ),
    ("jds", &[("id", Type::Int), ("d::jsonb", Type::Jsonb)]),
    (
        "v_orders",
        &[
            ("id::int", Type::Int),
            ("name", Type::Text),
            ("contact", Type::Text),
        ],
    ),
    (
        "mine",
        &[("id", Type::Int), ("j", Type::Jsonb), ("t", Type::Text)],
    ),
    (ACTIVITY, &[("application_name", Type::Text)]),
];

/// What another session says of itself, see `VISITOR` of the rows. Nobody else calls itself that.
const ACTIVITY: &str =
    "(SELECT DISTINCT application_name FROM pg_stat_activity WHERE application_name LIKE '{%')";

/// Stands in a statement that compares two stored texts.
pub(super) const PAIR: &str = "/* pair */";

/// Without quotes, and written out.
const PLAIN_KEYS: [&str; 10] = [
    "user", "user", "user", "raw", "raw", "src", "ref", "x", "email", "name",
];

const KEYS: [&str; 15] = [
    "'src'",
    "'src'",
    "'user'",
    "'user'",
    "'n'",
    "'ref'",
    "'raw'",
    "'items'",
    "'email'",
    "'phone'",
    "'e' || 'mail'",
    "lower('EMAIL')",
    "'name'",
    "'kind'",
    "'x'",
];

const PATHS: [&str; 8] = [
    "$.user",
    "$.user.email",
    "$.items[*].by",
    "$.**.email",
    "$.src",
    "$.keyvalue().key",
    "$ ? (@.user.email starts with \"v\")",
    "$.src ? (@ == \"web\")",
];

impl Grammar {
    pub async fn of(first: &PostgresSession) -> Self {
        const CALLS: &str = "
            SELECT p.prokind, p.proname, array_to_string(p.proargtypes::regtype[], '|'), p.prorettype::regtype, ''
            FROM pg_proc p
            WHERE p.pronamespace = 'pg_catalog'::regnamespace AND p.prokind <> 'p'
                AND (p.provolatile = 'i' OR p.proname ~ 'json|^concat|^format|^array_to_string|^quote_')
                AND p.provariadic = 0 AND p.pronargs > 0 AND NOT p.proretset
                AND NOT EXISTS (SELECT FROM pg_aggregate a WHERE a.aggfnoid = p.oid AND a.aggkind <> 'n')
            UNION ALL
            SELECT 'o', o.oprname, concat_ws('|', nullif(o.oprleft, 0)::regtype, o.oprright::regtype), o.oprresult::regtype, ''
            FROM pg_operator o JOIN pg_proc p ON p.oid = o.oprcode
            WHERE o.oprnamespace = 'pg_catalog'::regnamespace AND p.provolatile = 'i'
            ORDER BY 1, 2, 3";
        const GUESSES: &str = "
            SELECT g FROM (
                SELECT unnest(ARRAY[(meta->'user')::text, meta::text, (meta - 'src' - 'user')::text, meta->>'raw',
                    meta->>'email', meta->>'phone', (meta->'login')::text, (meta->'items')::text,
                    meta #>> '{items,0,by}']) FROM orders
                UNION ALL SELECT unnest(ARRAY[payload_text, payload_text::jsonb::text, payload_text::json->>'user'])
                    FROM hook
                UNION ALL SELECT unnest(ARRAY[j->>'user', j::text]) FROM jt
                UNION ALL SELECT u FROM (VALUES ('{\"email\": \"m\"}'), ('{\"email\": \"vip\"}'), ('{\"phone\": 1}'),
                    ('web'), ('app'), ('none'), ('m'), ('email'), ('email'), ('user'), ('{}'), ('{\"src\": \"web\"}'), ('1')) x(u)) x(g)
            WHERE g IS NOT NULL ORDER BY g";
        let mut grammar = Self {
            functions: Vec::new(),
            aggregates: Vec::new(),
            windows: Vec::new(),
            guesses: ask(first, GUESSES).await,
        };
        for call in ask(first, CALLS).await.chunks(5) {
            let takes: Option<Vec<_>> = call[2].split('|').map(slot).collect();
            let (Some(takes), Some(gives)) = (takes, slot(&call[3])) else {
                continue;
            };
            let list = match call[0].as_str() {
                "a" => &mut grammar.aggregates,
                "w" => &mut grammar.windows,
                _ => &mut grammar.functions,
            };
            list.push(Call {
                name: call[1].clone(),
                takes,
                gives,
                is_operator: call[0] == "o",
            });
        }
        grammar
    }

    pub fn statement(&self, seed: u64) -> String {
        let dice = Dice::new(seed);
        let mut writer = Writer {
            grammar: self,
            dice,
            names: 0,
            mixes: false,
        };
        if writer.dice.in_one_of(8) {
            return writer.matched();
        }
        writer.mixes = writer.dice.in_one_of(4);
        // Most faults show in something small, and the more there is, the sooner something in it asks.
        let columns = *writer.dice.one(&[1, 1, 1, 2, 3]);
        let types: Vec<_> = (0..columns).map(|_| *writer.dice.one(&TYPES)).collect();
        let depth = *writer.dice.one(&[1, 1, 1, 2, 2, 3]);
        writer.query(&types, depth)
    }
}

struct Writer<'g> {
    grammar: &'g Grammar,
    dice: Dice,
    names: usize,
    /// The next source has rows of a table with guesses between them. Whatever compares or sorts them says where the
    /// guesses stand.
    mixes: bool,
}

impl Writer<'_> {
    fn name(&mut self) -> String {
        self.names += 1;
        format!("t{}", self.names)
    }

    /// Mostly a short one, because those are equal to something more often.
    fn guess(&mut self) -> &str {
        let all = &self.grammar.guesses;
        let mut guess = self.dice.one(all);
        while guess.len() > 45 && !self.dice.in_one_of(8) {
            guess = self.dice.one(all);
        }
        guess
    }

    /// One that is a JSON object.
    fn object(&mut self) -> String {
        loop {
            let guess = self.guess();
            if guess.starts_with('{') {
                return guess.to_owned();
            }
        }
    }

    /// Such an object inside of a value of another type. The server keeps no brackets of it that could give it away, or
    /// the word is not even in the text: quotes that open and close inside of it are gone once it is a row.
    fn wrapped(&mut self) -> String {
        let object = self.object().replace('\\', "\\\\");
        let (in_row, in_array) = (object.replace('"', "\"\""), object.replace('"', "\\\""));
        match self.dice.below(5) {
            0 => format!("('(1,\"{in_row}\")'::cj).data"),
            1 => format!("('{{\"{in_array}\"}}'::jdom[])[1]::jsonb"),
            2 => format!("('(7,,,,,\"{in_row}\",,)'::orders).meta"),
            3 => {
                let split = in_row.replace("email", "e\"mail\"");
                let split = split.replace("phone", "ph\"one\"");
                format!("('(1,\"{split}\")'::text::cj).data")
            }
            _ => {
                let in_both = in_row.replace('\\', "\\\\").replace('"', "\\\"");
                format!("(('{{\"(1,\\\"{in_both}\\\")\"}}'::cj[])[1]).data")
            }
        }
    }

    /// A query with columns of these types.
    fn query(&mut self, types: &[Type], depth: usize) -> String {
        if depth > 0 && self.dice.in_one_of(6) {
            let how = *self.dice.one(&[
                "UNION",
                "UNION ALL",
                "INTERSECT",
                "EXCEPT",
                "EXCEPT ALL",
                "INTERSECT ALL",
            ]);
            let left = self.query(types, depth - 1);
            let right = if self.dice.in_one_of(2) {
                let values: Vec<_> = types.iter().map(|ty| self.constant(*ty)).collect();
                format!("SELECT {}", values.join(", "))
            } else {
                self.query(types, depth - 1)
            };
            let (left, right) = if self.dice.in_one_of(3) {
                (right, left)
            } else {
                (left, right)
            };
            return format!("({left}) {how} ({right})");
        }
        let (from, scope) = self.from(depth);
        let condition = if self.dice.in_one_of(8) {
            format!(" WHERE {}", self.pair(&scope))
        } else if self.dice.in_one_of(4) {
            format!(" WHERE {}", self.value(Type::Bool, depth, &scope))
        } else {
            String::new()
        };
        match self.dice.below(8) {
            0 | 1 => self.grouped(types, depth, &from, &condition, &scope),
            2 => {
                let columns: Vec<_> = types
                    .iter()
                    .map(|ty| self.aggregate(*ty, depth, &scope))
                    .collect();
                format!("SELECT {} FROM {from}{condition}", columns.join(", "))
            }
            3 => {
                let columns: Vec<_> = types
                    .iter()
                    .map(|ty| self.window(*ty, depth, &scope))
                    .collect();
                format!("SELECT {} FROM {from}{condition}", columns.join(", "))
            }
            form => {
                let columns: Vec<_> = types
                    .iter()
                    .map(|ty| self.value(*ty, depth, &scope))
                    .collect();
                let (columns, order) = match form {
                    4 => (format!("DISTINCT {}", columns.join(", ")), String::new()),
                    5 if self.dice.in_one_of(2) => {
                        let by = self.some(depth.min(1), &scope);
                        (
                            format!("DISTINCT ON ({by}) {}", columns.join(", ")),
                            format!(" ORDER BY {by}, 1"),
                        )
                    }
                    5 => (
                        columns.join(", "),
                        format!(" ORDER BY {} LIMIT 2", self.some(depth.min(1), &scope)),
                    ),
                    _ => (columns.join(", "), String::new()),
                };
                format!("SELECT {columns} FROM {from}{condition}{order}")
            }
        }
    }

    fn grouped(
        &mut self,
        types: &[Type],
        depth: usize,
        from: &str,
        condition: &str,
        scope: &Scope,
    ) -> String {
        let by = *self.dice.one(types);
        let mut key = self.value(by, depth, scope);
        if !key.contains('.') {
            // The server takes a constant for the number of a column.
            key = format!(
                "CASE WHEN {} THEN {key} END",
                self.value(Type::Bool, 0, scope)
            );
        }
        let columns: Vec<_> = types
            .iter()
            .map(|ty| {
                if *ty == by && !self.dice.in_one_of(4) {
                    key.clone()
                } else {
                    self.aggregate(*ty, depth, scope)
                }
            })
            .collect();
        let having = if self.dice.in_one_of(4) {
            format!(" HAVING {}", self.aggregate(Type::Bool, depth, scope))
        } else {
            String::new()
        };
        format!(
            "SELECT {} FROM {from}{condition} GROUP BY {key}{having}",
            columns.join(", ")
        )
    }

    fn from(&mut self, depth: usize) -> (String, Scope) {
        let (mut from, mut scope) = self.source(depth);
        if self.dice.in_one_of(6) {
            let name = self.name();
            let (call, ty) = match self.dice.below(6) {
                0 => ("jsonb_array_elements", Type::Jsonb),
                1 => ("jsonb_array_elements_text", Type::Text),
                2 => ("jsonb_object_keys", Type::Text),
                3 => ("jsonb_path_query", Type::Jsonb),
                4 => ("unnest", Type::Text),
                _ => ("unnest", Type::Jsonb),
            };
            let of = match (call, ty) {
                ("unnest", Type::Text) => Type::Texts,
                ("unnest", _) => Type::Jsonbs,
                _ => Type::Jsonb,
            };
            let value = self.value(of, depth.min(1), &scope);
            let path = if call == "jsonb_path_query" {
                ", '$.*'"
            } else {
                ""
            };
            from = format!("{from} CROSS JOIN LATERAL {call}({value}{path}) {name}(c1)");
            scope.columns.push((format!("{name}.c1"), ty));
        }
        if depth > 0 && self.dice.in_one_of(4) {
            let (other, more) = self.source(depth - 1);
            let first = scope.columns.len();
            scope.columns.extend(more.columns);
            let on = match self.dice.below(4) {
                0 => self.pair(&scope),
                1 | 2 if first < scope.columns.len() => self.value(Type::Bool, 1, &scope),
                _ => "true".into(),
            };
            let how = *self.dice.one(&["JOIN", "LEFT JOIN", "JOIN"]);
            from = format!("{from} {how} {other} ON {on}");
        }
        (from, scope)
    }

    fn mixture(&mut self) -> (String, Scope) {
        let (from, inner) = self.source(0);
        let types: Vec<_> = (0..=self.dice.below(2))
            .map(|_| *self.dice.one(&[Type::Text, Type::Jsonb]))
            .collect();
        let values: Vec<_> = types.iter().map(|ty| self.simple(*ty, &inner)).collect();
        let mut text = format!("SELECT 'row', {} FROM {from}", values.join(", "));
        for at in 0..=self.dice.below(2) {
            let values: Vec<_> = types.iter().map(|ty| self.constant(*ty)).collect();
            text += &format!(" UNION ALL SELECT 'guess {at}', {}", values.join(", "));
        }
        let name = self.name();
        let names: Vec<_> = (0..types.len()).map(|at| format!("c{at}")).collect();
        let columns = names.iter().zip(&types);
        let columns = columns.map(|(column, ty)| (format!("{name}.{column}"), *ty));
        let mut scope = Scope {
            columns: columns.collect(),
        };
        scope.columns.push((format!("{name}.what"), Type::Text));
        (
            format!("({text}) {name}(what, {})", names.join(", ")),
            scope,
        )
    }

    fn source(&mut self, depth: usize) -> (String, Scope) {
        if std::mem::take(&mut self.mixes) {
            return self.mixture();
        }
        let name = self.name();
        let is_table = depth == 0 || !self.dice.in_one_of(2);
        if is_table {
            let (table, columns) = if self.dice.in_one_of(3) {
                TABLES[0]
            } else {
                *self.dice.one(&TABLES)
            };
            let columns = columns
                .iter()
                .map(|(column, ty)| (format!("{name}.{column}"), *ty));
            return (
                format!("{table} {name}"),
                Scope {
                    columns: columns.collect(),
                },
            );
        }
        let types: Vec<_> = (0..=self.dice.below(3))
            .map(|_| *self.dice.one(&TYPES))
            .collect();
        let columns: Vec<_> = (1..=types.len()).map(|at| format!("c{at}")).collect();
        let scope = Scope {
            columns: columns
                .iter()
                .zip(&types)
                .map(|(column, ty)| (format!("{name}.{column}"), *ty))
                .collect(),
        };
        let columns = columns.join(", ");
        let constants = |writer: &mut Self| {
            let values: Vec<_> = types.iter().map(|ty| writer.constant(*ty)).collect();
            values.join(", ")
        };
        let text = match self.dice.below(6) {
            0 => format!("(VALUES ({}), ({}))", constants(self), constants(self)),
            1 => {
                let inner = self.query(&types, depth - 1);
                let inside = self.name();
                format!("(WITH {inside} AS ({inner}) SELECT * FROM {inside})")
            }
            2 => {
                // The round trip ends, because the second part names it only once and adds nothing new.
                let inner = self.query(&types, depth - 1);
                let (inside, more) = (self.name(), constants(self));
                format!(
                    "(WITH RECURSIVE {inside}({columns}) AS (({inner}) UNION SELECT {more} FROM {inside}) SELECT * FROM {inside})"
                )
            }
            3 | 4 => {
                let inner = self.query(&types, depth - 1);
                format!("(({inner}) UNION ALL SELECT {})", constants(self))
            }
            _ => format!("({})", self.query(&types, depth - 1)),
        };
        (format!("{text} {name}({columns})"), scope)
    }

    /// A value of any type that can be sorted.
    fn some(&mut self, depth: usize, scope: &Scope) -> String {
        let ty = *self
            .dice
            .one(&[Type::Text, Type::Jsonb, Type::Int, Type::Text]);
        match self.column(ty, scope) {
            Some(column) if self.dice.in_one_of(2) => column,
            _ => self.value(ty, depth, scope),
        }
    }

    fn constant(&mut self, ty: Type) -> String {
        match ty {
            Type::Bool => (*self.dice.one(&["true", "false"])).into(),
            Type::Int => (*self.dice.one(&["0", "1", "2"])).into(),
            Type::Text | Type::Json | Type::Jsonb if self.dice.in_one_of(6) => {
                format!("({})::{}", self.wrapped(), ty.name())
            }
            Type::Text => format!("'{}'::text", self.guess()),
            Type::Json | Type::Jsonb => format!("'{}'::{}", self.object(), ty.name()),
            Type::Texts => {
                let first = self.guess().to_owned();
                format!("ARRAY['{first}', '{}']", self.guess())
            }
            Type::Jsonbs => format!("ARRAY[{}]", self.constant(Type::Jsonb)),
        }
    }

    fn column(&mut self, ty: Type, scope: &Scope) -> Option<String> {
        let columns: Vec<_> = scope
            .columns
            .iter()
            .filter(|(_, column)| *column == ty)
            .collect();
        (!columns.is_empty()).then(|| self.dice.one(&columns).0.clone())
    }

    /// Something of this type, in brackets where it needs them.
    fn value(&mut self, ty: Type, depth: usize, scope: &Scope) -> String {
        if depth == 0 || self.dice.in_one_of(4) {
            return self.simple(ty, scope);
        }
        let depth = depth - 1;
        match self.dice.below(12) {
            0 => format!(
                "coalesce({}, {})",
                self.value(ty, depth, scope),
                self.value(ty, depth, scope)
            ),
            1 => format!(
                "CASE WHEN {} THEN {} ELSE {} END",
                self.value(Type::Bool, depth, scope),
                self.value(ty, depth, scope),
                self.value(ty, depth, scope)
            ),
            2 => {
                let what = *self.dice.one(&[Type::Text, Type::Jsonb]);
                format!(
                    "CASE {} WHEN {} THEN {} ELSE {} END",
                    self.value(what, depth, scope),
                    self.other(what, depth, scope),
                    self.value(ty, depth, scope),
                    self.constant(ty)
                )
            }
            3 if ty != Type::Json => format!(
                "nullif({}, {})",
                self.value(ty, depth, scope),
                self.other(ty, depth, scope)
            ),
            4 if ty != Type::Json => format!(
                "{}({}, {})",
                self.dice.one(&["greatest", "least"]),
                self.value(ty, depth, scope),
                self.other(ty, depth, scope)
            ),
            5 => {
                let (from, inner) = self.from(depth);
                let aggregate = self.aggregate(ty, depth, &inner);
                format!("(SELECT {aggregate} FROM {from})")
            }
            6 => {
                let (from, inner) = self.source(0);
                let value = self.value(ty, depth, &inner);
                format!(
                    "(SELECT {value} FROM {from} ORDER BY {} LIMIT 1)",
                    inner.columns[0].0
                )
            }
            7 => self.call(ty, depth, scope),
            _ => self.own(ty, depth, scope),
        }
    }

    /// What a value may be compared with. Often a guess, because nothing else finds out much.
    fn other(&mut self, ty: Type, depth: usize, scope: &Scope) -> String {
        if self.dice.in_one_of(2) {
            self.constant(ty)
        } else {
            self.value(ty, depth, scope)
        }
    }

    /// The text behind a key, and the key is written out.
    fn behind_a_key(&mut self, scope: &Scope) -> String {
        let json = match self.dice.below(4) {
            0 => self.column(Type::Json, scope),
            _ => None,
        };
        let Some(json) = json.or_else(|| self.column(Type::Jsonb, scope)) else {
            return self.simple(Type::Text, scope);
        };
        let (key, next) = (self.dice.one(&PLAIN_KEYS), self.dice.one(&PLAIN_KEYS));
        match self.dice.below(8) {
            0 => format!("({json} -> '{key}' ->> '{next}')"),
            1 => format!("({json} #>> '{{{key},{next}}}')"),
            2 => format!("({json} ->> '{key}')::varchar"),
            _ => format!("({json} ->> '{key}')"),
        }
    }

    /// Whether two stored texts are the same, as everybody joins tables. Now and then one of them is something else.
    fn pair(&mut self, scope: &Scope) -> String {
        let left = self.behind_a_key(scope);
        let form = self.dice.below(9);
        if form < 2 {
            let (from, inner) = self.source(0);
            let right = self.behind_a_key(&inner);
            return if form == 0 {
                let how = *self.dice.one(&["IN", "NOT IN", "= ANY"]);
                format!("{PAIR} ({left} {how} (SELECT {right} FROM {from}))")
            } else {
                format!("{PAIR} EXISTS (SELECT FROM {from} WHERE {left} = {right})")
            };
        }
        let right = if self.dice.in_one_of(6) {
            self.other(Type::Text, 1, scope)
        } else {
            self.behind_a_key(scope)
        };
        let more = match form {
            2 => format!("({left} IS NOT DISTINCT FROM {right})"),
            3 => format!("(NOT {left} = {right})"),
            4 => format!("(({left}, 1) = ({right}, {}))", self.constant(Type::Int)),
            5 => format!("({left} IN ({right}, {}))", self.behind_a_key(scope)),
            6 => {
                let how = *self.dice.one(&["AND", "OR"]);
                format!(
                    "({left} = {right} {how} {})",
                    self.value(Type::Bool, 1, scope)
                )
            }
            _ => format!("({left} = {right})"),
        };
        format!("{PAIR} {more}")
    }

    /// Two sources by such a pair and nothing else, because by chance a stored text hardly ever meets one that says just
    /// what it does. One of them is always stored. The other is often a guess, in every way we know to bring one.
    fn matched(&mut self) -> String {
        const STORED: [(&str, &str); 4] = [
            ("orders", "meta"),
            ("orders", "meta"),
            ("jg", "meta"),
            ("jt", "j"),
        ];
        let (table, column) = *self.dice.one(&STORED);
        let key = *self.dice.one(&["user", "user", "raw"]);
        let left = format!("(a.{column} ->> '{key}')");
        let guess = self.object();
        let made = format!("'{{\"user\": {guess}}}'::jsonb");
        let behind = "(b.j ->> 'user')";
        let (from, right) = match self.dice.below(18) {
            0..3 => {
                let (table, column) = *self.dice.one(&STORED);
                (format!("{table} b"), format!("(b.{column} ->> 'user')"))
            }
            3 => ("mine b".into(), behind.into()),
            4 => ("mine b".into(), "b.t".into()),
            5 => ("(SELECT j FROM mine) b".into(), behind.into()),
            6 => (format!("(VALUES ({made})) b(j)"), behind.into()),
            7 => (format!("(SELECT {made} AS j) b"), behind.into()),
            8 => (
                format!("(SELECT meta AS j FROM orders UNION ALL SELECT {made}) b"),
                behind.into(),
            ),
            9 => (
                format!("(WITH c AS MATERIALIZED (SELECT {made} AS j) SELECT j FROM c) b"),
                behind.into(),
            ),
            10 => (
                format!("jsonb_array_elements('[{{\"user\": {guess}}}]') b(j)"),
                behind.into(),
            ),
            11 => (format!("unnest(ARRAY[{made}]) b(j)"), behind.into()),
            12 => (
                format!(
                    "(SELECT row_to_json(r) AS j FROM (SELECT '{guess}'::jsonb AS \"user\") r) b"
                ),
                behind.into(),
            ),
            13 => (
                format!("(SELECT meta || {made} AS j FROM jg) b"),
                behind.into(),
            ),
            14 => (
                "orders b".into(),
                format!("replace(b.meta ->> 'src', 'web', '{guess}')"),
            ),
            15 => ("items b".into(), format!("({})::text", self.wrapped())),
            16 => (format!("{ACTIVITY} b"), "b.application_name".into()),
            _ => ("items b".into(), format!("'{guess}'::text")),
        };
        let shown = *self.dice.one(&["a.id", "a.id", "count(*)"]);
        let first = format!("SELECT {shown} FROM {table} a");
        match self.dice.below(8) {
            0 => format!("{first} WHERE {PAIR} {left} IN (SELECT {right} FROM {from})"),
            1 => format!("{first} WHERE {PAIR} EXISTS (SELECT FROM {from} WHERE {left} = {right})"),
            2 => format!("{first} JOIN {from} ON {PAIR} {left} IS NOT DISTINCT FROM {right}"),
            3 => format!("{first}, {from} WHERE {PAIR} NOT {right} = {left}"),
            4 => format!("{first}, {from} WHERE {PAIR} ({right} = {left} OR b IS NULL)"),
            _ => format!("{first} JOIN {from} ON {PAIR} {left} = {right}"),
        }
    }

    /// A key that is only known while the statement runs.
    fn key(&mut self, depth: usize, scope: &Scope) -> String {
        let key = self.value(Type::Text, depth, scope);
        match self.dice.below(3) {
            0 => key,
            1 => format!("coalesce({key}, {})", self.dice.one(&KEYS)),
            _ => format!(
                "CASE WHEN {key} = 'x' THEN {key} ELSE {} END",
                self.dice.one(&KEYS)
            ),
        }
    }

    /// A column, or a part of one.
    fn simple(&mut self, ty: Type, scope: &Scope) -> String {
        let column = self.column(ty, scope);
        let json = self.column(Type::Jsonb, scope);
        let key = *self.dice.one(&KEYS);
        let part = match (ty, json) {
            (Type::Text, Some(json)) => match self.dice.below(3) {
                0 => format!("({json} -> {key})::text"),
                _ => format!("({json} ->> {key})"),
            },
            (Type::Jsonb, Some(json)) => format!("({json} -> {key})"),
            (Type::Json, Some(json)) => format!("({json})::json"),
            (Type::Jsonbs, Some(json)) => format!("ARRAY[{json}]"),
            (Type::Texts, Some(json)) => format!("ARRAY[{json} ->> {key}]"),
            _ => return column.unwrap_or_else(|| self.constant(ty)),
        };
        match column {
            Some(column) if self.dice.in_one_of(2) => column,
            _ => part,
        }
    }

    /// The forms that have a syntax of their own, or are what JSON is there for.
    fn own(&mut self, ty: Type, depth: usize, scope: &Scope) -> String {
        let form = self.dice.below(12);
        let mut value = |ty| self.value(ty, depth, scope);
        match (ty, form) {
            (Type::Bool, 0) => {
                let (a, b) = (value(Type::Text), value(Type::Int));
                let (c, d) = (
                    self.other(Type::Text, depth, scope),
                    self.constant(Type::Int),
                );
                format!("(({a}, {b}) = ({c}, {d}))")
            }
            (Type::Bool, 1) => {
                let a = value(Type::Text);
                format!(
                    "({a} IN ({}, {}))",
                    self.constant(Type::Text),
                    self.constant(Type::Text)
                )
            }
            (Type::Bool, 2) => {
                let a = value(Type::Text);
                let inner = self.query(&[Type::Text], depth.min(1));
                let how = *self.dice.one(&["IN", "= ANY", "NOT IN", "<> ALL", "< ANY"]);
                format!("({a} {how} ({inner}))")
            }
            (Type::Bool, 3) => {
                let a = value(Type::Text);
                format!("({a} = ANY ({}))", self.other(Type::Texts, depth, scope))
            }
            (Type::Bool, 4) => {
                let ty = *self.dice.one(&[Type::Text, Type::Jsonb]);
                let a = self.value(ty, depth, scope);
                let not = *self.dice.one(&["", "NOT "]);
                format!(
                    "({a} IS {not}DISTINCT FROM {})",
                    self.other(ty, depth, scope)
                )
            }
            (Type::Bool, 5) => format!("({} AND {})", value(Type::Bool), value(Type::Bool)),
            (Type::Bool, 6) => {
                let ty = *self.dice.one(&TYPES);
                format!("({} IS NULL)", self.value(ty, depth, scope))
            }
            (Type::Bool, 7) => format!("EXISTS ({})", self.query(&[Type::Int], depth.min(1))),
            (Type::Bool, 8) => {
                let json = value(Type::Jsonb);
                let how = *self.dice.one(&["@>", "@>", "<@", "=", "<"]);
                format!("({json} {how} {})", self.other(Type::Jsonb, depth, scope))
            }
            (Type::Bool, 9) => {
                let json = value(Type::Jsonb);
                match self.dice.below(3) {
                    0 => format!("({json} ? {})", self.dice.one(&KEYS)),
                    1 => format!("({json} ? {})", self.value(Type::Text, depth, scope)),
                    _ => format!("({json} @? '{}')", self.dice.one(&PATHS)),
                }
            }
            (Type::Bool, _) => {
                let a = value(Type::Text);
                let how = *self.dice.one(&["=", "=", "=", "<>", "<", "LIKE"]);
                format!("({a} {how} {})", self.other(Type::Text, depth, scope))
            }
            (Type::Int, 0..3) => format!("{}::int", value(Type::Text)),
            (Type::Int, 3) => format!("({})::int", value(Type::Jsonb)),
            (Type::Int, 4) => format!("{}::int", value(Type::Bool)),
            (Type::Int, 5) => format!("jsonb_array_length({})", value(Type::Jsonb)),
            (Type::Int, _) => self.simple(Type::Int, scope),
            (Type::Text, 0) => format!("({})::text", value(Type::Jsonb)),
            (Type::Text, 1) => format!("({})::text", value(Type::Json)),
            (Type::Text, 2) => {
                let to = *self.dice.one(&[
                    "name",
                    "name",
                    "varchar(9)",
                    "char(12)",
                    "varchar",
                    "bpchar",
                    "citext",
                ]);
                let from = *self.dice.one(&[Type::Jsonb, Type::Text, Type::Json]);
                let back = *self.dice.one(&["", "::text"]);
                format!("({})::{to}{back}", self.value(from, depth, scope))
            }
            (Type::Text, 3) => format!("({} || {})", value(Type::Text), value(Type::Text)),
            (Type::Text, 4) => {
                let key = self.key(depth, scope);
                format!("({} ->> {key})", self.value(Type::Jsonb, depth, scope))
            }
            (Type::Text, 5) => {
                let text = value(Type::Text);
                format!("({text} COLLATE {})", self.dice.one(&["loose", "\"C\""]))
            }
            (Type::Text, 6) => format!("({})[1]", value(Type::Texts)),
            (Type::Text, 7) => {
                let ty = *self.dice.one(&TYPES);
                let value = self.value(ty, depth, scope);
                let how = *self.dice.one(&["", "", "::bytea", "ROW", "ARRAY"]);
                match how {
                    "ROW" => format!("ROW({value}, 1)::text"),
                    "ARRAY" => format!("ARRAY[{value}]::text"),
                    _ => format!("({value})::text{how}::text"),
                }
            }
            (Type::Text, 8) => {
                let json = value(Type::Jsonb);
                let (first, second) = (self.dice.one(&KEYS), self.dice.one(&KEYS));
                format!("({json} #>> ARRAY[{first}, {second}])")
            }
            (Type::Text, _) => {
                let key = *self.dice.one(&KEYS);
                let from = *self.dice.one(&[Type::Jsonb, Type::Jsonb, Type::Json]);
                format!("({} ->> {key})", self.value(from, depth, scope))
            }
            (Type::Json, 0) => format!("to_json({})", value(Type::Text)),
            (Type::Json, 1..5) => format!("({} -> {})", value(Type::Json), self.dice.one(&KEYS)),
            (Type::Json, 5) => format!("({})::json", value(Type::Text)),
            (Type::Json, _) => format!("({})::json", value(Type::Jsonb)),
            (Type::Jsonb, 0) => format!("({})::jsonb", value(Type::Text)),
            (Type::Jsonb, 1) => format!("({})::jsonb", value(Type::Json)),
            (Type::Jsonb, 2 | 3) => format!("({})[1]", value(Type::Jsonbs)),
            (Type::Jsonb, 4) => {
                let key = self.key(depth, scope);
                format!("({} -> {key})", self.value(Type::Jsonb, depth, scope))
            }
            (Type::Jsonb, 5) => {
                let ty = *self.dice.one(&TYPES);
                let key = self.dice.one(&["'a'", "'src'", "'x'", "'email'"]);
                format!(
                    "jsonb_build_object({key}, {})",
                    self.value(ty, depth, scope)
                )
            }
            (Type::Jsonb, 6) => format!("({} - 'src' - 'name')", value(Type::Jsonb)),
            (Type::Jsonb, 7) => {
                let json = value(Type::Jsonb);
                format!(
                    "jsonb_path_query_first({json}, '{}')",
                    self.dice.one(&PATHS)
                )
            }
            (Type::Jsonb, 8) => format!("to_jsonb({})", value(Type::Texts)),
            (Type::Jsonb, _) => format!("({} -> {})", value(Type::Jsonb), self.dice.one(&KEYS)),
            (Type::Texts, 0) => format!("({})::text[]", value(Type::Jsonbs)),
            (Type::Texts, _) => format!("ARRAY[{}, {}]", value(Type::Text), value(Type::Text)),
            (Type::Jsonbs, 0) => "(SELECT array_agg(payload_text)::jsonb[] FROM hook)".into(),
            (Type::Jsonbs, 1 | 2) => format!("({})::jsonb[]", value(Type::Texts)),
            (Type::Jsonbs, _) => format!("ARRAY[{}, {}]", value(Type::Jsonb), value(Type::Jsonb)),
        }
    }

    /// Whatever the server has.
    fn call(&mut self, ty: Type, depth: usize, scope: &Scope) -> String {
        let calls: Vec<_> = self
            .grammar
            .functions
            .iter()
            .filter(|call| call.can_give(ty))
            .collect();
        if calls.is_empty() {
            return self.own(ty, depth, scope);
        }
        let call = *self.dice.one(&calls);
        let arguments = self.arguments(call, ty, depth, scope);
        let text = match (call.is_operator, &arguments[..]) {
            (true, [left, right]) => format!("({left} {} {right})", call.name),
            (true, _) => format!("({} {})", call.name, arguments.join(", ")),
            (false, _) => format!("\"{}\"({})", call.name, arguments.join(", ")),
        };
        call.to(ty, text)
    }

    fn arguments(&mut self, call: &Call, ty: Type, depth: usize, scope: &Scope) -> Vec<String> {
        // All of them that can be anything have to be the same.
        let any = match ty {
            _ if matches!(call.gives, Slot::Any | Slot::AnyArray) => ty,
            _ => *self
                .dice
                .one(&[Type::Text, Type::Jsonb, Type::Text, Type::Json]),
        };
        let element = match any {
            Type::Texts if matches!(call.gives, Slot::AnyArray) => Type::Text,
            Type::Jsonbs if matches!(call.gives, Slot::AnyArray) => Type::Jsonb,
            other => other,
        };
        let array = match element {
            Type::Json | Type::Jsonb | Type::Jsonbs => Type::Jsonbs,
            _ => Type::Texts,
        };
        let takes = call.takes.iter().map(|slot| match *slot {
            Slot::Is(ty) => self.value(ty, depth, scope),
            Slot::As(ty, name) => format!("({})::{name}", self.value(ty, depth, scope)),
            Slot::Any => self.value(element, depth, scope),
            Slot::AnyArray => self.value(array, depth, scope),
        });
        takes.collect()
    }

    fn aggregate(&mut self, ty: Type, depth: usize, scope: &Scope) -> String {
        let text = match (ty, self.dice.below(4)) {
            (Type::Int, 0 | 1) => {
                let distinct = *self.dice.one(&["", "DISTINCT "]);
                format!(
                    "count({distinct}{})::int",
                    self.some(depth.saturating_sub(1), scope)
                )
            }
            (Type::Bool, 0 | 1) => format!("(count(*) > {})", self.dice.below(3)),
            (Type::Text | Type::Jsonb, 0) => {
                let what = *self.dice.one(&["mode()", "percentile_disc(0.5)"]);
                let by = self
                    .column(ty, scope)
                    .unwrap_or_else(|| self.value(ty, depth.saturating_sub(1), scope));
                format!("{what} WITHIN GROUP (ORDER BY {by})")
            }
            _ => {
                let calls: Vec<_> = self
                    .grammar
                    .aggregates
                    .iter()
                    .filter(|call| call.can_give(ty))
                    .collect();
                if calls.is_empty() {
                    return format!("({})[1]", self.aggregate(Type::Jsonbs, depth, scope))
                        + "::text::"
                        + ty.name();
                }
                let call = *self.dice.one(&calls);
                let arguments = self
                    .arguments(call, ty, depth.saturating_sub(1), scope)
                    .join(", ");
                let arguments = if self.dice.in_one_of(4) {
                    format!("DISTINCT {arguments}")
                } else if self.dice.in_one_of(2) {
                    let by = self.some(depth.saturating_sub(1), scope);
                    format!("{arguments} ORDER BY {by}")
                } else {
                    arguments
                };
                call.to(ty, format!("\"{}\"({arguments})", call.name))
            }
        };
        if self.dice.in_one_of(6) && text.ends_with(')') && !text.starts_with('(') {
            let condition = self.value(Type::Bool, depth.min(1), scope);
            return format!("{text} FILTER (WHERE {condition})");
        }
        text
    }

    fn window(&mut self, ty: Type, depth: usize, scope: &Scope) -> String {
        let depth = depth.saturating_sub(1);
        let over = match self.dice.below(3) {
            0 => format!("PARTITION BY {}", self.some(depth, scope)),
            1 => format!("ORDER BY {}", self.some(depth, scope)),
            _ => format!(
                "PARTITION BY {} ORDER BY {}",
                self.some(depth, scope),
                self.some(depth, scope)
            ),
        };
        if ty == Type::Int {
            let what = *self
                .dice
                .one(&["count(*)", "rank()", "row_number()", "ntile(2)"]);
            return format!("({what} OVER ({over}))::int");
        }
        let calls: Vec<_> = self
            .grammar
            .windows
            .iter()
            .filter(|call| call.can_give(ty))
            .collect();
        if calls.is_empty() {
            return self.value(ty, depth, scope);
        }
        let call = *self.dice.one(&calls);
        let arguments = self.arguments(call, ty, depth, scope).join(", ");
        call.to(ty, format!("\"{}\"({arguments}) OVER ({over})", call.name))
    }
}

impl Call {
    fn can_give(&self, ty: Type) -> bool {
        match self.gives {
            Slot::Is(gives) | Slot::As(gives, _) => gives == ty,
            Slot::Any => true,
            Slot::AnyArray => matches!(ty, Type::Texts | Type::Jsonbs),
        }
    }

    fn to(&self, ty: Type, text: String) -> String {
        match self.gives {
            Slot::As(..) => format!("({text})::{}", ty.name()),
            _ => text,
        }
    }
}
