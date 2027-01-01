//! Which words are keywords where.
//!
//! Words that PostgreSQL reserves are keywords, unless they stand behind a dot or `AS`, where any word is a name. Every
//! other word is a keyword only beside the words it belongs to in the grammar, such as `BY` behind `PARTITION`, and a
//! name everywhere else.
//!
//! Names of types and functions are names, also those with a grammar of their own such as `bigint` and `coalesce`:
//! `text` and `count` beside them are nothing else to the person who reads them.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Keywords everywhere. Behind `AS` only with a rule in [`RULES`].
const RESERVED: &str = "all analyse analyze and any array as asc asymmetric both case cast check collate column \
    constraint create current_catalog current_date current_role current_time current_timestamp current_user default \
    deferrable desc distinct do else end except false fetch for foreign from grant group having in initially intersect \
    into lateral leading limit localtime localtimestamp not null offset on only or order placing primary references \
    returning select session_user some symmetric system_user table then to trailing true union unique user using \
    variadic when where window with";

/// Keywords too, but in front of a parenthesis they are functions, as in `left(name, 1)`.
const FUNCTIONS: &str = "authorization binary collation concurrently cross current_schema freeze full ilike inner is \
    isnull join left like natural notnull outer overlaps right similar tablesample verbose";

/// The other words, each with the places in which it is a keyword. One is enough. A place is `topic:behind>before`, of
/// which only `behind` has to be there:
///
/// - `topic` says in which statements: see [`Topic`]. `w` is inside of `OVER (…)`.
/// - `behind` is the word in front, `word(` a parenthesis behind that word, `(` one behind any keyword, `,` a comma,
///   `^` the start of a statement, `x` a name or a value, `)` and `1` only these of them, `*` anything.
/// - `before` is what comes next on the line: a word, `'` or `(`.
///
/// `@object` and `@option` stand for the places in [`OBJECT`] and [`OPTION`].
#[rustfmt::skip]
const RULES: &[(&str, &str)] = &[
    ("abort", "^"),
    ("absolute", "fetch move"),
    ("access", "s:in d:*>method"),
    ("action", "no"),
    ("add", "a:x a:,"),
    ("admin", "g:with"),
    ("after", "d:x"),
    ("aggregate", "@object"),
    ("also", "do"),
    ("alter", "^ a:x a:,"),
    ("always", "generated a:enable"),
    ("assignment", "d:as"),
    ("at", "x>time x>local"),
    ("atomic", "d:begin"),
    ("attach", "a:x a:,"),
    ("attribute", "a:add a:alter a:drop a:rename"),
    ("backward", "fetch move"),
    ("before", "d:x"),
    ("begin", "^ d:*>atomic"),
    ("between", "x not w:rows w:range w:groups"),
    ("by", "order partition group owned granted increment cycle generated m:matched"),
    ("cache", "d:x"),
    ("call", "^"),
    ("called", "@option"),
    ("cascade", "d:x d:identity delete update g:x"),
    ("cascaded", "d:with"),
    ("chain", "s:and s:no"),
    ("characteristics", "s:session"),
    ("checkpoint", "^"),
    ("close", "^"),
    ("cluster", "^ a:x>on a:without"),
    ("comment", "^"),
    ("comments", "including excluding"),
    ("commit", "^ d:on"),
    ("committed", "read"),
    ("compression", "d:x a:set including excluding"),
    ("configuration", "search"),
    ("conflict", "on>( on>do on>on on>where"),
    ("connect", "g:grant g:revoke g:,"),
    ("connection", "d:x>'"),
    ("constraints", "s:set including excluding"),
    ("copy", "^"),
    ("cost", "@option"),
    ("csv", "p:x p:with p:stdin p:stdout"),
    ("cube", "by sets("),
    ("current", "w:between w:and w:rows w:range w:groups w:exclude where>of"),
    ("cursor", "s:x s:scroll s:insensitive s:binary"),
    ("cycle", "d:x no"),
    ("data", "no foreign a:set"),
    ("database", "@object reindex"),
    ("deallocate", "^"),
    ("declare", "^"),
    ("defaults", "including excluding"),
    ("deferred", "initially s:x s:all"),
    ("definer", "security"),
    ("delete", "^ ) ( explain analyze verbose for do then also instead x>from as>from d:on d:or d:before d:after d:of \
        g:grant g:revoke g:,"),
    ("delimiter", "p:x p:with p:csv p:header p:stdin p:stdout"),
    ("detach", "a:x a:,"),
    ("dictionary", "search"),
    ("disable", "a:x a:,"),
    ("discard", "^"),
    ("document", "is"),
    ("domain", "@object"),
    ("drop", "^ a:x a:, d:commit"),
    ("each", "d:for"),
    ("enable", "a:x a:,"),
    ("encrypted", "d:*>password"),
    ("enum", "d:as"),
    ("escape", "x>'"),
    ("event", "d:*>trigger c:*>trigger"),
    ("exclude", "w:x w:row w:following w:preceding d:*>using"),
    ("excluding", "d:x d:all d:defaults d:constraints d:indexes d:comments d:identity"),
    ("exclusive", "s:access s:row s:in s:update"),
    ("execute", "^ explain analyze verbose d:x d:row d:statement d:as g:grant g:revoke g:,"),
    ("exists", "*>( where and or not d:if"),
    ("explain", "^"),
    ("expression", "a:drop"),
    ("extension", "@object"),
    ("filter", ")>("),
    ("first", "nulls fetch"),
    ("following", "w:x w:unbounded"),
    ("force", "a:x a:, a:no p:x p:csv"),
    ("forward", "fetch move"),
    ("function", "@object d:execute"),
    ("functions", "all g:on"),
    ("generated", "d:x d:null d:add d:set d:key d:unique d:including d:excluding"),
    ("granted", "g:x"),
    ("grouping", "by>sets"),
    ("groups", "w:x w:("),
    ("handler", "d:x d:inline"),
    ("header", "p:x p:with p:csv p:stdin p:stdout"),
    ("hold", "s:with s:without"),
    ("identity", "d:as d:restart a:drop replica including excluding"),
    ("if", "d:*>exists d:*>not"),
    ("immediate", "initially s:x s:all"),
    ("immutable", "@option"),
    ("import", "^"),
    ("include", "d:x"),
    ("including", "d:x d:all d:defaults d:constraints d:indexes d:comments d:identity"),
    ("increment", "d:x"),
    ("index", "@object d:unique d:using reindex"),
    ("indexes", "including excluding"),
    ("inherit", "a:x a:no"),
    ("inherits", "d:x"),
    ("inline", "d:x"),
    ("input", "d:null"),
    ("insensitive", "s:x"),
    ("insert", "^ ) ( explain analyze verbose for do then also instead x>into as>into d:on d:or d:before d:after d:of \
        g:grant g:revoke g:,"),
    ("instead", "do d:x"),
    ("interval", "*>'"),
    ("invoker", "security"),
    ("isolation", "s:transaction s:begin s:work"),
    ("join", "x left right full inner outer cross natural"),
    ("key", "primary foreign no for"),
    ("label", "security"),
    ("language", "@option do"),
    ("large", "*>object"),
    ("last", "nulls fetch"),
    ("leakproof", "@option d:not"),
    ("level", "isolation row"),
    ("like", "x not"),
    ("ilike", "x not"),
    ("listen", "^"),
    ("load", "^"),
    ("local", "s:set at d:with"),
    ("lock", "^"),
    ("locked", "skip"),
    ("logged", "a:set"),
    ("maintain", "g:grant g:revoke g:,"),
    ("mapping", "d:user c:user"),
    ("match", "d:x"),
    ("matched", "m:when m:not"),
    ("materialized", "d:create d:alter d:drop d:refresh c:on as>( not>("),
    ("maxvalue", "d:x d:( d:, no"),
    ("merge", "^ ( explain analyze verbose"),
    ("method", "access"),
    ("minvalue", "d:x d:( d:, no"),
    ("mode", "s:exclusive s:share"),
    ("move", "^"),
    ("new", "d:*>table"),
    ("next", "fetch"),
    ("no", "for>key d:x with>data d:delete>action d:update>action s:x s:and w:exclude"),
    ("not", "as>materialized"),
    ("nothing", "do instead identity"),
    ("notify", "^"),
    ("nowait", "x update share s:mode"),
    ("nulls", "x>first x>last asc>first asc>last desc>first desc>last d:x>not d:x>distinct d:unique>not \
        d:unique>distinct"),
    ("object", "large"),
    ("of", "partition update share instead current d:x"),
    ("old", "d:*>table"),
    ("on", "d:as"),
    ("operator", "@object"),
    ("option", "grant admin check"),
    ("options", "d:x>("),
    ("ordinality", "with"),
    ("others", "w:no"),
    ("over", ")"),
    ("overlaps", "x"),
    ("overriding", "x>system x>user"),
    ("owned", "d:x d:drop reassign"),
    ("owner", "a:x a:,"),
    ("parallel", "@option"),
    ("parser", "search"),
    ("partition", "over( as( *>by d:*>of a:attach a:detach"),
    ("password", "d:*>'"),
    ("policy", "@object"),
    ("preceding", "w:x w:unbounded"),
    ("prepare", "^ deallocate"),
    ("prepared", "commit rollback"),
    ("preserve", "d:commit"),
    ("prior", "fetch move"),
    ("privileges", "d:default all"),
    ("procedure", "@object d:execute"),
    ("procedures", "all"),
    ("program", "p:from p:to"),
    ("publication", "@object d:x"),
    ("quote", "p:x p:csv p:header p:force"),
    ("range", "w:x w:( d:by d:as"),
    ("read", "s:repeatable s:*>only s:*>write s:*>committed s:*>uncommitted"),
    ("reassign", "^"),
    ("recursive", "with d:create d:replace"),
    ("referencing", "d:x"),
    ("refresh", "^ a:x"),
    ("reindex", "^"),
    ("relative", "fetch move"),
    ("release", "^"),
    ("rename", "a:x"),
    ("repeatable", "s:level x>("),
    ("replace", "d:or"),
    ("replica", "a:x>identity a:enable"),
    ("reset", "^ a:x"),
    ("restart", "d:x"),
    ("restrict", "d:x d:identity delete update g:x"),
    ("return", "@option"),
    ("returns", "d:x"),
    ("revoke", "^ d:x"),
    ("role", "@object s:set s:reset d:in"),
    ("rollback", "^"),
    ("rollup", "by sets("),
    ("routine", "@object"),
    ("row", "d:each w:current first next s:in *>level"),
    ("rows", "1 first next w:x w:( d:delete d:preserve @option"),
    ("rule", "@object"),
    ("savepoint", "^ s:to release"),
    ("schema", "@object d:in g:in a:set import reindex"),
    ("schemas", "g:on"),
    ("scroll", "s:x s:no"),
    ("search", "text"),
    ("security", "^ level @option"),
    ("select", "as"),
    ("sequence", "@object d:temp d:temporary"),
    ("sequences", "all g:on"),
    ("serializable", "s:level"),
    ("server", "@object d:x"),
    ("session", "s:set s:reset"),
    ("set", "^ x update d:delete a:,"),
    ("setof", "d:returns"),
    ("sets", "grouping"),
    ("share", "for key s:in s:access s:row"),
    ("show", "^"),
    ("similar", "x not"),
    ("simple", "d:match"),
    ("skip", "*>locked"),
    ("stable", "@option"),
    ("start", "^ d:x"),
    ("statement", "d:each"),
    ("statistics", "@object a:set including excluding"),
    ("stdin", "p:from"),
    ("stdout", "p:to"),
    ("storage", "d:x a:set including excluding"),
    ("stored", "d:)"),
    ("strict", "@option"),
    ("subscription", "@object"),
    ("system", "overriding d:alter reindex"),
    ("table", "as"),
    ("tables", "all g:on"),
    ("tablespace", "@object d:x a:set"),
    ("temp", "d:create d:replace discard into"),
    ("template", "search"),
    ("temporary", "d:create d:replace discard into g:grant g:,"),
    ("text", "d:*>search c:*>search"),
    ("ties", "with w:exclude"),
    ("time", "*>' with>zone without>zone at>zone s:set>zone s:show>zone"),
    ("timestamp", "*>'"),
    ("transaction", "s:begin s:start s:set s:commit s:rollback s:abort s:end s:prepare s:as"),
    ("trigger", "@object d:event c:event d:constraint a:enable a:disable g:grant g:revoke g:,"),
    ("truncate", "^ d:or d:before d:after g:grant g:revoke g:,"),
    ("trusted", "d:create"),
    ("type", "@object a:x a:data"),
    ("types", "g:on"),
    ("uescape", "x>'"),
    ("unbounded", "w:between w:and w:rows w:range w:groups"),
    ("uncommitted", "read"),
    ("unknown", "is"),
    ("unlisten", "^"),
    ("unlogged", "d:create a:set into"),
    ("until", "valid"),
    ("update", "^ ) ( explain analyze verbose for do then also instead no key as>only share s:as d:as d:on d:or \
        d:before d:after d:of g:grant g:revoke g:,"),
    ("usage", "g:grant g:revoke g:,"),
    ("vacuum", "^"),
    ("valid", "a:not d:*>until"),
    ("validate", "a:x a:,"),
    ("value", "a:add>' a:add>if a:rename>' system overriding"),
    ("values", "^ x ( default insert as>( value"),
    ("verbose", "explain analyze"),
    ("version", "d:x>'"),
    ("view", "@object d:materialized d:temp d:temporary d:recursive c:materialized"),
    ("virtual", "d:)"),
    ("volatile", "@option"),
    ("with", "as"),
    ("within", ")>group"),
    ("without", "x>time s:x>hold s:cursor>hold a:x>cluster"),
    ("work", "s:begin s:commit s:rollback s:abort"),
    ("wrapper", "data"),
    ("write", "read"),
    ("zone", "time"),
];

