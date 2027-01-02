//! Looks for names in what was read, and says where it could not look.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use tandem_connector_api::{
    Cached, CatalogView, Partitions, Reading, RelationKind, Schema, TextRange, Timestamp,
};
use tandem_core::{NameRule, RunError, SourceId};
use tandem_policy::text_for_agent;
use tokio::time::Instant;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// What a search found in one source.
#[derive(Debug)]
pub struct Found {
    pub source: SourceId,
    /// Every schema that it looked into, in the order of the tree, also if nothing was found there.
    pub schemas: Vec<FoundIn>,
    /// Those that it could not look into. So "nothing is called that" is only true about the others.
    pub not_read: Vec<Unread>,
    /// If nobody knows which schemas there are, why not. Then `not_read` is not all of them.
    pub not_listed: Option<WhyNot>,
}

#[derive(Debug)]
pub struct FoundIn {
    /// What was searched. Newer than that is nothing here, and it can lack functions or types, see [`Schema`].
    pub schema: Arc<Schema>,
    /// It belongs to the server itself.
    pub is_system: bool,
    /// When it was read. `None` while it is read for the first time, and then more can be found in a moment.
    pub at: Option<Timestamp>,
    /// What somebody here made: tables, views, functions and types, in this order and each by name.
    pub own: Vec<Hit>,
    /// What extensions brought, by their names, and in each the same order. None of these is empty.
    pub extensions: Vec<(String, Vec<Hit>)>,
}

impl FoundIn {
    pub fn count(&self) -> usize {
        let theirs = self.extensions.iter().map(|(_, hits)| hits.len());
        self.own.len() + theirs.sum::<usize>()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub thing: Thing,
    /// The letters that were searched for, as bytes of its name. Empty if only its partitions have them.
    pub marks: Vec<TextRange>,
    /// How many partitions have them in their names, however deep they are.
    pub partitions: usize,
}

/// The place in [`FoundIn::schema`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Relation(usize),
    Function(usize),
    Type(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    pub schema: String,
    /// It belongs to the server itself, and the tree hides it at first.
    pub is_system: bool,
    pub why: WhyNot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhyNot {
    /// Nobody has opened it.
    NeverAsked,
    /// Something may be there in a moment.
    UnderWay,
    Failed(RunError),
    /// Closed to this role, and reading it would not help.
    NoAccess,
}

/// What somebody typed. Every word has to be in the name, in any order, and it does not matter how it is written.
pub(super) struct Wanted<'a> {
    words: Vec<Word>,
    by: By<'a>,
}

/// Who searches.
#[derive(Clone, Copy)]
enum By<'a> {
    Human,
    /// Finds a name by what it can read of it. Otherwise it could ask for what is masked, one letter after the other.
    Agent {
        names: &'a NameRule,
        /// From then on nobody waits, and nothing is found any more.
        until: Instant,
    },
}

impl By<'_> {
    fn reads(self, name: &str) -> Letters {
        match self {
            Self::Human => Letters::of(name),
            Self::Agent { until, .. } if Instant::now() >= until => Letters::of(""),
            Self::Agent { names, .. } => Letters::of(text_for_agent(name, names).as_str()),
        }
    }
}

struct Word {
    whole: Letters,
    /// In front of the dot and behind it, as in `public.orders`.
    with_schema: Option<(Letters, Letters)>,
}

/// Words of an agent that count.† Each of them costs a look at every name.
const MOST_WORDS: usize = 10;

impl<'a> Wanted<'a> {
    pub fn by_human(text: &str) -> Self {
        Self {
            words: words(text).map(|word| Word::of(&word)).collect(),
            by: By::Human,
        }
    }

    /// Also how many of its words were left out.
    pub fn by_agent(text: &str, names: &'a NameRule, until: Instant) -> (Self, usize) {
        let mut all = words(text);
        let words = all.by_ref().take(MOST_WORDS);
        let wanted = Self {
            words: words.map(|word| Word::of(&word)).collect(),
            by: By::Agent { names, until },
        };
        (wanted, all.count())
    }

