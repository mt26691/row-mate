use serde::{Deserialize, Serialize};
use std::borrow::Cow;

type Words = Cow<'static, str>;

/// Why an agent does not get what it asked for, in the form that `knowledge/MCP.md` has for all of Tandem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    code: Words,
    message: Words,
    hint: Words,
    retry: Words,
}

impl Refusal {
    pub const CLOSED: Self = Self::for_now("Tandem is not open.", "Open Tandem, then try again.");
    /// Agents are switched off, none is connected, or another program has the port.
    pub const TAKES_NO_CALLS: Self = Self::for_now(
        "Tandem is open, but takes no calls from agents.",
        "Tell the human. The page of the agents in Tandem says why.",
    );
    pub const SILENT: Self = Self::for_now(
        "Tandem does not answer.",
        "Wait a moment, then try again. If that does not help, tell the human.",
    );
    /// Such as a sandbox around the client.
    pub const KEPT_OUT: Self = Self::for_now(
        "The system does not let this program reach Tandem.",
        "Tell the human. Whatever started this program may not open the data folder of Tandem.",
    );
    pub const LOST: Self = Self::for_now(
        "Tandem ended the connection before it answered.",
        "It may have done what you asked for. Look before you try again.",
    );
    pub const NO_TOKEN: Self = Self::for_good(
        "This client has no token for Tandem.",
        "Tell the human to copy the configuration from Tandem again. It sets TANDEM_TOKEN.",
    );
    /// The same words as at the port.
    pub const TOO_LARGE: Self = Self::for_good(
        "The request is larger than 256 KiB.",
        "Ask for less, or send less at once.",
    );
    pub const ANSWER_TOO_LARGE: Self = Self::for_good(
        "The answer is larger than 4 MiB.",
        "Tandem may have done what you asked for. Look before you ask again, and ask for less.",
    );
    /// Of a request, its head names the tool and has the token, and nothing else in it can be long.
    const HEAD_TOO_LARGE: Self = Self::for_good(
        "The name of what you ask for is too long, or the token of this client is.",
        "Use a name that Tandem lists. If that does not help, tell the human to copy the configuration again.",
    );
    pub const TOO_MANY: Self = Self::new(
        "rate_limited",
        "Too many requests of this agent wait for their answers.",
        "Wait for an answer before you ask for more.",
        "now",
    );

    const fn for_now(message: &'static str, hint: &'static str) -> Self {
        Self::new("source_unavailable", message, hint, "after_change")
    }

    const fn for_good(message: &'static str, hint: &'static str) -> Self {
        Self::new("not_allowed", message, hint, "no")
    }

    const fn new(
        code: &'static str,
        message: &'static str,
        hint: &'static str,
        retry: &'static str,
    ) -> Self {
        Self {
            code: Cow::Borrowed(code),
            message: Cow::Borrowed(message),
            hint: Cow::Borrowed(hint),
            retry: Cow::Borrowed(retry),
        }
    }

    /// For an answer that is no message. The port says some things before it has read one, in plain words.
    pub fn by_status(status: u16, words: Option<&str>) -> Self {
        let refusal = match status {
            413 => Self::TOO_LARGE,
            429 => Self::TOO_MANY,
            431 => return Self::HEAD_TOO_LARGE,
            _ => Self::for_now("", "Try again. If that does not help, tell the human."),
        };
        let message = match words {
            Some(words) => words.to_owned(),
            None => format!("Tandem answered with status {status}."),
        };
        Self {
            message: message.into(),
            ..refusal
        }
    }

    /// Then Tandem is there, and has enough to do for this agent.
    pub fn is_too_many(&self) -> bool {
        self.code == Self::TOO_MANY.code
    }

    /// Whether a client that stays can get an answer later without being configured again.
    pub fn can_pass(&self) -> bool {
        self.retry != "no"
    }

    /// For the human: what many clients show of an error is its message alone.
    pub fn for_the_human(&self) -> String {
        format!("{} {}", self.message, self.hint)
    }
}