/// Where the kind of an object is named.
const OBJECT: &str = "d:create d:alter d:drop d:replace c:on g:on";

/// Where the options of a function are. They stand in any order.
const OPTION: &str =
    "d:x d:immutable d:stable d:volatile d:strict d:leakproof d:definer d:invoker d:input";

/// What kind of statement it is, by its first word. A column may be named `role`, and `SET role` changes the role only
/// in a statement of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Topic {
    /// It reads or changes rows.
    #[default]
    Query,
    /// `m`
    Merge,
    /// `d`: it changes the catalog.
    Define,
    /// `a`, and all rules for `d` count too.
    Alter,
    /// `c`
    Comment,
    /// `g`
    Grant,
    /// `s`: it is about the session, a transaction, a cursor or a lock.
    Session,
    /// `p`
    Copy,
}

impl Topic {
    pub const ALL: [Self; 8] = [
        Self::Query,
        Self::Merge,
        Self::Define,
        Self::Alter,
        Self::Comment,
        Self::Grant,
        Self::Session,
        Self::Copy,
    ];

    pub fn of(first: &str) -> Self {
        match first {
            "merge" => Self::Merge,
            "create" | "drop" | "truncate" | "refresh" | "import" | "reassign" | "reindex" => {
                Self::Define
            }
            "alter" => Self::Alter,
            "comment" | "security" => Self::Comment,
            "grant" | "revoke" => Self::Grant,
            "set" | "show" | "reset" | "begin" | "start" | "commit" | "end" | "rollback"
            | "abort" | "prepare" | "declare" | "fetch" | "move" | "lock" | "release" => {
                Self::Session
            }
            "copy" => Self::Copy,
            _ => Self::Query,
        }
    }
}