    /// Nothing is found if nothing is wanted.
    fn in_schema<'w>(&'w self, schema: &str) -> Option<InSchema<'w>> {
        let schema = self.by.reads(schema);
        let words = self.words.iter().map(|word| {
            let fits = |(before, _): &&(Letters, Letters)| schema.find(before).is_some();
            let behind = word.with_schema.as_ref().filter(fits);
            (&word.whole, behind.map(|(_, name)| name))
        });
        let words: Vec<_> = words.collect();
        let by = self.by;
        (!words.is_empty()).then_some(InSchema { words, by })
    }
}

/// Each of them once. Quotes are left out, because a name that was copied from a statement can have some.
fn words(text: &str) -> impl Iterator<Item = String> {
    let text = text.replace('"', "");
    let words: Vec<_> = text.split_whitespace().map(str::to_owned).collect();
    let mut seen = BTreeSet::new();
    words
        .into_iter()
        .filter(move |word| seen.insert(word.to_lowercase()))
}

impl Word {
    fn of(word: &str) -> Self {
        let parts = word.split_once('.');
        Self {
            whole: Letters::of(word),
            with_schema: parts.map(|(schema, name)| (Letters::of(schema), Letters::of(name))),
        }
    }
}

struct InSchema<'a> {
    /// And what is left of each if the schema has the rest of it.
    words: Vec<(&'a Letters, Option<&'a Letters>)>,
    by: By<'a>,
}

impl InSchema<'_> {
    fn find(&self, name: &str) -> Option<Vec<TextRange>> {
        let name = self.by.reads(name);
        let places = self.words.iter().map(|(whole, behind)| {
            let place = name.find(whole);
            place.or_else(|| name.find((*behind)?))
        });
        Some(marks(places.collect::<Option<_>>()?))
    }

    fn count(&self, partitions: Option<&Partitions>) -> usize {
        let all = partitions.iter().flat_map(|partitions| &partitions.all);
        all.map(|one| {
            let is_found = self.find(&one.relation.name).is_some();
            usize::from(is_found) + self.count(one.partitions.as_ref())
        })
        .sum()
    }
}

/// A text as it is compared: small, and with the marks of each letter apart from it.
enum Letters {
    /// Most names, and much faster.
    Ascii(String),
    Other(Vec<Letter>),
}

struct Letter {
    base: char,
    /// What stands above, below or across it.
    marks: Vec<char>,
    /// Its place in the text as it was written, with its marks.
    at: Range<usize>,
}

impl Letter {
    /// Somebody who types no mark means every letter, and who types one means that one (EDIT-6). So a word is found at
    /// every moment while Telex puts it together.
    fn is_meant_by(&self, typed: &Self) -> bool {
        self.base == typed.base && typed.marks.iter().all(|mark| self.marks.contains(mark))
    }
}

impl Letters {
    fn of(text: &str) -> Self {
        if text.is_ascii() {
            return Self::Ascii(text.to_ascii_lowercase());
        }
        let mut letters: Vec<Letter> = Vec::with_capacity(text.len());
        for (start, written) in text.char_indices() {
            let end = start + written.len_utf8();
            for part in written.to_lowercase().nfd() {
                match (part, letters.last_mut()) {
                    (mark, Some(letter)) if is_combining_mark(mark) => {
                        letter.marks.push(mark);
                        letter.at.end = end;
                    }
                    // Unicode takes this one for a letter of its own. Nobody who leaves out the marks does.
                    ('đ', _) => letters.push(Letter {
                        base: 'd',
                        marks: vec!['đ'],
                        at: start..end,
                    }),
                    (base, _) => letters.push(Letter {
                        base,
                        marks: Vec::new(),
                        at: start..end,
                    }),
                }
            }
        }
        Self::Other(letters)
    }

    fn find(&self, word: &Self) -> Option<Range<usize>> {
        match (self, word) {
            (Self::Ascii(name), Self::Ascii(word)) => {
                name.find(word.as_str()).map(|at| at..at + word.len())
            }
            // Something in it is not in this name.
            (Self::Ascii(_), Self::Other(_)) => None,
            (Self::Other(name), Self::Ascii(word)) => {
                let typed = word.chars().map(|base| Letter {
                    base,
                    marks: Vec::new(),
                    at: 0..0,
                });
                find(name, &typed.collect::<Vec<_>>())
            }
            (Self::Other(name), Self::Other(word)) => find(name, word),
        }
    }
}

