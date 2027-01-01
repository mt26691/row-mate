//! Hears what the server says after the login and the driver keeps to itself: whether a transaction is open, the types
//! of a result, and that it no longer speaks UTF-8.
//!
//! The driver looks up every type that it does not know itself: one request after the other, up to four for one enum,
//! and with statements that a `DEALLOCATE ALL` of the human takes away for good. All of that is for values that it
//! decodes, and we read text. So it is told `text` for every type, and the real ones are kept here.

use std::mem;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

const TEXT: [u8; 4] = 25_u32.to_be_bytes();

const ENCODING: &[u8] = b"client_encoding\0";

/// Longer than that is no setting that we want to know.
const SETTING: usize = 64;

/// What was heard until now.
#[derive(Default)]
pub(crate) struct Heard {
    status: AtomicU8,
    types: Mutex<Vec<u32>>,
    other_encoding: AtomicBool,
}

impl Heard {
    /// Whether the last request left no transaction open. Ask only when every answer has been read: then no request is
    /// left that could change it.
    pub fn is_idle(&self) -> bool {
        self.status.load(Ordering::Relaxed) == b'I'
    }

    /// Whether the last request left a transaction open that still works.
    pub fn is_in_transaction(&self) -> bool {
        self.status.load(Ordering::Relaxed) == b'T'
    }

