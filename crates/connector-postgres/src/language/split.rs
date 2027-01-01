//! Finds the statements of a text, and where a cursor means which of them.
//!
//! Borders are where `psql` would send something off. It differs on purpose in two places:
//! - An open parenthesis holds a semicolon only in statements that can contain one. To `psql` everything behind a
//!   forgotten `)` is one statement. In an editor, half-written statements are normal, and those below must still run.
//! - In a function body, `begin`, `case` and `end` can also be names.

use tandem_connector_api::{StatementSpan, TextRange};

use super::scan::{Kind, Scanner, Token};

/// Stands at the start of some files. An editor does not show it, and to the server it is part of a name.
pub(super) const BYTE_ORDER_MARK: &str = "\u{feff}";

/// All the space there is inside one line.
const BLANKS: [char; 5] = [' ', '\t', '\r', '\u{b}', '\u{c}'];

/// `psql` commands that send the statement in front of them, as a semicolon does.
const SENDING: [&str; 7] = ["g", "gx", "gset", "gexec", "gdesc", "crosstabview", "watch"];

enum Part {
    /// Not in a statement: a comment, or a semicolon behind nothing.
    Loose {
        start: usize,
        end: usize,
        comment: bool,
    },
    Statement {
        start: usize,
        end: usize,
        /// `end`, and the semicolon or what else belongs to the statement without being sent.
        tail: usize,
        /// Whether something ends it. Otherwise it goes on until the end of the text.
        ended: bool,
    },
}

pub(super) fn split(text: &str) -> Vec<StatementSpan> {
    spans(text, &parts(text))
}

fn parts(text: &str) -> Vec<Part> {
    let mut scanner = Scanner::new(text);
    if text.starts_with(BYTE_ORDER_MARK) {
        scanner.skip_to(BYTE_ORDER_MARK.len());
    }
    let mut parts = Vec::new();
    let mut open: Option<Draft> = None;
    // So that the text is not searched to its end again and again.
    let mut more_data = true;

    while let Some(token) = scanner.next() {
        let Some(draft) = &mut open else {
            match token.kind {
                Kind::Comment | Kind::Semicolon if token.finished => parts.push(Part::Loose {
                    start: token.start,
                    end: token.end,
                    comment: token.kind == Kind::Comment,
                }),
                Kind::Backslash => {
                    let end = end_of_command(text, token.start);
                    scanner.skip_to(end);
                    parts.push(Part::Statement {
                        start: token.start,
                        end,
                        tail: end,
                        ended: true,
                    });
                }
                _ => {
                    let mut draft = Draft::new(take_hint(text, &mut parts).unwrap_or(token.start));
                    draft.take(text, &token);
                    open = Some(draft);
                }
            }
            continue;
        };
        let end = match token.kind {
            Kind::Semicolon if !draft.holds_semicolons() => {
                let mut tail = token.end;
                let rest = text[tail..].trim_start_matches(BLANKS);
                if draft.opening == Opening::CopyFromStdin && more_data && rest.starts_with('\n') {
                    more_data = match end_of_data(rest) {
                        Some(end) => {
                            tail = text.len() - rest.len() + end;
                            scanner.skip_to(tail);
                            true
                        }
                        None => false,
                    };
                }
                Some((draft.end, tail))
            }
            Kind::Backslash => match &text[token.end..] {
                // `psql` sends these as they are, without the backslash.
                rest if rest.starts_with([';', ':']) => {
                    let end = token.end + 1;
                    scanner.skip_to(end);
                    draft.take(text, &Token { end, ..token });
                    None
                }
                rest if SENDING.contains(&first_word(rest)) => {
                    let end = end_of_command(text, token.start);
                    scanner.skip_to(end);
                    Some((end, end))
                }
                _ => {
                    draft.take(text, &token);
                    None
                }
            },
            _ => {
                draft.take(text, &token);
                None
            }
        };
        if let Some((end, tail)) = end {
            parts.push(Part::Statement {
                start: draft.start,
                end,
                tail,
                ended: true,
            });
            open = None;
        }
    }
    if let Some(draft) = open {
        parts.push(Part::Statement {
            start: draft.start,
            end: draft.end,
            tail: draft.end,
            ended: false,
        });
        parts.extend(draft.comments.iter().map(|&(start, end)| Part::Loose {
            start,
            end,
            comment: true,
        }));
    }
    parts
}

