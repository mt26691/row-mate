use std::mem;

/// The messages in an answer that comes as a stream of events. Of an event only its data counts here.
#[derive(Debug, Default)]
pub struct Events {
    line: Vec<u8>,
    data: Vec<u8>,
}

impl Events {
    /// Takes the next bytes, and gives the messages that are complete with them.
    pub fn read(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut complete = vec![];
        for part in bytes.split_inclusive(|byte| *byte == b'\n') {
            self.line.extend_from_slice(part);
            if let Some(line) = self.line.strip_suffix(b"\n") {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                if let Some(data) = line.strip_prefix(b"data:") {
                    self.data.extend_from_slice(data);
                    // The data of several lines belongs together, and inside JSON this is a space.
                    self.data.push(b'\n');
                } else if line.is_empty() && !self.data.trim_ascii().is_empty() {
                    complete.push(mem::take(&mut self.data));
                } else if line.is_empty() {
                    self.data.clear();
                }
                self.line.clear();
            }
        }
        complete
    }

    /// How much is here of an event that has not ended.
    pub fn held(&self) -> usize {
        self.line.len() + self.data.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = ": hello\n\nid: 0\nretry: 5\ndata:\n\nevent: message\r\ndata: {\"a\":\r\ndata: 1}\r\n\r\ndata:{\"b\":2}\n\ndata: {\"c\"";

    fn read(text: &str, each: usize) -> Vec<String> {
        let mut events = Events::default();
        let parts = text.as_bytes().chunks(each);
        let all = parts.flat_map(|part| events.read(part));
        all.map(|one| String::from_utf8(one).unwrap().split_whitespace().collect())
            .collect()
    }

    #[test]
    fn it_does_not_matter_how_the_bytes_are_cut() {
        for each in 1..TEXT.len() {
            assert_eq!(read(TEXT, each), [r#"{"a":1}"#, r#"{"b":2}"#], "{each}");
        }
    }

    #[test]
    fn what_has_not_ended_is_counted() {
        let mut events = Events::default();
        events.read(b"data: 12345\ndata: 1");
        assert_eq!(events.held(), 6 + 1 + 7);
        events.read(b"\n\n");
        assert_eq!(events.held(), 0);
    }
}
