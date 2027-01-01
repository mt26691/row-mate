//! Colors the text by what the language of its source says.
//!
//! The kit asks for the colors of the lines it draws, in every frame. What a line looks like depends on those above it,
//! so for every line we keep what the language said about the one before. After an edit we read on from the line that
//! changed until a line gets the same as it had. That is nearly always the next one. Where a comment opens above
//! 50,000 lines, all of them change: then we read as far as a frame has time for, and the rest in the background.

use gpui_kit::{
    AppContext, Context, HighlightStyle, SharedString, Task, Window,
    component::input::{
        EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, RopeExt,
    },
};
use std::{cell::RefCell, iter, mem, ops::Range, rc::Rc, sync::Arc};
use tandem_core::{Rope, TextRange};
use tandem_runtime::{Language, LineState, Syntax};

/// So many bytes are read between a key and its frame. What is on the screen needs none of them, see
/// [`Reading::colors`]. A longer line is never read there: the kit draws it without colors.
const AT_ONCE: usize = 10_000;

/// So many in the background before the lines on the screen get their new colors.
const IN_BACKGROUND: usize = 256 * 1024;

/// The colors of one editor. Clones are the same ones.
#[derive(Clone)]
pub(super) struct Colors(Rc<RefCell<Reading>>);

impl Colors {
    /// Of an empty text.
    pub fn new(language: Arc<dyn Language>) -> Self {
        Self(Rc::new(RefCell::new(Reading::new(language))))
    }

    /// The kit throws its highlighter away when the whole text is replaced, and asks for a new one.
    pub fn show_in(self, state: &mut EditorState, cx: &mut Context<EditorState>) {
        let factory = move |_: &str| -> Option<Box<dyn InputHighlighter>> {
            self.0.borrow_mut().start_over(&Rope::new());
            Some(Box::new(Highlighter {
                colors: self.clone(),
                in_background: None,
            }))
        };
        state.set_highlighter_factory(Rc::new(factory), cx);
    }
}

#[cfg(test)]
impl Colors {
    pub fn all(&self) -> Vec<(Range<usize>, Syntax)> {
        let reading = self.0.borrow();
        reading.colors(&(0..reading.text.len()))
    }

    /// Those of a text that was opened like that.
    pub fn of(language: Arc<dyn Language>, text: &str) -> Vec<(Range<usize>, Syntax)> {
        let colors = Self::new(language);
        colors.0.borrow_mut().start_over(&text.into());
        colors.all()
    }
}

struct Highlighter {
    colors: Colors,
    /// Dropping it gives it up. What it has read so far stays.
    in_background: Option<Task<()>>,
}

impl Highlighter {
    fn read(&mut self, edits: &[(InputEdit, &Rope)], cx: &mut Context<EditorState>) {
        self.in_background = None;
        let mut reading = self.colors.0.borrow_mut();
        for (edit, text) in edits {
            reading.edited(edit, text);
        }
        reading.read_some(AT_ONCE);
        if reading.next().is_none() {
            return;
        }
        drop(reading);
        let colors = self.colors.clone();
        self.in_background = Some(cx.spawn(async move |state, cx| {
            loop {
                let Some(piece) = colors.0.borrow().next() else {
                    return;
                };
                let first = piece.first;
                let found = cx.background_spawn(async move { piece.read() }).await;
                if colors.0.borrow_mut().take(first, found)
                    && state.update(cx, |_, cx| cx.notify()).is_err()
                {
                    return;
                }
            }
        }));
    }
}

impl InputHighlighter for Highlighter {
    fn language(&self) -> SharedString {
        "sql".into()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        match edit {
            Some(edit) => self.read(&[(edit, text)], cx),
            None => {
                self.colors.0.borrow_mut().start_over(text);
                self.read(&[], cx);
            }
        }
    }

    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        _: bool,
        _: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        let edits: Vec<_> = edits.iter().map(|(edit, text)| (*edit, text)).collect();
        self.read(&edits, cx);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let style = |name| resolver.style(name).unwrap_or_default();
        let (keyword, string) = (style("keyword"), style("string"));
        let (number, comment) = (style("number"), style("comment"));
        let mut styles = Vec::new();
        let mut at = range.start;
        for (piece, syntax) in self.colors.0.borrow().colors(range) {
            if at < piece.start {
                styles.push((at..piece.start, HighlightStyle::default()));
            }
            at = piece.end;
            let style = match syntax {
                Syntax::Keyword => keyword,
                Syntax::String => string,
                Syntax::Number => number,
                Syntax::Comment => comment,
            };
            styles.push((piece, style));
        }
        if at < range.end {
            styles.push((at..range.end, HighlightStyle::default()));
        }
        styles
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// How far the text has been read.
struct Reading {
    language: Arc<dyn Language>,
    text: Rope,
    /// What the language said about the line above, for every line.
    above: Vec<LineState>,
    /// Lines to read, in their order and with a line between them. A line that is not in here leads to what is stored
    /// for the next one.
    unread: Vec<Range<usize>>,
}

/// Work for the background.
struct Piece {
    language: Arc<dyn Language>,
    text: Rope,
    first: usize,
    above: LineState,
}

impl Reading {
    fn new(language: Arc<dyn Language>) -> Self {
        Self {
            language,
            text: Rope::new(),
            above: vec![LineState::default()],
            unread: Vec::new(),
        }
    }