fn find(name: &[Letter], word: &[Letter]) -> Option<Range<usize>> {
    let [_, ..] = word else {
        return Some(0..0);
    };
    let mut places = name.windows(word.len());
    let place = places.find(|place| {
        let mut both = place.iter().zip(word);
        both.all(|(letter, typed)| letter.is_meant_by(typed))
    })?;
    Some(place.first()?.at.start..place.last()?.at.end)
}

/// In order, and without touching each other.
fn marks(mut places: Vec<Range<usize>>) -> Vec<TextRange> {
    places.retain(|place| !place.is_empty());
    places.sort_unstable_by_key(|place| place.start);
    let mut marks: Vec<Range<usize>> = Vec::with_capacity(places.len());
    for place in places {
        match marks.last_mut() {
            Some(last) if place.start <= last.end => last.end = last.end.max(place.end),
            _ => marks.push(place),
        }
    }
    marks
        .into_iter()
        .map(|mark| TextRange::new(mark.start, mark.end))
        .collect()
}

pub(super) fn search(source: SourceId, view: &CatalogView, wanted: &Wanted<'_>) -> Found {
    let list = view.schemas.known.as_ref().map(|known| &known.content);
    let listed = list.iter().flat_map(|list| &list.schemas);
    let infos: BTreeMap<_, _> = listed.map(|info| (info.name.as_str(), info)).collect();
    let names: BTreeSet<_> = infos
        .keys()
        .copied()
        .chain(view.contents.keys().map(String::as_str))
        .collect();
    let mut found = Found {
        source,
        schemas: Vec::new(),
        not_read: Vec::new(),
        not_listed: list.is_none().then(|| why_not(Some(&view.schemas))),
    };
    for name in names {
        let info = infos.get(name);
        let is_system = info.is_some_and(|info| info.is_system);
        let cached = view.contents.get(name);
        let is_closed = info.is_some_and(|info| info.no_access.is_some());
        match cached.and_then(to_search) {
            Some((schema, at)) if !is_closed => {
                found.schemas.push(look_into(schema, at, is_system, wanted));
            }
            _ => found.not_read.push(Unread {
                schema: name.to_owned(),
                is_system,
                why: if is_closed {
                    WhyNot::NoAccess
                } else {
                    why_not(cached)
                },
            }),
        }
    }
    found
}

/// A column with the name, by the places in [`Found::schemas`], in the schema and in the table.
pub(crate) struct FoundColumn {
    pub schema: usize,
    pub relation: usize,
    pub column: usize,
}

/// In everything that was searched. `orders.em` finds `email` in `orders`, as `sales.ord` finds `orders` in `sales`.
pub(super) fn columns(found: &Found, wanted: &Wanted<'_>) -> Vec<FoundColumn> {
    let mut columns = Vec::new();
    for (schema, one) in found.schemas.iter().enumerate() {
        for (relation, table) in one.schema.relations.iter().enumerate() {
            let Some(words) = wanted.in_schema(&table.relation.name) else {
                return columns;
            };
            // Those of a table whose columns are not read yet are not found. So far only BigQuery has such tables, and agents
            // get nothing of it. Before they do, the answer has to say what was not searched.
            let all = table.known_columns().iter().enumerate();
            let have_it = all.filter(|(_, column)| words.find(&column.name).is_some());
            columns.extend(have_it.map(|(column, _)| FoundColumn {
                schema,
                relation,
                column,
            }));
        }
    }
    columns
}

/// While a schema is read for the first time, what has arrived can be searched already.
fn to_search(cached: &Cached<Schema>) -> Option<(&Arc<Schema>, Option<Timestamp>)> {
    match (&cached.known, &cached.reading) {
        (Some(known), _) => Some((&known.content, Some(known.at))),
        (None, Reading::UnderWay { so_far }) => so_far.as_ref().map(|so_far| (so_far, None)),
        (None, Reading::Idle | Reading::Failed(_)) => None,
    }
}