/// A statement that is being read.
struct Draft {
    start: usize,
    /// Behind its last token that is not a comment.
    end: usize,
    /// Those behind `end`.
    comments: Vec<(usize, usize)>,
    opening: Opening,
    /// How many parentheses are open.
    depth: usize,
    /// How many `BEGIN` and `CASE` are open in the body of a function.
    blocks: usize,
    before: Before,
}

/// What the first words say about semicolons. In the grammars of 15 to 19 they stand in two places: between the
/// statements of a function body, and in the parentheses of a rule.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opening {
    Nothing,
    Create,
    CreateOr,
    CreateOrReplace,
    Routine,
    Rule,
    Copy,
    CopyFrom,
    CopyFromStdin,
    Other,
}

impl Opening {
    fn then(self, word: &str) -> Self {
        let is = |keyword: &str| word.eq_ignore_ascii_case(keyword);
        match self {
            Self::Nothing if is("create") => Self::Create,
            Self::Nothing if is("copy") => Self::Copy,
            Self::Create if is("or") => Self::CreateOr,
            Self::CreateOr if is("replace") => Self::CreateOrReplace,
            Self::Create | Self::CreateOrReplace if is("function") || is("procedure") => {
                Self::Routine
            }
            Self::Create | Self::CreateOrReplace if is("rule") => Self::Rule,
            Self::Copy if is("from") => Self::CopyFrom,
            // To PostgreSQL the two are the same word here.
            Self::CopyFrom if is("stdin") || is("stdout") => Self::CopyFromStdin,
            Self::Routine | Self::Rule | Self::Copy | Self::CopyFromStdin => self,
            _ => Self::Other,
        }
    }
}

/// The token in front, as far as it changes what the next one means.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Before {
    /// The next word is a name.
    Naming,
    Semicolon,
    /// An `END` that closes the body, or a column called `end`. A semicolon decides, and is wrong about
    /// `BEGIN ATOMIC SELECT 1 end; …`, as `psql` is.
    LastEnd,
    Other,
}

impl Draft {
    fn new(start: usize) -> Self {
        Self {
            start,
            end: start,
            comments: Vec::new(),
            opening: Opening::Nothing,
            depth: 0,
            blocks: 0,
            before: Before::Other,
        }
    }

    fn holds_semicolons(&self) -> bool {
        match self.opening {
            Opening::Routine => self.blocks > 0 && self.before != Before::LastEnd,
            Opening::Rule => self.depth > 0,
            _ => false,
        }
    }

    fn take(&mut self, text: &str, token: &Token) {
        if token.kind == Kind::Comment && token.finished {
            self.comments.push((token.start, token.end));
            return;
        }
        self.comments.clear();
        self.end = token.end;
        let before = self.before;
        self.before = Before::Other;
        match token.kind {
            Kind::Open => self.depth += 1,
            Kind::Close => self.depth = self.depth.saturating_sub(1),
            Kind::Dot => self.before = Before::Naming,
            Kind::Semicolon => self.before = Before::Semicolon,
            Kind::Word if self.depth == 0 => {
                let word = &text[token.start..token.end];
                let started = self.opening;
                self.opening = started.then(word);
                if self.opening == Opening::Routine {
                    if started != Opening::Routine {
                        // Behind `CREATE FUNCTION`.
                        self.before = Before::Naming;
                    } else if before != Before::Naming {
                        self.before = self.follow_body(word, before);
                    }
                }
            }
            _ => {}
        }
    }

    fn follow_body(&mut self, word: &str, before: Before) -> Before {
        let is = |keyword: &str| word.eq_ignore_ascii_case(keyword);
        if is("begin") || (is("case") && self.blocks > 0) {
            self.blocks += 1;
        } else if is("end") && self.blocks > 1 {
            self.blocks -= 1;
        } else if is("end") && self.blocks == 1 {
            if before == Before::Semicolon {
                self.blocks = 0;
            } else {
                return Before::LastEnd;
            }
        } else if is("as") && self.blocks > 0 {
            return Before::Naming;
        }
        Before::Other
    }
}

