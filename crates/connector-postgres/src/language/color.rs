//! The colors of SQL, line by line.
//!
//! Strings and comments end where [`Scanner`] says, so the colors and the borders of statements never disagree. Which
//! words are keywords is in [`words`](super::words).

use std::sync::Arc;

use tandem_connector_api::{LineState, Syntax, TextRange};

use super::scan::{Kind, Open, Rules, Scanner};
use super::split::BYTE_ORDER_MARK;
use super::words::{self, Behind, Id, Place, Topic};

/// A list in parentheses that has words of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum List {
    #[default]
    None,
    /// `OVER (…)`
    Window,
    /// `EXPLAIN (…)`. PostgreSQL's grammar does not know these words, each command reads them itself.
    Options,
}

/// What the text before a place says about the words behind it. All of it is in [`LineState`] at the end of a line.
#[derive(Clone, Copy, Debug, Default)]
struct Reader {
    topic: Topic,
    behind: Behind,
    /// A parenthesis was opened behind `behind`.
    opened: bool,
    list: List,
    /// How many parentheses are open since the list began, its own included.
    depth: u8,
}

pub(super) fn color(
    line: &str,
    above: &LineState,
    found: &mut Vec<(TextRange, Syntax)>,
) -> LineState {
    let (mut reader, open) = read(above);
    let mut scanner = Scanner::inside(line, open);
    if *above == LineState::default() && line.starts_with(BYTE_ORDER_MARK) {
        scanner.skip_to(BYTE_ORDER_MARK.len());
    }
    for token in scanner.by_ref() {
        let text = &line[token.start..token.end];
        let syntax = match token.kind {
            Kind::Comment => Some(Syntax::Comment),
            Kind::Text => {
                reader.goes_on(Behind::Name);
                Some(Syntax::String)
            }
            Kind::Number => {
                reader.goes_on(Behind::Number);
                Some(Syntax::Number)
            }
            Kind::Word => reader
                .word(text, &line[token.end..])
                .then_some(Syntax::Keyword),
            Kind::Quoted => {
                reader.goes_on(Behind::Name);
                None
            }
            Kind::Open => {
                reader.open();
                None
            }
            Kind::Close => {
                reader.close();
                None
            }
            Kind::Semicolon => {
                reader = Reader::default();
                None
            }
            Kind::Dot => {
                reader.goes_on(Behind::Dot);
                None
            }
            Kind::Backslash | Kind::Other => {
                reader.sign(text);
                None
            }
        };
        if let Some(syntax) = syntax {
            found.push((TextRange::new(token.start, token.end), syntax));
        }
    }
    write(&reader, scanner.open())
}

impl Reader {
    fn goes_on(&mut self, behind: Behind) {
        self.behind = behind;
        self.opened = false;
    }

    /// True if the word is a keyword.
    fn word(&mut self, word: &str, after: &str) -> bool {
        // `EXPLAIN (SELECT 1)` is no list of options.
        if self.list == List::Options
            && self.depth == 1
            && (self.opened || self.behind == Behind::Comma)
            && !word.eq_ignore_ascii_case("select")
        {
            self.goes_on(Behind::Operator);
            return true;
        }
        let place = Place {
            topic: self.topic,
            window: self.list == List::Window,
            behind: self.behind,
            opened: self.opened,
            after,
        };
        let Some((id, word)) = words::keyword(word, &place) else {
            self.goes_on(Behind::Name);
            return false;
        };
        let first = self.behind == Behind::Start && !self.opened;
        let behind = match self.behind {
            Behind::Keyword(id) => words::text(id),
            _ => "",
        };
        match word {
            _ if first => self.topic = Topic::of(word),
            "grant" | "revoke" => self.topic = Topic::Grant,
            // What stands behind it is a query, whatever it is for.
            "select" if self.opened || behind == "as" => {
                self.topic = Topic::Query;
                if self.list == List::Options {
                    self.list = List::None;
                }
            }
            // `WINDOW w AS (…)`
            "partition" | "order" if self.opened && behind == "as" => {
                self.list = List::Window;
                self.depth = 1;
            }
            _ => {}
        }
        let columns = word == "set"
            && !first
            && matches!(self.topic, Topic::Query | Topic::Merge | Topic::Session);
        self.goes_on(match word {
            // Columns stand behind it.
            _ if columns => Behind::Comma,
            "atomic" => Behind::Start,
            _ => Behind::Keyword(id),
        });
        true
    }

    fn open(&mut self) {
        if self.list != List::None {
            self.depth = self.depth.saturating_add(1);
        } else if let Behind::Keyword(id) = self.behind
            && !self.opened
        {
            self.list = match (words::text(id), self.topic) {
                ("over", _) => List::Window,
                ("explain" | "vacuum" | "analyze" | "analyse" | "cluster" | "reindex", _)
                | ("with" | "stdin" | "stdout", Topic::Copy) => List::Options,
                _ => List::None,
            };
            self.depth = 1;
        }
        self.opened = true;
    }

    fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        let ended = self.depth == 0 && self.list == List::Options;
        if self.depth == 0 {
            self.list = List::None;
        }
        // The statement to explain follows.
        self.goes_on(match self.topic {
            Topic::Query | Topic::Define if ended => Behind::Start,
            _ => Behind::Close,
        });
    }

    fn sign(&mut self, sign: &str) {
        let value =
            !self.opened && matches!(self.behind, Behind::Name | Behind::Close | Behind::Number);
        self.goes_on(match sign {
            "," => Behind::Comma,
            "]" => Behind::Name,
            // All columns, or a product.
            "*" if !value => Behind::Name,
            _ => Behind::Operator,
        });
    }
}

// The bits of `LineState::code`, each with the first one and how many there are.
const BEHIND: (u32, u32) = (0, 16);
const OPENED: (u32, u32) = (16, 1);
const TOPIC: (u32, u32) = (17, 3);
const LIST: (u32, u32) = (20, 2);
const DEPTH: (u32, u32) = (22, 8);
const INSIDE: (u32, u32) = (30, 4);
const COMMENTS: (u32, u32) = (34, 29);
/// Always there. So only the first line has the default above it.
const NOT_FIRST: (u32, u32) = (63, 1);

const FIRST_KEYWORD: Id = 16;

fn get(code: u64, (at, bits): (u32, u32)) -> u64 {
    (code >> at) & ((1 << bits) - 1)
}

fn read(state: &LineState) -> (Reader, Open<'_>) {
    let code = state.code;
    let behind = match get(code, BEHIND) as Id {
        0 => Behind::Start,
        1 => Behind::Name,
        2 => Behind::Close,
        3 => Behind::Number,
        4 => Behind::Comma,
        5 => Behind::Dot,
        id if id >= FIRST_KEYWORD => Behind::Keyword(id - FIRST_KEYWORD),
        _ => Behind::Operator,
    };
    let reader = Reader {
        topic: Topic::ALL[get(code, TOPIC) as usize],
        behind,
        opened: get(code, OPENED) == 1,
        list: match get(code, LIST) {
            1 => List::Window,
            2 => List::Options,
            _ => List::None,
        },
        depth: get(code, DEPTH) as u8,
    };
    let open = match get(code, INSIDE) {
        1 => Open::Text(Rules::Plain),
        2 => Open::Text(Rules::Escaped),
        3 => Open::Text(Rules::Bits),
        4 => Open::Before(Rules::Escaped),
        5 => Open::Before(Rules::Bits),
        6 => Open::Quoted,
        7 => Open::Comment(get(code, COMMENTS) as usize),
        8 => state.until.as_deref().map_or(Open::Nothing, Open::Dollar),
        _ => Open::Nothing,
    };
    (reader, open)
}

fn write(reader: &Reader, open: Open) -> LineState {
    let behind = match reader.behind {
        Behind::Start => 0,
        Behind::Name => 1,
        Behind::Close => 2,
        Behind::Number => 3,
        Behind::Comma => 4,
        Behind::Dot => 5,
        Behind::Operator => 6,
        Behind::Keyword(id) => FIRST_KEYWORD + id,
    };
    let list = match reader.list {
        List::None => 0,
        List::Window => 1,
        List::Options => 2,
    };
    let (inside, comments, until) = match open {
        // The rest of a plain string is a string of its own, with the same rules.
        Open::Nothing | Open::Before(Rules::Plain) => (0, 0, None),
        Open::Text(Rules::Plain) => (1, 0, None),
        Open::Text(Rules::Escaped) => (2, 0, None),
        Open::Text(Rules::Bits) => (3, 0, None),
        Open::Before(Rules::Escaped) => (4, 0, None),
        Open::Before(Rules::Bits) => (5, 0, None),
        Open::Quoted => (6, 0, None),
        Open::Comment(depth) => (7, (depth as u64).min((1 << COMMENTS.1) - 1), None),
        Open::Dollar(tag) => (8, 0, Some(Arc::from(tag))),
    };
    let fields = [
        (BEHIND, u64::from(behind)),
        (OPENED, u64::from(reader.opened)),
        (TOPIC, reader.topic as u64),
        (LIST, list),
        (DEPTH, u64::from(reader.depth)),
        (INSIDE, inside),
        (COMMENTS, comments),
        (NOT_FIRST, 1),
    ];
    LineState {
        code: fields
            .into_iter()
            .fold(0, |code, ((at, _), value)| code | (value << at)),
        until,
    }
}