    fn start_over(&mut self, text: &Rope) {
        self.text = text.clone();
        self.above = vec![LineState::default(); text.lines_len().max(1)];
        self.unread = iter::once(0..self.above.len()).collect();
    }

    /// The lines of the edit are read the next time. `text` is the one after it.
    fn edited(&mut self, edit: &InputEdit, text: &Rope) {
        let first = edit.start_position.row;
        let (before, after) = (edit.old_end_position.row, edit.new_end_position.row);
        let fits = self.text.len() + edit.new_end_byte == text.len() + edit.old_end_byte
            && first <= before.min(after)
            && before < self.above.len()
            && self.above.len() - before + after == text.lines_len();
        if !fits {
            self.start_over(text);
            return;
        }
        self.text = text.clone();
        let guess = self.above[first].clone();
        self.above
            .splice(first + 1..before + 1, iter::repeat_n(guess, after - first));
        for lines in &mut self.unread {
            let moved = |line: usize, inside: usize| match line {
                line if line <= first => line,
                line if line > before => line - before + after,
                _ => inside,
            };
            *lines = moved(lines.start, first)..moved(lines.end, after + 1);
        }
        self.unread.push(first..after + 1);
        self.unread.sort_unstable_by_key(|lines| lines.start);
        self.unread.dedup_by(|next, lines| {
            let meet = next.start <= lines.end;
            if meet {
                lines.end = lines.end.max(next.end);
            }
            meet
        });
    }

    fn read_some(&mut self, mut bytes: usize) {
        while let Some(line) = self.unread.first().map(|lines| lines.start) {
            let text = self.text.clone();
            let (mut lines, mut found) = (Lines::from(&text, line), Vec::new());
            let mut line = line;
            loop {
                let Some(piece) = lines.next(bytes) else {
                    return;
                };
                bytes -= piece.len();
                let next = self.language.color(piece, &self.above[line], &mut found);
                found.clear();
                self.leads_to(line, next);
                line += 1;
                if self.unread.first().is_none_or(|lines| lines.start != line) {
                    break;
                }
            }
        }
    }

    /// The first line to read leads to this. True if that is new.
    fn leads_to(&mut self, line: usize, next: LineState) -> bool {
        let Some(lines) = self.unread.first_mut() else {
            return false;
        };
        lines.start = line + 1;
        let end = lines.end;
        let changed = match self.above.get_mut(line + 1) {
            Some(above) if *above != next => {
                *above = next;
                true
            }
            _ => false,
        };
        if line + 1 < end {
            return changed;
        }
        if !changed {
            self.unread.remove(0);
            return false;
        }
        // The next line has to be read too, and may be the first of those that wait anyway.
        match self.unread.get(1).filter(|lines| lines.start <= line + 1) {
            Some(_) => {
                self.unread.remove(0);
            }
            None => self.unread[0].end = line + 2,
        }
        true
    }

    fn next(&self) -> Option<Piece> {
        let first = self.unread.first()?.start;
        Some(Piece {
            language: self.language.clone(),
            text: self.text.clone(),
            first,
            above: self.above.get(first)?.clone(),
        })
    }

    /// Takes over what a piece from `first` on led to. True if something looks different now.
    fn take(&mut self, first: usize, found: Vec<LineState>) -> bool {
        let mut changed = false;
        for (line, next) in (first..).zip(found) {
            if self.unread.first().is_none_or(|lines| lines.start != line) {
                break;
            }
            changed |= self.leads_to(line, next);
        }
        changed
    }