    /// The types of the columns of the statement that was prepared last. A domain counts as what it is made of.
    pub fn take_types(&self) -> Vec<u32> {
        mem::take(&mut *self.types.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether the server has said since the last call that it writes another encoding than UTF-8. It says so only at the
    /// end of a request, and not if the setting is back by then. Like [`Self::is_idle`], ask when every answer was read.
    pub fn take_other_encoding(&self) -> bool {
        self.other_encoding.swap(false, Ordering::Relaxed)
    }
}

pub(super) struct Listener {
    heard: Arc<Heard>,
    /// The kind and the length of the message that is arriving.
    head: [u8; 5],
    /// How much of `head` is there.
    known: usize,
    /// What is still to come of the message.
    rest: usize,
    /// The last message described parameters. So the next one describes the columns of a prepared statement, and not of
    /// a result that the driver reads as text anyway.
    is_described: bool,
    part: Part,
}

enum Part {
    Nothing,
    Status,
    Types(Types),
    Setting(Vec<u8>),
}

impl Listener {
    pub fn new(heard: Arc<Heard>) -> Self {
        Self {
            heard,
            head: [0; 5],
            known: 0,
            rest: 0,
            is_described: false,
            part: Part::Nothing,
        }
    }

    /// Gets what comes from the server, in whatever pieces, beginning with the first message after the login.
    pub fn listen(&mut self, mut bytes: &mut [u8]) {
        while !bytes.is_empty() {
            if self.rest == 0 {
                self.head[self.known] = bytes[0];
                self.known += 1;
                bytes = &mut bytes[1..];
                if self.known == self.head.len() {
                    self.begin();
                }
                continue;
            }
            let (new, later) = bytes.split_at_mut(self.rest.min(bytes.len()));
            self.rest -= new.len();
            bytes = later;
            match &mut self.part {
                Part::Nothing => {}
                Part::Status => self.heard.status.store(new[0], Ordering::Relaxed),
                Part::Types(types) => {
                    let heard = &self.heard.types;
                    let mut heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
                    new.iter_mut().for_each(|byte| types.take(byte, &mut heard));
                }
                Part::Setting(setting) => {
                    setting.extend_from_slice(new);
                    if self.rest == 0
                        && setting
                            .strip_prefix(ENCODING)
                            .is_some_and(|encoding| encoding != b"UTF8\0")
                    {
                        self.heard.other_encoding.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
    }

    fn begin(&mut self) {
        let [kind, length @ ..] = mem::take(&mut self.head);
        self.known = 0;
        // The length counts itself. What is shorter comes from no server, and the driver ends the connection.
        self.rest = (u32::from_be_bytes(length) as usize).saturating_sub(4);
        self.part = match kind {
            b'Z' => Part::Status,
            b't' => {
                self.heard.take_types();
                Part::Types(Types::of_parameters())
            }
            b'T' if self.is_described => Part::Types(Types::of_columns()),
            b'S' if self.rest <= SETTING => Part::Setting(Vec::new()),
            _ => Part::Nothing,
        };
        // A notice or a changed setting can come between any two messages.
        if !matches!(kind, b'N' | b'A' | b'S') {
            self.is_described = kind == b't';
        }
    }
}

/// Goes through a list of parameters or of columns, one byte after the other, and replaces the type of each.
struct Types {
    /// Columns have a name of any length, and more than a type.
    are_columns: bool,
    /// What comes before the list: how many there are.
    before: usize,
    is_named: bool,
    /// Where we are in what follows the name.
    at: usize,
    real: [u8; 4],
}

impl Types {
    fn of_parameters() -> Self {
        Self {
            are_columns: false,
            before: 2,
            is_named: true,
            at: 0,
            real: [0; 4],
        }
    }

    fn of_columns() -> Self {
        Self {
            are_columns: true,
            is_named: false,
            ..Self::of_parameters()
        }
    }

    fn take(&mut self, byte: &mut u8, heard: &mut Vec<u32>) {
        if self.before > 0 {
            self.before -= 1;
            return;
        }
        if !self.is_named {
            self.is_named = *byte == 0;
            return;
        }
        // Behind a name come the table and the column it is from, the type, its size, its modifier, and the format.
        let (start, length) = if self.are_columns { (6, 18) } else { (0, 4) };
        if let Some(at) = self.at.checked_sub(start).filter(|at| *at < TEXT.len()) {
            self.real[at] = *byte;
            *byte = TEXT[at];
        }
        self.at += 1;
        if self.at == length {
            if self.are_columns {
                heard.push(u32::from_be_bytes(self.real));
                self.is_named = false;
            }
            self.at = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: u8, body: &[u8]) -> Vec<u8> {
        let length = u32::try_from(body.len() + 4).unwrap();
        [&[kind], length.to_be_bytes().as_slice(), body].concat()
    }

    fn columns(types: &[u32]) -> Vec<u8> {
        let mut body = (types.len() as u16).to_be_bytes().to_vec();
        for (at, of) in types.iter().enumerate() {
            body.extend(format!("name {at}\0").as_bytes());
            body.extend([1, 2, 3, 4, 5, 6]);
            body.extend(of.to_be_bytes());
            body.extend([7; 8]);
        }
        message(b'T', &body)
    }

    fn parameters(types: &[u32]) -> Vec<u8> {
        let mut body = (types.len() as u16).to_be_bytes().to_vec();
        body.extend(types.iter().flat_map(|of| of.to_be_bytes()));
        message(b't', &body)
    }

    /// Returns what the driver gets to see.
    fn listen(said: &[u8], in_pieces_of: usize) -> (Vec<u8>, Arc<Heard>) {
        let heard = Arc::new(Heard::default());
        let mut listener = Listener::new(heard.clone());
        let mut said = said.to_vec();
        for piece in said.chunks_mut(in_pieces_of) {
            listener.listen(piece);
        }
        (said, heard)
    }

    #[test]
    fn the_driver_sees_text_and_we_see_the_types() {
        let said = [
            message(b'1', b""),
            parameters(&[90_001, 23]),
            message(b'S', b"some_setting\0on\0"),
            columns(&[1700, 4_000_000_000]),
            message(b'Z', b"T"),
        ]
        .concat();
        let seen = [
            message(b'1', b""),
            parameters(&[25, 25]),
            message(b'S', b"some_setting\0on\0"),
            columns(&[25, 25]),
            message(b'Z', b"T"),
        ]
        .concat();
        for pieces in 1..=said.len() {
            let (driver, heard) = listen(&said, pieces);
            assert_eq!(driver, seen, "in pieces of {pieces}");
            assert!(heard.is_in_transaction() && !heard.is_idle());
            assert_eq!(heard.take_types(), [1700, 4_000_000_000]);
        }
    }

    #[test]
    fn a_statement_without_columns_has_no_types_of_the_one_before() {
        let said = [
            parameters(&[]),
            columns(&[16]),
            message(b'Z', b"E"),
            parameters(&[]),
            message(b'n', b""),
            message(b'Z', b"I"),
        ]
        .concat();
        let (_, heard) = listen(&said, 7);
        assert!(heard.take_types().is_empty());
        assert!(heard.is_idle() && !heard.is_in_transaction());
    }

    #[test]
    fn another_encoding_is_heard_once() {
        let setting = |text: &str| message(b'S', text.as_bytes());
        for (said, expected) in [
            (setting("client_encoding\0UTF8\0"), false),
            (setting("client_encoding\0LATIN1\0"), true),
            (setting("server_encoding\0LATIN1\0"), false),
            (
                setting(&format!("application_name\0{}\0", "a".repeat(100))),
                false,
            ),
            // It is back, but what came before was not UTF-8.
            (
                [
                    setting("client_encoding\0GBK\0"),
                    message(b'Z', b"T"),
                    setting("client_encoding\0UTF8\0"),
                ]
                .concat(),
                true,
            ),
            (message(b'D', &setting("client_encoding\0GBK\0")), false),
        ] {
            for pieces in [1, 7, said.len()] {
                let (driver, heard) = listen(&said, pieces);
                assert_eq!(driver, said);
                assert_eq!(
                    heard.take_other_encoding(),
                    expected,
                    "in pieces of {pieces}"
                );
                assert!(!heard.take_other_encoding());
            }
        }
    }

    /// Rows can hold anything, also what looks like a message.
    #[test]
    fn nothing_else_is_touched() {
        let inside = [parameters(&[1]), columns(&[2]), message(b'Z', b"T")].concat();
        let said = [
            columns(&[1700]),
            message(b'D', &inside),
            message(b'C', b"SELECT 1\0"),
            message(b'Z', b"I"),
        ]
        .concat();
        for pieces in [1, 3, said.len()] {
            let (driver, heard) = listen(&said, pieces);
            assert_eq!(driver, said);
            assert!(heard.is_idle());
        }
    }

    #[test]
    fn nonsense_does_not_break_it() {
        for said in [vec![0; 50], vec![255; 50], parameters(&[1])[..9].to_vec()] {
            listen(&said, 1);
        }
    }
}