/// What stands in front of a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Behind {
    /// Nothing of the same statement.
    #[default]
    Start,
    /// A name, or a value of any other kind.
    Name,
    Close,
    Number,
    Comma,
    Dot,
    Operator,
    Keyword(Id),
}

/// A word of the lists above, by its place in them.
pub(super) type Id = u16;

/// What is around a word.
pub(super) struct Place<'a> {
    pub topic: Topic,
    /// Inside of `OVER (…)`.
    pub window: bool,
    pub behind: Behind,
    /// A parenthesis was opened behind `behind`.
    pub opened: bool,
    /// The rest of the line.
    pub after: &'a str,
}

struct Rule {
    topic: Option<Topic>,
    window: bool,
    behind: Wanted,
    before: Option<&'static str>,
}

enum Wanted {
    Anything,
    Start,
    Value,
    Close,
    Number,
    Comma,
    /// A parenthesis that calls no function.
    Opened,
    Keyword(Id),
    OpenedBy(Id),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Reserved,
    Function,
    Other,
}

struct Word {
    text: &'static str,
    class: Class,
    rules: Vec<Rule>,
}

struct Words {
    ids: HashMap<&'static str, Id>,
    words: Vec<Word>,
}

static WORDS: LazyLock<Words> = LazyLock::new(Words::read);

