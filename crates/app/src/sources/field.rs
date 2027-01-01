//! The fields of the form, and what is wrong with them.

use crate::strings::form as text;
use gpui_kit::{ElementId, SharedString};
use tandem_core::{ConnectCause, ConnectError, PostgresConfig};

/// Everything on the form that can be filled in or chosen, in the order in which it stands there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Address,
    Label,
    Environment,
    Host,
    Port,
    Database,
    Schema,
    Role,
    Password,
    Tls,
}

impl Field {
    /// Those that are typed into.
    pub const TYPED: [Self; 8] = [
        Self::Address,
        Self::Label,
        Self::Host,
        Self::Port,
        Self::Database,
        Self::Schema,
        Self::Role,
        Self::Password,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Address => "form-address",
            Self::Label => "form-label",
            Self::Environment => "form-environment",
            Self::Host => "form-host",
            Self::Port => "form-port",
            Self::Database => "form-database",
            Self::Schema => "form-schema",
            Self::Role => "form-role",
            Self::Password => "form-password",
            Self::Tls => "form-tls",
        }
    }

    /// Of what is said about the field, which stands below it.
    pub fn note_id(self) -> ElementId {
        ElementId::Name(format!("{}-note", self.id()).into())
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Address => text::ADDRESS,
            Self::Label => text::LABEL,
            Self::Environment => text::ENVIRONMENT,
            Self::Host => text::HOST,
            Self::Port => text::PORT,
            Self::Database => text::DATABASE,
            Self::Schema => text::SCHEMA,
            Self::Role => text::ROLE,
            Self::Password => text::PASSWORD,
            Self::Tls => text::TLS,
        }
    }
}

/// What is wrong, and what to do about it. Holds names of servers and words of theirs, so it has no `Debug`.
#[derive(Clone)]
pub struct Problem {
    pub words: text::Words,
    /// What the server or the system said, in its own words.
    pub said: Option<SharedString>,
    /// Whether another certificate file could help.
    pub certificate: bool,
}

impl From<text::Words> for Problem {
    fn from(words: text::Words) -> Self {
        Self {
            words,
            said: None,
            certificate: false,
        }
    }
}

/// Where a failed test belongs. No field, if it could be anything.
pub fn blame(
    error: &ConnectError,
    asked: &PostgresConfig,
    with_password: bool,
) -> (Option<Field>, Problem) {
    let (field, words) = match &error.cause {
        ConnectCause::UnknownHost => (Some(Field::Host), text::unknown_host()),
        ConnectCause::ClosedPort => (Some(Field::Port), text::closed_port(asked.port)),
        // These two are explained by the connector, which knows what is wrong with the certificate.
        ConnectCause::UntrustedCertificate => {
            (Some(Field::Tls), text::untrusted(error.message.trim()))
        }
        ConnectCause::BadCertificate => (
            Some(Field::Tls),
            text::bad_certificate(error.message.trim()),
        ),
        ConnectCause::WrongPassword if with_password => {
            (Some(Field::Password), text::wrong_password(&asked.role))
        }
        ConnectCause::WrongPassword => (Some(Field::Password), text::password_wanted(&asked.role)),
        ConnectCause::UnknownDatabase => (
            Some(Field::Database),
            text::unknown_database(&asked.database),
        ),
        ConnectCause::NoFreeSlot => (Some(Field::Host), text::no_free_slot()),
        ConnectCause::Other => (None, text::other_failure()),
    };
    let said = match field {
        Some(Field::Tls) => String::new(),
        _ => text::said(error.code.as_deref(), error.message.trim()),
    };
    let problem = Problem {
        words,
        said: (!said.is_empty()).then(|| said.into()),
        certificate: error.cause == ConnectCause::UntrustedCertificate,
    };
    (field, problem)
}