    /// The colors in a part of the text, in their order. Every line follows from the one above it also where the text
    /// is not read yet, so what is on the screen always fits together.
    fn colors(&self, range: &Range<usize>) -> Vec<(Range<usize>, Syntax)> {
        let mut all: Vec<(Range<usize>, Syntax)> = Vec::new();
        if range.start >= self.text.len() {
            return all;
        }
        let first = self.text.offset_to_point(range.start).row;
        let Some(mut above) = self.above.get(first).cloned() else {
            return all;
        };
        let (mut lines, mut found) = (Lines::from(&self.text, first), Vec::new());
        let mut start = self.text.line_start_offset(first);
        for line in first.. {
            if start >= range.end {
                break;
            }
            let Some(piece) = lines.next(AT_ONCE) else {
                // Too long, or the end of the text.
                let Some(next) = self.above.get(line + 1) else {
                    break;
                };
                above = next.clone();
                lines = Lines::from(&self.text, line + 1);
                start = self.text.line_start_offset(line + 1);
                continue;
            };
            above = self.language.color(piece, &above, &mut found);
            for (at, syntax) in found.drain(..) {
                let from = all.last().map_or(range.start, |(last, _)| last.end);
                let shown = (start + at.start()).max(from)..(start + at.end()).min(range.end);
                if shown.start < shown.end && cuts_no_letter(piece, at) {
                    all.push((shown, syntax));
                }
            }
            start += piece.len();
        }
        all
    }
}

impl Piece {
    /// What each of the lines leads to.
    fn read(self) -> Vec<LineState> {
        let mut lines = Lines::from(&self.text, self.first);
        let (mut above, mut bytes) = (self.above, 0);
        let (mut all, mut found) = (Vec::new(), Vec::new());
        while bytes < IN_BACKGROUND
            && let Some(piece) = lines.next(usize::MAX)
        {
            bytes += piece.len();
            above = self.language.color(piece, &above, &mut found);
            found.clear();
            all.push(above.clone());
        }
        all
    }
}

fn cuts_no_letter(line: &str, range: TextRange) -> bool {
    line.get(range.start()..range.end()).is_some()
}

/// Lines with their line breaks, also the empty one behind the last break.
struct Lines<'a> {
    chunks: Box<dyn Iterator<Item = &'a str> + 'a>,
    chunk: &'a str,
    /// A line that lies in more than one chunk.
    joined: String,
    ended: bool,
}

impl<'a> Lines<'a> {
    fn from(text: &'a Rope, line: usize) -> Self {
        let start = text.line_start_offset(line);
        Self {
            chunks: Box::new(text.slice(start..).chunks()),
            chunk: "",
            joined: String::new(),
            ended: false,
        }
    }