/// `/*+ … */` in front of a statement tells the extension `pg_hint_plan` how to plan it. So it has to run with it, unlike
/// other comments. Returns where the hint starts, and takes the comments from there on out of `parts`.
fn take_hint(text: &str, parts: &mut Vec<Part>) -> Option<usize> {
    let is_comment = |part: &&Part| matches!(part, Part::Loose { comment: true, .. });
    let first = parts.len() - parts.iter().rev().take_while(is_comment).count();
    let (index, start) = (first..)
        .zip(&parts[first..])
        .find_map(|(index, part)| match part {
            Part::Loose { start, .. } if text[*start..].starts_with("/*+") => Some((index, *start)),
            _ => None,
        })?;
    parts.truncate(index);
    Some(start)
}

/// The end of the line, without the space in front of it. A `psql` command never goes on behind it.
fn end_of_command(text: &str, start: usize) -> usize {
    let end = line_end(text, start, text.len());
    start + text[start..end].trim_ascii_end().len()
}

/// Where the rows end that follow a `COPY … FROM STDIN;` in the files of `pg_dump`. They are no SQL. `None` if no line
/// says `\.`, as when somebody only wrote the statement.
fn end_of_data(rows: &str) -> Option<usize> {
    rows.match_indices("\n\\.")
        .map(|(at, mark)| at + mark.len())
        .find(|end| {
            let rest = &rows[*end..];
            rest.is_empty() || rest.starts_with('\n') || rest.starts_with("\r\n")
        })
}

fn spans(text: &str, parts: &[Part]) -> Vec<StatementSpan> {
    let mut spans = Vec::new();
    // Comments before this index belong to the statement above.
    let mut free = 0;
    for (index, part) in parts.iter().enumerate() {
        let Part::Statement {
            start,
            end,
            tail,
            ended,
        } = *part
        else {
            continue;
        };
        let mut head = start;
        for part in parts[free..index].iter().rev() {
            match *part {
                Part::Loose {
                    start,
                    end,
                    comment: true,
                } if line_breaks(text, end, head) < 2 => head = start,
                _ => break,
            }
        }

        // What starts on its last line still belongs to it. While no semicolon ends it, so does a comment below, such as
        // a condition somebody has switched off.
        let allowed = if ended { 0 } else { 1 };
        let mut foot = tail;
        free = index + 1;
        while let Some(&Part::Loose { start, end, .. }) = parts.get(free)
            && line_breaks(text, foot, start) <= allowed
        {
            foot = end;
            free += 1;
        }
        let next = parts[free..].iter().find_map(|part| match part {
            Part::Statement { start, .. } => Some(*start),
            _ => None,
        });

        spans.push(StatementSpan {
            range: TextRange::new(start, end),
            reach: TextRange::new(line_start(text, head), last_cursor(text, foot, next)),
        });
    }
    spans
}

/// The last place where a cursor still means the statement that ends at `foot`: behind it on the same line, and on one
/// empty line below. Further away the bracket could be out of sight, and nobody would see what runs.
fn last_cursor(text: &str, foot: usize, next: Option<usize>) -> usize {
    let limit = next.unwrap_or(text.len());
    let end = line_end(text, foot, limit);
    if end == limit {
        // At its first letter, the next statement is meant.
        return next.map_or(end, |next| foot.max(next - 1));
    }
    let below = line_end(text, end + 1, limit);
    let is_line = below < limit || next.is_none();
    if is_line && is_blank(&text[end + 1..below]) {
        below
    } else {
        end
    }
}

/// `at`, or the start of its line if only space is between.
fn line_start(text: &str, at: usize) -> usize {
    let line = text[..at].trim_end_matches(BLANKS);
    if line.is_empty() || line == BYTE_ORDER_MARK {
        0
    } else if line.ends_with('\n') {
        line.len()
    } else {
        at
    }
}

/// Where the line at `from` ends, but not behind `limit`.
fn line_end(text: &str, from: usize, limit: usize) -> usize {
    text[from..limit].find('\n').map_or(limit, |end| from + end)
}

fn line_breaks(text: &str, from: usize, to: usize) -> usize {
    text[from..to].matches('\n').count()
}

fn is_blank(line: &str) -> bool {
    line.trim_start_matches(BLANKS).is_empty()
}

fn first_word(text: &str) -> &str {
    let end = text.find(|c: char| !c.is_ascii_alphabetic());
    &text[..end.unwrap_or(text.len())]
}
