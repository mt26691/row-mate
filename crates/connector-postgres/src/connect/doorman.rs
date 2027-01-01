//! Looks at what the server asks for in the login before the driver does.
//!
//! The driver sends the password to everybody who asks for it in clear text, and it reports a missing password or a
//! strange server as a text only. It also does not tell how far the login got, and some codes mean something else after
//! the password was accepted.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use thiserror::Error;

/// How long libpq lets these messages be. What claims to be longer comes from another program.
const LONGEST_REQUEST: u32 = 2_000;
const LONGEST_ERROR: u32 = 30_000;

/// Why we end the login ourselves. The driver carries it out of the connection as the source of its error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub(super) enum Stop {
    #[error("the message does not come from PostgreSQL")]
    NotPostgres,
    #[error("the server asks for a password, and there is none")]
    NoPassword,
    #[error("the server asks for the password in clear text")]
    ClearText,
    #[error("the server asks for a login that we do not know: {0}")]
    Unsupported(u32),
}

/// How far the login got. Shared, because the driver keeps the connection to itself when it fails.
pub(super) struct Progress(AtomicU32);

impl Progress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self(AtomicU32::new(NOT_ASKED)))
    }

    /// What the server asked for last, one of the numbers below.
    pub fn request(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

pub(super) struct Doorman {
    /// The beginning of the message that is arriving: its kind, its length, and what it asks for.
    head: Vec<u8>,
    /// What is still to come of a message that was looked at.
    rest: usize,
    /// Nothing after the login is his business.
    is_done: bool,
    has_password: bool,
    may_send_clear_text: bool,
    progress: Arc<Progress>,
}

impl Doorman {
    pub fn new(has_password: bool, may_send_clear_text: bool, progress: Arc<Progress>) -> Self {
        Self {
            head: Vec::with_capacity(HEAD),
            rest: 0,
            is_done: false,
            has_password,
            may_send_clear_text,
            progress,
        }
    }

    /// Gets what comes from the server, in whatever pieces. Returns what does not belong to the login any more.
    pub fn look<'a>(&mut self, mut bytes: &'a mut [u8]) -> Result<&'a mut [u8], Stop> {
        while !self.is_done && !bytes.is_empty() {
            if self.rest > 0 {
                let known = self.rest.min(bytes.len());
                self.rest -= known;
                bytes = &mut bytes[known..];
                continue;
            }
            let (new, later) = bytes.split_at_mut(bytes.len().min(HEAD - self.head.len()));
            self.head.extend_from_slice(new);
            bytes = later;
            self.look_at_head()?;
        }
        Ok(bytes)
    }

    fn look_at_head(&mut self) -> Result<(), Stop> {
        let number = |at: usize| {
            let bytes = self.head.get(at..at + 4)?;
            Some(u32::from_be_bytes(bytes.try_into().ok()?))
        };
        let longest = match self.head.first() {
            Some(b'R') => LONGEST_REQUEST,
            Some(b'E') => LONGEST_ERROR,
            _ => return Err(Stop::NotPostgres),
        };
        let Some(length) = number(1) else {
            return Ok(());
        };
        if !(8..=longest).contains(&length) {
            return Err(Stop::NotPostgres);
        }
        // No request is shorter than this, so the driver cannot have answered one yet.
        let Some(request) = number(5) else {
            return Ok(());
        };
        if self.head[0] == b'E' {
            // The server hangs up now, so whatever follows is a part of this.
            self.rest = usize::MAX;
            return Ok(());
        }
        self.progress.0.store(request, Ordering::Relaxed);
        match request {
            ACCEPTED => self.is_done = true,
            CLEAR_TEXT | MD5 | SASL if !self.has_password => return Err(Stop::NoPassword),
            CLEAR_TEXT if !self.may_send_clear_text => return Err(Stop::ClearText),
            CLEAR_TEXT | MD5 | SASL | SASL_CONTINUE | SASL_FINAL => {}
            unknown => return Err(Stop::Unsupported(unknown)),
        }
        // The length counts itself, but not the kind.
        self.rest = length as usize + 1 - HEAD;
        self.head.clear();
        Ok(())
    }
}

const HEAD: usize = 9;

/// The server refused before it wanted to know who we are.
pub(super) const NOT_ASKED: u32 = u32::MAX;

// What a message of the kind `R` can say.

/// It took the password, or needed none. What follows is about the role and the database.
const ACCEPTED: u32 = 0;
/// Servers that pass the password on ask like this too, for example to LDAP.
const CLEAR_TEXT: u32 = 3;
const MD5: u32 = 5;
pub(super) const SASL: u32 = 10;
pub(super) const SASL_CONTINUE: u32 = 11;
const SASL_FINAL: u32 = 12;
