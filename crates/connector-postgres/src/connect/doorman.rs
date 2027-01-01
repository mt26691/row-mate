//! Looks at the first message of the server before the driver does.
//!
//! The driver sends the password to everybody who asks for it in clear text, and it reports a missing password or a
//! strange server as a text only. The first message decides all of that: the driver takes no other request for a
//! password later in the same login.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

/// How long the first message of libpq's own check may be. What claims to be longer comes from another program.
const LONGEST_REQUEST: u32 = 2_000;
const LONGEST_ERROR: u32 = 30_000;

/// Why the login ends at the first message. The driver carries it out of the connection as the source of its error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub(super) enum Stop {
    #[error("the first message does not come from PostgreSQL")]
    NotPostgres,
    #[error("the server asks for a password, and there is none")]
    NoPassword,
    #[error("the server asks for the password in clear text")]
    ClearText,
    #[error("the server asks for a login that we do not know: {0}")]
    Unsupported(u32),
}

pub(super) struct Doorman {
    /// The kind of the message, its length, and what it asks for.
    head: Vec<u8>,
    has_password: bool,
    may_send_clear_text: bool,
    let_in: Arc<AtomicBool>,
}

impl Doorman {
    /// The flag says whether the server started a login. Before that it refuses by the address, the role and the
    /// encryption, without having asked for anything.
    pub fn new(has_password: bool, may_send_clear_text: bool) -> (Self, Arc<AtomicBool>) {
        let let_in = Arc::new(AtomicBool::new(false));
        let doorman = Self {
            head: Vec::with_capacity(HEAD),
            has_password,
            may_send_clear_text,
            let_in: let_in.clone(),
        };
        (doorman, let_in)
    }

    /// Gets what comes from the server, in whatever pieces.
    pub fn look(&mut self, bytes: &[u8]) -> Result<(), Stop> {
        if self.head.len() == HEAD {
            return Ok(());
        }
        let missing = HEAD - self.head.len();
        self.head.extend(bytes.iter().take(missing));
        let number = |at: usize| {
            let bytes = self.head.get(at..at + 4)?;
            Some(u32::from_be_bytes(bytes.try_into().ok()?))
        };
        let longest = match self.head.first() {
            None => return Ok(()),
            Some(b'R') => LONGEST_REQUEST,
            Some(b'E') => LONGEST_ERROR,
            Some(_) => return Err(Stop::NotPostgres),
        };
        if number(1).is_some_and(|length| !(8..=longest).contains(&length)) {
            return Err(Stop::NotPostgres);
        }
        // The driver cannot answer before this is complete, because no request is shorter.
        let (b'R', Some(request)) = (self.head[0], number(5)) else {
            return Ok(());
        };
        self.let_in.store(true, Ordering::Relaxed);
        match request {
            NOTHING => Ok(()),
            CLEAR_TEXT | MD5 | SASL if !self.has_password => Err(Stop::NoPassword),
            CLEAR_TEXT if !self.may_send_clear_text => Err(Stop::ClearText),
            CLEAR_TEXT | MD5 | SASL => Ok(()),
            unknown => Err(Stop::Unsupported(unknown)),
        }
    }
}

const HEAD: usize = 9;

// What a request of the kind `R` can ask for.
const NOTHING: u32 = 0;
const CLEAR_TEXT: u32 = 3;
const MD5: u32 = 5;
const SASL: u32 = 10;