fn why_not<T>(cached: Option<&Cached<T>>) -> WhyNot {
    match cached.map(|cached| &cached.reading) {
        None | Some(Reading::Idle) => WhyNot::NeverAsked,
        Some(Reading::UnderWay { .. }) => WhyNot::UnderWay,
        Some(Reading::Failed(error)) => WhyNot::Failed(error.clone()),
    }
}

#[derive(Default)]
struct Hits<'a> {
    own: Vec<Hit>,
    extensions: BTreeMap<&'a str, Vec<Hit>>,
}

impl<'a> Hits<'a> {
    fn add(&mut self, extension: &'a Option<String>, hit: Hit) {
        let hits = match extension {
            None => &mut self.own,
            Some(name) => self.extensions.entry(name).or_default(),
        };
        hits.push(hit);
    }
}

fn look_into(
    schema: &Arc<Schema>,
    at: Option<Timestamp>,
    is_system: bool,
    wanted: &Wanted<'_>,
) -> FoundIn {
    let mut hits = Hits::default();
    if let Some(wanted) = wanted.in_schema(&schema.name) {
        for tables in [true, false] {
            for (at, one) in schema.relations.iter().enumerate() {
                if is_table(one.kind) != tables {
                    continue;
                }
                let marks = wanted.find(&one.relation.name);
                let partitions = wanted.count(one.partitions.as_ref());
                if marks.is_some() || partitions > 0 {
                    let marks = marks.unwrap_or_default();
                    let thing = Thing::Relation(at);
                    hits.add(&one.extension, hit(thing, marks, partitions));
                }
            }
        }
        for (at, one) in schema.functions.iter().flatten().enumerate() {
            if let Some(marks) = wanted.find(&one.name) {
                hits.add(&one.extension, hit(Thing::Function(at), marks, 0));
            }
        }
        for (at, one) in schema.types.iter().flatten().enumerate() {
            if let Some(marks) = wanted.find(&one.name) {
                hits.add(&one.extension, hit(Thing::Type(at), marks, 0));
            }
        }
    }
    let extensions = hits.extensions.into_iter();
    FoundIn {
        schema: schema.clone(),
        is_system,
        at,
        own: hits.own,
        extensions: extensions
            .map(|(name, hits)| (name.to_owned(), hits))
            .collect(),
    }
}

fn is_table(kind: RelationKind) -> bool {
    matches!(kind, RelationKind::Table | RelationKind::ForeignTable)
}

fn hit(thing: Thing, marks: Vec<TextRange>, partitions: usize) -> Hit {
    Hit {
        thing,
        marks,
        partitions,
    }
}

#[cfg(test)]
mod tests {
    use tandem_connector_api::{
        CatalogView, Function, Known, NoAccess, Partition, Relation, RelationRef, TypeKind,
        UserType,
    };
    use tandem_testkit::{schema_list, table};

    use super::*;

    fn function(name: &str, arguments: &str, extension: Option<&str>) -> Function {
        Function {
            name: name.into(),
            arguments: arguments.into(),
            returns: None,
            comment: None,
            extension: extension.map(str::to_owned),
        }
    }

    fn user_type(name: &str, extension: Option<&str>) -> UserType {
        UserType {
            name: name.into(),
            kind: TypeKind::Enum,
            comment: None,
            extension: extension.map(str::to_owned),
        }
    }

    fn relation(name: &str, kind: RelationKind, extension: Option<&str>) -> Arc<Relation> {
        let mut relation = table("public", name, &[("payment", "int8")]);
        (relation.kind, relation.extension) = (kind, extension.map(str::to_owned));
        Arc::new(relation)
    }

    fn read<T>(content: T, at: i64) -> Cached<T> {
        Cached {
            known: Some(Known {
                content: Arc::new(content),
                at: Timestamp::from_micros(at),
            }),
            reading: Reading::Idle,
        }
    }

    fn of(schema: Schema) -> CatalogView {
        let mut view = CatalogView {
            schemas: read(schema_list(std::slice::from_ref(&schema)), 1),
            ..CatalogView::default()
        };
        view.contents.insert(schema.name.clone(), read(schema, 2));
        view
    }