/// The longest keyword has 17 letters.
const LONGEST: usize = 24;

/// The word if it is a keyword here.
pub(super) fn keyword(word: &str, place: &Place) -> Option<(Id, &'static str)> {
    let mut lower = [0; LONGEST];
    let lower = lower.get_mut(..word.len())?;
    lower.copy_from_slice(word.as_bytes());
    lower.make_ascii_lowercase();
    let id = *WORDS.ids.get(std::str::from_utf8(lower).ok()?)?;
    let word = WORDS.words.get(usize::from(id))?;
    word.is_keyword(place).then_some((id, word.text))
}

pub(super) fn text(id: Id) -> &'static str {
    WORDS
        .words
        .get(usize::from(id))
        .map_or("", |word| word.text)
}

impl Words {
    fn read() -> Self {
        let mut words: Vec<Word> = Vec::new();
        let mut ids = HashMap::new();
        let lists = [(RESERVED, Class::Reserved), (FUNCTIONS, Class::Function)];
        let all = lists
            .into_iter()
            .flat_map(|(list, class)| list.split_whitespace().map(move |word| (word, class)))
            .chain(RULES.iter().map(|(word, _)| (*word, Class::Other)));
        for (text, class) in all {
            ids.entry(text).or_insert_with(|| {
                words.push(Word {
                    text,
                    class,
                    rules: Vec::new(),
                });
                (words.len() - 1) as Id
            });
        }
        for (word, places) in RULES {
            let rules = places_of(places).filter_map(|place| Rule::read(place, &ids));
            if let Some(word) = ids.get(word).and_then(|id| words.get_mut(usize::from(*id))) {
                word.rules = rules.collect();
            }
        }
        Self { ids, words }
    }
}

