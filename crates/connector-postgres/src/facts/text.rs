//! What the text of a statement says before the server is asked anything.

use pg_query::protobuf::Token;

use crate::language::tokens;

/// Why nobody can say what the statement does, in our own words.
///
/// - **It is no query.** The server would not print anything that helps, and some of them, such as `SET TRANSACTION`,
///   have to come before any query of their transaction. Ours would be one.
/// - **A name has a strange character in it.** This is a second wall. A tree holds names without quotes, where brackets,
///   braces, backslashes and control characters have a meaning. The reader of the tree withstands them, and all the
///   same no such statement is judged.
/// - **PostgreSQL's own scanner does not reach the end of it,** or nobody lets it try, see `language/parser.rs`.
///
/// Call it away from the threads that serve connections. It waits for everybody who asked that thread before.
pub(super) fn doubt(text: &str) -> Option<&'static str> {
    let Some(tokens) = tokens(text) else {
        return Some("a text that is too long, or that PostgreSQL 18 does not read to its end");
    };
    let mut tokens = tokens.iter().map(|token| {
        let place = usize::try_from(token.start)
            .ok()
            .zip(token.end.try_into().ok());
        let word = place.and_then(|(start, end)| text.get(start..end));
        (token.token(), word)
    });
    if tokens.clone().any(|(token, word)| is_strange(token, word)) {
        return Some("a quoted name with a bracket, a backslash or a control character");
    }
    let first = tokens.find(|(token, _)| !matches!(token, Token::SqlComment | Token::CComment));
    if !first.is_some_and(|(token, _)| begins_query(token)) {
        return Some("a statement that is no query");
    }
    None
}

fn is_strange(token: Token, word: Option<&str>) -> bool {
    let has_meaning = |letter: char| "[]{}\\".contains(letter) || letter < ' ';
    match (token, word) {
        // `U&"…"` can spell any of them with four digits.
        (Token::Uident, _) | (_, None) => true,
        (_, Some(word)) => word.starts_with('"') && word.contains(has_meaning),
    }
}

/// Everything that a query can begin with, and nothing else begins with any of them.
fn begins_query(token: Token) -> bool {
    matches!(
        token,
        Token::Select
            | Token::Values
            | Token::Table
            | Token::With
            | Token::Ascii40 // a parenthesis
            | Token::Insert
            | Token::Update
            | Token::DeleteP
            | Token::Merge
    )
}