    fn look(view: &CatalogView, text: &str) -> Found {
        search(SourceId::new(1), view, &Wanted::by_human(text))
    }

    /// Each name with `[` and `]` around what was searched for.
    fn names(found: &FoundIn, hits: &[Hit]) -> Vec<String> {
        let name = |hit: &Hit| {
            let schema = &found.schema;
            let name = match hit.thing {
                Thing::Relation(at) => &schema.relations[at].relation.name,
                Thing::Function(at) => &schema.functions.as_ref().unwrap()[at].name,
                Thing::Type(at) => &schema.types.as_ref().unwrap()[at].name,
            };
            let mut shown = name.clone();
            for mark in hit.marks.iter().rev() {
                shown.insert(mark.end(), ']');
                shown.insert(mark.start(), '[');
            }
            shown
        };
        hits.iter().map(name).collect()
    }

    fn tables(names: &[&str]) -> CatalogView {
        let mut schema = Schema::new("public");
        let relations = names
            .iter()
            .map(|name| relation(name, RelationKind::Table, None));
        schema.relations = relations.collect();
        of(schema)
    }

    fn found_in(view: &CatalogView, text: &str) -> Vec<String> {
        let found = look(view, text);
        names(&found.schemas[0], &found.schemas[0].own)
    }

    #[test]
    fn hits_stand_as_in_the_tree_and_those_of_extensions_apart() {
        use RelationKind as K;
        let mut schema = Schema::new("public");
        schema.relations = vec![
            relation("a_pay", K::MaterializedView, None),
            relation("b_pay", K::ForeignTable, None),
            relation("c_pay", K::View, None),
            relation("d_pay", K::Table, None),
            relation("e_pay", K::View, Some("z")),
            relation("f_pay", K::Table, Some("z")),
            relation("other", K::Table, Some("z")),
        ];
        schema.functions = Ok(vec![
            function("g_pay", "int4", None),
            function("g_pay", "text", None),
            function("h_pay", "", Some("z")),
            function("i_pay", "", Some("b")),
        ]);
        schema.types = Ok(vec![
            user_type("j_pay", Some("z")),
            user_type("k_pay", None),
        ]);
        let found = look(&of(schema), "pay");
        let found = &found.schemas[0];
        let own = [
            "b_[pay]", "d_[pay]", "a_[pay]", "c_[pay]", "g_[pay]", "g_[pay]", "k_[pay]",
        ];
        assert_eq!(names(found, &found.own), own);
        let extensions: Vec<_> = found
            .extensions
            .iter()
            .map(|(name, hits)| (name.as_str(), names(found, hits)))
            .collect();
        let inside = ["f_[pay]", "e_[pay]", "h_[pay]", "j_[pay]"].map(str::to_owned);
        assert_eq!(
            extensions,
            [("b", vec!["i_[pay]".to_owned()]), ("z", inside.to_vec())]
        );
        assert_eq!(
            (found.count(), found.at),
            (12, Some(Timestamp::from_micros(2)))
        );
        // Two functions of one name are two hits, and each is the one it says.
        let places: Vec<_> = found.own.iter().map(|hit| hit.thing).collect();
        assert_eq!(places[4..6], [Thing::Function(0), Thing::Function(1)]);
    }

    #[test]
    fn words_are_found_in_any_order_and_however_they_are_written() {
        let view = tables(&[
            "Order Items",
            "order_items",
            "orders",
            "payments",
            "đơn_hàng",
            "ĐƠN",
        ]);
        for (text, expected) in [
            ("ORDER", &["[Order] Items", "[order]_items", "[order]s"][..]),
            ("item order", &["[Order] [Item]s", "[order]_[item]s"]),
            (
                "order rde ord",
                &["[Order] Items", "[order]_items", "[order]s"],
            ),
            ("  pay\t ments ", &["[payments]"]),
            ("đơn", &["[đơn]_hàng", "[ĐƠN]"]),
            ("Ơ", &["đ[ơ]n_hàng", "Đ[Ơ]N"]),
            ("\"Order Items\"", &["[Order] [Items]", "[order]_[items]"]),
            ("paymet", &[]),
            // Columns are not searched.
            ("payment", &["[payment]s"]),
            ("", &[]),
            ("  ", &[]),
        ] {
            assert_eq!(found_in(&view, text), expected, "{text}");
        }
    }