fn places_of(places: &'static str) -> impl Iterator<Item = &'static str> {
    places.split_whitespace().flat_map(|place| {
        match place {
            "@object" => OBJECT,
            "@option" => OPTION,
            _ => place,
        }
        .split_whitespace()
    })
}

impl Word {
    fn is_keyword(&self, place: &Place) -> bool {
        let next = place.after.trim_start_matches([' ', '\t']);
        if place.behind == Behind::Dot {
            return false;
        }
        let behind_as =
            !place.opened && matches!(place.behind, Behind::Keyword(id) if text(id) == "as");
        match self.class {
            Class::Reserved if !behind_as => return true,
            Class::Function if !behind_as && !next.starts_with('(') => return true,
            // `values.id` is a column of a table with that name.
            Class::Other if next.starts_with('.') => return false,
            _ => {}
        }
        self.rules.iter().any(|rule| rule.fits(place, next))
    }
}

impl Rule {
    /// Nothing for a rule that names no word of the lists, which a test rules out.
    fn read(place: &'static str, ids: &HashMap<&str, Id>) -> Option<Self> {
        let (topic, place) = match place.split_once(':') {
            Some((topic, place)) => (Some(topic), place),
            None => (None, place),
        };
        let (behind, before) = match place.split_once('>') {
            Some((behind, before)) => (behind, Some(before)),
            None => (place, None),
        };
        let window = topic == Some("w");
        let topic = match topic {
            None | Some("w") => None,
            Some("m") => Some(Topic::Merge),
            Some("d") => Some(Topic::Define),
            Some("a") => Some(Topic::Alter),
            Some("c") => Some(Topic::Comment),
            Some("g") => Some(Topic::Grant),
            Some("s") => Some(Topic::Session),
            Some("p") => Some(Topic::Copy),
            Some(_) => return None,
        };
        let behind = match behind {
            "*" => Wanted::Anything,
            "^" => Wanted::Start,
            "x" => Wanted::Value,
            ")" => Wanted::Close,
            "1" => Wanted::Number,
            "," => Wanted::Comma,
            "(" => Wanted::Opened,
            word => match word.strip_suffix('(') {
                Some(word) => Wanted::OpenedBy(*ids.get(word)?),
                None => Wanted::Keyword(*ids.get(word)?),
            },
        };
        Some(Self {
            topic,
            window,
            behind,
            before,
        })
    }

    fn fits(&self, place: &Place, next: &str) -> bool {
        let topic = match self.topic {
            Some(Topic::Define) => matches!(place.topic, Topic::Define | Topic::Alter),
            Some(topic) => topic == place.topic,
            None => true,
        };
        topic
            && (place.window || !self.window)
            && self.behind.is(place)
            && self.before.is_none_or(|before| comes(next, before))
    }
}

impl Wanted {
    fn is(&self, place: &Place) -> bool {
        match (self, place.behind) {
            (Self::Anything, _) => true,
            (Self::Opened, Behind::Name | Behind::Close) => false,
            (Self::Opened, _) => place.opened,
            (Self::OpenedBy(wanted), Behind::Keyword(id)) => place.opened && *wanted == id,
            _ if place.opened => false,
            (Self::Keyword(wanted), Behind::Keyword(id)) => *wanted == id,
            (Self::Start, Behind::Start)
            | (Self::Value, Behind::Name | Behind::Close | Behind::Number)
            | (Self::Close, Behind::Close)
            | (Self::Number, Behind::Number)
            | (Self::Comma, Behind::Comma) => true,
            _ => false,
        }
    }
}

/// Whether the text starts with this sign or word.
fn comes(text: &str, wanted: &str) -> bool {
    let (Some(start), rest) = (text.get(..wanted.len()), text.get(wanted.len()..)) else {
        return false;
    };
    let whole = !wanted.ends_with(|last: char| last.is_ascii_alphabetic())
        || !rest.is_some_and(|rest| {
            rest.starts_with(|next: char| {
                next.is_ascii_alphanumeric() || matches!(next, '_' | '$' | '.') || !next.is_ascii()
            })
        });
    whole && start.eq_ignore_ascii_case(wanted)
}

#[cfg(test)]
mod tests {
    use pg_query::protobuf::KeywordKind;

    use super::*;

    fn kind(word: &str) -> KeywordKind {
        let token = pg_query::scan(word).unwrap().tokens[0];
        KeywordKind::try_from(token.keyword_kind).unwrap()
    }

    #[test]
    fn postgresql_agrees_with_the_lists() {
        for word in RESERVED.split_whitespace() {
            assert_eq!(kind(word), KeywordKind::ReservedKeyword, "{word}");
        }
        for word in FUNCTIONS.split_whitespace() {
            assert_eq!(kind(word), KeywordKind::TypeFuncNameKeyword, "{word}");
        }
        // Names of privileges, which stand in one row with keywords such as `SELECT`.
        let privileges = ["connect", "maintain", "usage"];
        for (word, _) in RULES {
            assert_eq!(
                kind(word) == KeywordKind::NoKeyword,
                privileges.contains(word),
                "{word}"
            );
            assert!(word.len() < LONGEST);
        }
    }

    #[test]
    fn every_rule_can_be_read() {
        for (word, places) in RULES {
            for place in places_of(places) {
                let rule = Rule::read(place, &WORDS.ids);
                assert!(rule.is_some(), "{word}: {place}");
            }
        }
        let mut words: Vec<_> = RULES.iter().map(|(word, _)| word).collect();
        words.sort_unstable();
        words.dedup();
        assert_eq!(words.len(), RULES.len(), "a word is there twice");
    }
}