    /// Nothing behind the last one. Nothing either if the next one has more than `most` bytes, and then the rest of the
    /// text cannot be read any more.
    fn next(&mut self, most: usize) -> Option<&str> {
        self.joined.clear();
        loop {
            let end = self.chunk.find('\n').map(|end| end + 1);
            if self.joined.len() + end.unwrap_or(self.chunk.len()) > most {
                self.ended = true;
                return None;
            }
            if let Some(end) = end {
                let (line, rest) = self.chunk.split_at(end);
                self.chunk = rest;
                if self.joined.is_empty() {
                    return Some(line);
                }
                self.joined.push_str(line);
                return Some(&self.joined);
            }
            self.joined.push_str(mem::take(&mut self.chunk));
            match self.chunks.next() {
                Some(chunk) => self.chunk = chunk,
                None if mem::replace(&mut self.ended, true) => return None,
                None => return Some(&self.joined),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::{collection::vec, prelude::*, sample::select};
    use tandem_testkit::FakeLanguage;

    fn read(text: &str) -> Reading {
        let mut reading = Reading::new(Arc::new(FakeLanguage));
        reading.start_over(&text.into());
        reading
    }

    /// As the background does it.
    fn finish(reading: &mut Reading) -> usize {
        let mut pieces = 0;
        while let Some(piece) = reading.next() {
            let first = piece.first;
            reading.take(first, piece.read());
            pieces += 1;
        }
        pieces
    }

    fn all(reading: &Reading) -> Vec<(Range<usize>, Syntax)> {
        reading.colors(&(0..reading.text.len()))
    }

    fn edit(reading: &mut Reading, range: Range<usize>, new: &str) {
        let before = reading.text.clone();
        let mut after = before.clone();
        after.remove(range.clone());
        after.insert(range.start, new);
        let end = range.start + new.len();
        let edit = InputEdit {
            start_byte: range.start,
            old_end_byte: range.end,
            new_end_byte: end,
            start_position: before.offset_to_point(range.start),
            old_end_position: before.offset_to_point(range.end),
            new_end_position: after.offset_to_point(end),
        };
        reading.edited(&edit, &after);
    }

    /// Of 40 bytes each.
    fn lines(count: usize) -> String {
        "SELECT name, 'x' FROM orders LIMIT 100;\n".repeat(count)
    }

    #[test]
    fn an_edit_reads_its_own_line_and_no_other() {
        let mut reading = read(&lines(50_000));
        finish(&mut reading);
        edit(&mut reading, 7..7, "1, ");
        assert!(reading.unread.iter().eq(iter::once(&(0..1))));
        reading.read_some(100);
        assert!(reading.unread.is_empty());
    }

    #[test]
    fn a_comment_that_opens_on_the_first_line_is_drawn_at_once_and_read_later() {
        let mut reading = read(&lines(50_000));
        finish(&mut reading);
        edit(&mut reading, 0..0, "/*");
        reading.read_some(AT_ONCE);
        // What is on the screen does not wait.
        let screen = 0..60 * 40;
        let comment = |(_, syntax): &(Range<usize>, Syntax)| *syntax == Syntax::Comment;
        assert!(reading.colors(&screen).iter().all(comment));
        assert!(finish(&mut reading) < 10);
        assert!(all(&reading).iter().all(comment));
        // And closed again before the rest was read.
        edit(&mut reading, 2..2, "*/");
        reading.read_some(AT_ONCE);
        edit(&mut reading, 0..4, "");
        reading.read_some(AT_ONCE);
        finish(&mut reading);
        assert_eq!(all(&reading), all(&read(&lines(50_000))));
    }

    #[test]
    fn a_long_line_waits_for_the_background() {
        let mut reading = read(&format!("/*{}\nSELECT 1", "x".repeat(AT_ONCE)));
        reading.read_some(AT_ONCE);
        assert!(reading.unread.iter().eq(iter::once(&(0..2))));
        finish(&mut reading);
        let second = AT_ONCE + 3..reading.text.len();
        assert_eq!(all(&reading), [(second, Syntax::Comment)]);
    }

    #[test]
    fn an_edit_that_does_not_fit_reads_everything_again() {
        let mut reading = read("SELECT 1\n\n");
        finish(&mut reading);
        let start = reading.text.offset_to_point(0);
        let nowhere = InputEdit {
            start_byte: 0,
            old_end_byte: 0,
            new_end_byte: 0,
            start_position: start,
            old_end_position: start,
            new_end_position: start,
        };
        reading.edited(&nowhere, &"/*\n\n\n1".into());
        finish(&mut reading);
        assert_eq!(all(&reading), all(&read("/*\n\n\n1")));
        assert_eq!(all(&read("")), []);
    }

    proptest! {
        /// However the edits come and however little is read between them, in the end the text looks as if it had been
        /// opened like that, and before it nobody sees a color outside of its line.
        #[test]
        fn edits_end_where_a_new_text_starts(
            pieces in vec(select(vec!["/*", "*/", "'", "--", "\n", "\n", "a", "1 ", "select ", "ế"]), 0..40),
            edits in vec((0.0..1.0, 0.0..1.0, select(vec!["", "/*", "*/", "'", "\n", "\n\n'", "x"]), 0..40_usize), 1..12),
        ) {
            let mut reading = read(&pieces.concat());
            for (at, length, new, bytes) in edits {
                let text = reading.text.to_string();
                let cut = |at: usize| (0..=at).rev().find(|at| text.is_char_boundary(*at)).unwrap();
                let start = cut((text.len() as f64 * at) as usize);
                let end = cut(start + ((text.len() - start) as f64 * length * length) as usize);
                edit(&mut reading, start..end.max(start), new);
                prop_assert_eq!(reading.above.len(), reading.text.lines_len());
                reading.read_some(bytes);
                let text = reading.text.to_string();
                let mut before = 0;
                for (piece, _) in all(&reading) {
                    prop_assert!(before <= piece.start && text.get(piece.clone()).is_some());
                    before = piece.end;
                }
            }
            finish(&mut reading);
            let fresh = read(&reading.text.to_string());
            prop_assert_eq!(all(&reading), all(&fresh));
            prop_assert!(reading.unread.is_empty());
        }
    }
}