    #[test]
    fn an_agent_finds_what_it_can_read_as_long_as_somebody_waits_for_it() {
        let view = tables(&["anna@example.com", "orders"]);
        let names = NameRule::default();
        let find = |text: &str, until| {
            let (wanted, left_out) = Wanted::by_agent(text, &names, until);
            let found = search(SourceId::new(1), &view, &wanted);
            let columns = columns(&found, &wanted).len();
            (found.schemas[0].count(), columns, left_out)
        };
        let later = Instant::now() + std::time::Duration::from_secs(3_600);
        assert_eq!(look(&view, "anna").schemas[0].count(), 1, "the human does");
        assert_eq!(find("anna", later), (0, 0, 0));
        assert_eq!(find("o", later), (1, 0, 0));
        assert_eq!(find("PAY pay \"Pay\"", later), (0, 2, 0));
        assert_eq!(find("a b c d e f g h i j j k l", later), (0, 0, 2));
        assert_eq!(find("o", Instant::now()), (0, 0, 0));
        assert_eq!(find("pay", Instant::now()), (0, 0, 0));
    }

    /// EDIT-6: `doi soat` finds `Đối soát`. A mark that was typed is meant.
    #[test]
    fn vietnamese_is_found_with_its_marks_and_without() {
        // The second has its marks as characters of their own.
        let view = tables(&["Đối soát", "Đo\u{302}\u{301}i", "doi", "đơn_hàng", "dấu"]);
        for (text, expected) in [
            ("doi soat", &["[Đối] [soát]"][..]),
            ("DOI", &["[Đối] soát", "[Đo\u{302}\u{301}i]", "[doi]"]),
            ("đối", &["[Đối] soát", "[Đo\u{302}\u{301}i]"]),
            ("đo\u{302}\u{301}i", &["[Đối] soát", "[Đo\u{302}\u{301}i]"]),
            // On the way there, as Telex writes it.
            ("đ", &["[Đ]ối soát", "[Đ]o\u{302}\u{301}i", "[đ]ơn_hàng"]),
            ("đo", &["[Đố]i soát", "[Đo\u{302}\u{301}]i", "[đơ]n_hàng"]),
            ("đôi", &["[Đối] soát", "[Đo\u{302}\u{301}i]"]),
            ("đồi", &[]),
            ("dau", &["[dấu]"]),
            ("hang", &["đơn_[hàng]"]),
            ("hăng", &[]),
        ] {
            assert_eq!(found_in(&view, text), expected, "{text}");
        }
    }

    #[test]
    fn letters_that_change_their_length_are_marked_whole() {
        let view = tables(&["xİx", "ẞab", "a.b"]);
        for (text, expected) in [
            ("x\u{307}", &[][..]),
            ("i\u{307}x", &["x[İx]"]),
            ("i", &["x[İ]x"]),
            ("xİx", &["[xİx]"]),
            ("ßA", &["[ẞa]b"]),
            ("a.b", &["[a.b]"]),
        ] {
            assert_eq!(found_in(&view, text), expected, "{text}");
        }
    }

