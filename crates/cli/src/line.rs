use std::mem;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

/// The port refuses what is larger than 256 KiB and says so. Up to here a request is read as a whole, so that what it
/// says can go back with the id. Nobody wants to hold more than this in memory.†
pub const MOST: usize = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Is(Vec<u8>),
    /// Larger than [`MOST`], and thrown away.
    TooLarge,
}

/// What the client says, cut at the ends of the lines.
pub struct Lines<R> {
    input: BufReader<R>,
    line: Vec<u8>,
    is_too_large: bool,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    pub fn new(input: R) -> Self {
        Self {
            input: BufReader::new(input),
            line: Vec::new(),
            is_too_large: false,
        }
    }

    /// `None` after the last one. Nothing is lost if this is given up and called again, because what was read until then
    /// stays here.
    pub async fn next(&mut self) -> Option<Line> {
        loop {
            // A client whose end is broken is gone as well.
            let there = self.input.fill_buf().await.unwrap_or_default();
            if there.is_empty() {
                let is_nothing = self.line.is_empty() && !self.is_too_large;
                return (!is_nothing).then(|| self.take());
            }
            let end = there.iter().position(|byte| *byte == b'\n');
            let part = &there[..end.unwrap_or(there.len())];
            if self.is_too_large || self.line.len() + part.len() > MOST {
                self.is_too_large = true;
                self.line = Vec::new();
            } else {
                self.line.extend_from_slice(part);
            }
            let used = part.len() + usize::from(end.is_some());
            self.input.consume(used);
            if end.is_some() {
                return Some(self.take());
            }
        }
    }

    fn take(&mut self) -> Line {
        let line = mem::take(&mut self.line);
        if mem::take(&mut self.is_too_large) {
            Line::TooLarge
        } else {
            Line::Is(line)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn lines(text: &[u8]) -> Vec<Line> {
        let mut lines = Lines::new(text);
        let mut all = vec![];
        while let Some(line) = lines.next().await {
            all.push(line);
        }
        all
    }

    fn is(text: &[u8]) -> Line {
        Line::Is(text.to_vec())
    }

    #[tokio::test]
    async fn the_last_line_needs_no_end() {
        assert_eq!(lines(b"").await, []);
        assert_eq!(lines(b"a\n\nb").await, [is(b"a"), is(b""), is(b"b")]);
        assert_eq!(lines(b"a\n").await, [is(b"a")]);
    }

    #[tokio::test]
    async fn a_line_that_is_too_large_takes_nothing_from_the_next_one() {
        let most = vec![b'a'; MOST];
        let text = [&most[..], b"\n", &most, b"b\nc\n", &most, b"b"].concat();
        let all = lines(&text).await;
        assert!(all == [is(&most), Line::TooLarge, is(b"c"), Line::TooLarge]);
    }
}
