//! What is said about a failed run.
//!
//! For the common causes a sentence of ours says what happened and what to do, because the server's own text rarely
//! does. That text stays visible under it, whatever the cause, and is said alone if we know no more.

use super::foreign;
use crate::strings::{
    errors::{self as text, Part, copied},
    form::Words,
};
use gpui_kit::SharedString;
use tandem_core::{
    ConnectCause, ConnectError, DatabaseCause, DatabaseError, PostgresConfig, Refusal, Run, RunEnd,
    RunError, RunState, Source, SourceConfig,
};

/// Everything in it is ready to be drawn. Without `Debug`, because a server's text can hold whole rows.
#[derive(Default)]
pub(super) struct Told {
    /// What happened and what to do, in our words.
    pub plain: Option<Words>,
    /// The code and the message of the server or the system.
    pub said: Option<(Option<SharedString>, SharedString)>,
    /// What the server added to it.
    pub more: Vec<SharedString>,
    /// What the button is called that runs it again, if that can help without changing anything.
    pub again: Option<&'static str>,
    /// It can be something that stands in the settings of the source.
    pub settings: bool,
    /// What goes to the clipboard: nothing of ours, and all of theirs.
    pub copied: Option<String>,
}

/// What our words name of a source, and whether it has a password. `None` if it is no server of PostgreSQL, which our
/// words are about.
pub(super) fn asked(source: &Source) -> Option<(&PostgresConfig, bool)> {
    match &source.config {
        SourceConfig::Postgres(config) => Some((config, source.password.is_there())),
        SourceConfig::BigQuery(_) => None,
    }
}

impl Told {
    /// `None` for a run that has not failed.
    pub fn of(run: &Run, source: Option<&Source>) -> Option<Self> {
        let RunState::Finished(RunEnd::Failed(error)) = &run.state else {
            return None;
        };
        let name = source.map_or_else(
            || crate::strings::progress::THE_SOURCE.to_owned(),
            |source| foreign::name(&source.name),
        );
        let asked = source.and_then(asked);
        Some(match error {
            RunError::Database(error) => Self::by_server(error, asked.map(|(config, _)| config)),
            RunError::Connect(error) => Self::not_connected(error, asked),
            RunError::ConnectionLost => Self {
                plain: Some(text::connection_lost(&name, run.tally.rows)),
                again: Some(text::CONNECT_AND_RUN_AGAIN),
                ..Self::default()
            },
            RunError::Refused(refusal) => Self {
                plain: Some(match refusal {
                    Refusal::NoStatement => text::no_statement(),
                    Refusal::SeveralStatements => text::several_statements(),
                    Refusal::OnlyReads => text::only_reads(),
                }),
                ..Self::default()
            },
            RunError::Broken => Self {
                plain: Some(text::our_fault()),
                again: Some(text::RUN_AGAIN),
                ..Self::default()
            },
        })
    }

    fn by_server(error: &DatabaseError, asked: Option<&PostgresConfig>) -> Self {
        let (plain, again) = match error.cause {
            // The message of the server names it, and we know nothing more. A run that somebody cancelled is no failed
            // one, so nobody gets here with that.
            None | Some(DatabaseCause::DoesNotExist | DatabaseCause::Cancelled) => (None, false),
            Some(DatabaseCause::StoppedByReplica) => (Some(text::stopped_by_replica()), true),
            Some(DatabaseCause::TimeLimit { after }) => (Some(text::time_limit(after)), true),
            Some(DatabaseCause::NoFreeConnection) => (Some(text::no_free_connection()), true),
            Some(DatabaseCause::MissingPrivilege) => {
                let role = asked.map_or_else(String::new, |config| foreign::name(&config.role));
                let role = match role.is_empty() {
                    true => text::YOUR_ROLE.to_owned(),
                    false => role,
                };
                let table = error.table.as_deref().map(|table| {
                    let table = foreign::name(table);
                    match error.schema.as_deref() {
                        Some(schema) => format!("{}.{table}", foreign::name(schema)),
                        None => table,
                    }
                });
                (
                    Some(text::missing_privilege(&role, table.as_deref())),
                    false,
                )
            }
            Some(DatabaseCause::AbortedTransaction) => (Some(text::aborted_transaction()), false),
        };
        let detail = error.detail.as_deref().map(foreign::shown);
        let hint = error
            .hint
            .as_deref()
            .map(|hint| text::hint(&foreign::shown(hint)));
        // Our sentence names the table already.
        let about = match (error.cause, &error.table) {
            (Some(DatabaseCause::MissingPrivilege), Some(_)) => None,
            _ => about(error),
        };
        Self {
            plain,
            said: Some((
                Some(foreign::name(&error.code).into()),
                foreign::shown(&error.message).into(),
            )),
            more: [detail, hint, about]
                .into_iter()
                .flatten()
                .map(Into::into)
                .collect(),
            again: again.then_some(text::RUN_AGAIN),
            settings: false,
            copied: Some(copied_from(error)),
        }
    }