    #[test]
    fn a_schema_can_stand_in_front() {
        let mut view = tables(&["orders", "public_orders"]);
        let mut sales = Schema::new("Sales");
        sales.relations = vec![table("Sales", "orders", &[]).into()];
        view.schemas = read(schema_list(&[sales.clone(), Schema::new("public")]), 1);
        view.contents.insert("Sales".into(), read(sales, 2));
        let all = |text: &str| {
            let found = look(&view, text);
            let each = found.schemas.iter().map(|one| names(one, &one.own));
            each.collect::<Vec<_>>()
        };
        let is = |sales: &[&str], public: &[&str]| {
            [sales, public].map(|names| {
                names
                    .iter()
                    .map(|one| (*one).to_owned())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(all("sales.ord"), is(&["[ord]ers"], &[]));
        assert_eq!(all("\"Sales\".orders"), is(&["[orders]"], &[]));
        assert_eq!(all("blic.ord"), is(&[], &["[ord]ers", "public_[ord]ers"]));
        assert_eq!(all("public."), is(&[], &["orders", "public_orders"]));
        assert_eq!(all("nowhere.orders"), is(&[], &[]));
    }

    #[test]
    fn a_table_is_found_by_its_partitions() {
        let part = |name: &str, partitions| Partition {
            relation: RelationRef {
                number: None,
                schema: Some("archive".into()),
                name: name.into(),
            },
            bound: "DEFAULT".into(),
            rows: None,
            partitions,
        };
        let all = |all| Partitions {
            by: Vec::new(),
            all,
        };
        let mut orders = table("public", "orders", &[]);
        let deep = all(vec![part("o_2026_01", None), part("o_2026_02", None)]);
        orders.partitions = Some(all(vec![part("o_2025", None), part("o_2026", Some(deep))]));
        let mut schema = Schema::new("public");
        schema.relations = vec![orders.into(), table("public", "other", &[]).into()];
        let view = of(schema);
        for (text, expected) in [
            ("2026", &[("orders", 3)][..]),
            ("o_2025", &[("orders", 1)]),
            ("order", &[("[order]s", 0)]),
            ("o", &[("[o]rders", 4), ("[o]ther", 0)]),
        ] {
            let found = look(&view, text);
            let found = &found.schemas[0];
            let partitions = found.own.iter().map(|hit| hit.partitions);
            let names = names(found, &found.own);
            let shown: Vec<_> = names.iter().map(String::as_str).zip(partitions).collect();
            assert_eq!(shown, expected, "{text}");
        }
    }

    #[test]
    fn what_was_not_searched_is_named() {
        let mut list = schema_list(
            &[
                "audit", "billing", "broken", "fresh", "old", "pg_toast", "public", "slow",
            ]
            .map(Schema::new),
        );
        list.schemas[0].no_access = Some(NoAccess {
            role: "r".into(),
            owner: "o".into(),
            remedy: "GRANT".into(),
        });
        list.schemas[5].is_system = true;
        let mut view = CatalogView::default();
        let failed = Reading::Failed(RunError::ConnectionLost);
        let mut known = |name: &str, known: bool, reading| {
            let known = known.then(|| Known {
                content: Arc::new(Schema::new(name)),
                at: Timestamp::from_micros(7),
            });
            view.contents.insert(name.into(), Cached { known, reading });
        };
        // It was open until somebody took the right away.
        known("audit", true, Reading::Idle);
        known("broken", false, failed.clone());
        let so_far = Some(Arc::new(Schema::new("fresh")));
        known("fresh", false, Reading::UnderWay { so_far });
        // What was read stays, whatever came of the next time.
        known("old", true, failed);
        known("public", true, Reading::UnderWay { so_far: None });
        known("slow", false, Reading::UnderWay { so_far: None });
        // Opened by name, and not in the list.
        known("zoo", false, Reading::Idle);

        let found = look(&view, "x");
        assert_eq!(found.not_listed, Some(WhyNot::NeverAsked));
        view.schemas = read(list, 1);
        let found = look(&view, "x");
        assert_eq!(found.not_listed, None);
        let at = Some(Timestamp::from_micros(7));
        let searched = found
            .schemas
            .iter()
            .map(|one| (one.schema.name.as_str(), one.at));
        let searched: Vec<_> = searched.collect();
        assert_eq!(searched, [("fresh", None), ("old", at), ("public", at)]);
        let not_read = found.not_read.iter();
        let not_read: Vec<_> = not_read
            .map(|one| (one.schema.as_str(), one.is_system, one.why.clone()))
            .collect();
        assert_eq!(
            not_read,
            [
                ("audit", false, WhyNot::NoAccess),
                ("billing", false, WhyNot::NeverAsked),
                ("broken", false, WhyNot::Failed(RunError::ConnectionLost)),
                ("pg_toast", true, WhyNot::NeverAsked),
                ("slow", false, WhyNot::UnderWay),
                ("zoo", false, WhyNot::NeverAsked),
            ]
        );
    }
}