    /// Begins like the form of a source, where the same can happen.
    pub fn not_connected(error: &ConnectError, asked: Option<(&PostgresConfig, bool)>) -> Self {
        let message = foreign::shown(&error.message);
        let of = |field: fn(&PostgresConfig) -> &str| {
            asked.map_or_else(String::new, |(config, _)| foreign::name(field(config)))
        };
        let port = asked.map_or(0, |(config, _)| config.port);
        let plain = match error.cause {
            ConnectCause::UnknownHost => text::unknown_host(),
            ConnectCause::ClosedPort => text::closed_port(port),
            ConnectCause::UntrustedCertificate => text::untrusted(&message),
            ConnectCause::BadCertificate => text::bad_certificate(&message),
            ConnectCause::WrongPassword => {
                let has_password = asked.is_some_and(|(_, has_password)| has_password);
                text::not_let_in(&of(|config| &config.role), has_password)
            }
            ConnectCause::UnknownDatabase => text::unknown_database(&of(|config| &config.database)),
            ConnectCause::NoFreeSlot => text::no_free_connection(),
            // What was said stands below. The form that chooses a project has words of its own for Google (T2010).
            ConnectCause::NoAnswer | ConnectCause::Cloud(_) | ConnectCause::Other => {
                text::no_connection()
            }
        };
        // The connector knows what is wrong with a certificate, and its words already stand above.
        let is_said = matches!(
            error.cause,
            ConnectCause::UntrustedCertificate | ConnectCause::BadCertificate
        );
        let code = error.code.as_deref().map(foreign::name);
        let whole = foreign::whole(&error.message);
        Self {
            plain: Some(plain),
            said: (!is_said && !message.is_empty())
                .then(|| (code.clone().map(Into::into), message.into())),
            again: Some(text::CONNECT_AND_RUN_AGAIN),
            settings: !matches!(
                error.cause,
                ConnectCause::NoFreeSlot
                    | ConnectCause::NoAnswer
                    | ConnectCause::Cloud(_)
                    | ConnectCause::Other
            ),
            copied: (!whole.is_empty()).then(|| match code {
                Some(code) => format!("{code}: {whole}"),
                None => whole,
            }),
            ..Self::default()
        }
    }
}

/// What the error is about, as far as the server named it. Mostly a constraint.
fn about(error: &DatabaseError) -> Option<String> {
    let parts = [
        // In front of the table, if there is one.
        (
            Part::Schema,
            error.schema.as_ref().filter(|_| error.table.is_none()),
        ),
        (Part::Table, error.table.as_ref()),
        (Part::Column, error.column.as_ref()),
        (Part::Constraint, error.constraint.as_ref()),
    ];
    let named = parts.into_iter().filter_map(|(part, name)| {
        let name = foreign::name(name?);
        let schema = error.schema.as_deref().filter(|_| part == Part::Table);
        Some(match schema {
            Some(schema) => (part, format!("{}.{name}", foreign::name(schema))),
            None => (part, name),
        })
    });
    text::about(&named.collect::<Vec<_>>())
}

fn copied_from(error: &DatabaseError) -> String {
    let mut all = format!(
        "{}: {}",
        foreign::name(&error.code),
        foreign::whole(&error.message)
    );
    for (name, value) in [
        (copied::DETAIL, &error.detail),
        (copied::HINT, &error.hint),
        (copied::SCHEMA, &error.schema),
        (copied::TABLE, &error.table),
        (copied::COLUMN, &error.column),
        (copied::CONSTRAINT, &error.constraint),
    ] {
        if let Some(value) = value {
            all.push_str(&format!("\n{name}: {}", foreign::whole(value)));
        }
    }
    all
}
