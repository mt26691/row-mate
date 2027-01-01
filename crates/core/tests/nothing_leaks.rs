//! Commands, events, effects and errors end up in logs sooner or later. None of them may show a password, a host,
//! a statement, a value or what the server said about one.
#![cfg(test)]

use std::sync::Arc;
use std::time::Duration;

use tandem_core::*;

const MARKER: &str = "zq-marker";

fn source() -> Source {
    Source {
        id: SourceId::new(1),
        name: MARKER.into(),
        environment: Environment::Production,
        config: config(),
        password: PasswordState::InKeychain,
    }
}

fn config() -> SourceConfig {
    SourceConfig::Postgres(PostgresConfig {
        host: MARKER.into(),
        port: 5432,
        database: MARKER.into(),
        role: MARKER.into(),
        schema: Some(MARKER.into()),
        tls: TlsMode::VerifyFull,
        authority: Some(MARKER.into()),
    })
}

fn connect_error() -> ConnectError {
    ConnectError {
        cause: ConnectCause::UntrustedCertificate {
            issuer: Some(MARKER.into()),
        },
        code: Some("28P01".into()),
        message: MARKER.into(),
    }
}

fn database_error() -> DatabaseError {
    DatabaseError {
        code: "22P02".into(),
        message: format!("invalid input syntax for type integer: \"{MARKER}\""),
        detail: Some(MARKER.into()),
        hint: Some(MARKER.into()),
        position: Some(7),
        schema: Some(MARKER.into()),
        table: Some(MARKER.into()),
        column: Some(MARKER.into()),
        constraint: Some(MARKER.into()),
        cause: Some(DatabaseCause::TimeLimit { after: None }),
        ran: true,
    }
}

fn run_errors() -> Vec<RunError> {
    vec![
        RunError::Connect(connect_error()),
        RunError::ConnectionLost,
        RunError::Database(Box::new(database_error())),
        RunError::Refused(Refusal::OnlyReads),
        RunError::Broken,
    ]
}

fn run() -> Run {
    Run {
        id: RunId::new(3),
        tab: TabId::new(2),
        source: SourceId::new(1),
        actor: Actor::Human,
        revision: Revision::FIRST,
        text: MARKER.into(),
        target: RunTarget::All,
        statement: Some(TextRange::new(0, 4)),
        limits: RunLimits::default(),
        reason: Some(MARKER.into()),
        state: RunState::Finished(RunEnd::Failed(RunError::Database(Box::new(
            database_error(),
        )))),
        tally: Tally::default(),
        evicted: false,
        created_at: Timestamp::from_micros(0),
        started_at: None,
        finished_at: None,
    }
}

fn commands() -> Vec<Command> {
    let run = RunId::new(3);
    let tab = TabId::new(2);
    let source = SourceId::new(1);
    let mut all = vec![
        Command::AddSource {
            name: MARKER.into(),
            environment: Environment::Staging,
            config: config(),
            password: Some(Secret::new(MARKER)),
        },
        Command::SetPassword {
            source,
            password: Secret::new(MARKER),
        },
        Command::OpenTab {
            source,
            title: Some(MARKER.into()),
            text: MARKER.into(),
        },
        Command::EditTab {
            tab,
            base_revision: Revision::FIRST,
            edits: vec![TextEdit {
                range: TextRange::new(0, 0),
                text: MARKER.into(),
            }],
        },
        Command::RunTab {
            tab,
            revision: Revision::FIRST,
            target: RunTarget::AtCursor(0),
            limits: RunLimits::default(),
            reason: Some(MARKER.into()),
        },
        Command::CancelRun { run },
        Command::LoadMore { run },
        Command::SourceChanged {
            source,
            change: SourceChange::Password(PasswordState::OnlyThisSession),
        },
        Command::RunProgress {
            run,
            progress: Progress::Paused {
                tally: Tally::default(),
                left: Duration::from_secs(60),
            },
        },
        Command::ResultEvicted { run },
    ];
    all.extend(run_errors().into_iter().map(|error| Command::RunFinished {
        run,
        end: RunEnd::Failed(error),
        tally: Tally::default(),
    }));
    // A new command does not compile until it is added above.
    for command in &all {
        match command {
            Command::AddSource { .. }
            | Command::SetPassword { .. }
            | Command::OpenTab { .. }
            | Command::EditTab { .. }
            | Command::RunTab { .. }
            | Command::CancelRun { .. }
            | Command::LoadMore { .. }
            | Command::SourceChanged { .. }
            | Command::RunProgress { .. }
            | Command::RunFinished { .. }
            | Command::ResultEvicted { .. } => {}
        }
    }
    all
}

fn effects() -> Vec<Effect> {
    let id = RunId::new(3);
    let all = vec![
        Effect::SaveSource(Arc::new(source())),
        Effect::SavePassword {
            source: SourceId::new(1),
            password: Secret::new(MARKER),
        },
        Effect::StartRun {
            run: Arc::new(run()),
            source: Arc::new(source()),
        },
        Effect::ContinueRun { run: id },
        Effect::EndPause { run: id },
        Effect::CancelRun {
            run: id,
            reason: CancelReason::ByHuman,
        },
        Effect::DropResult { run: id },
    ];
    for effect in &all {
        match effect {
            Effect::SaveSource(_)
            | Effect::SavePassword { .. }
            | Effect::StartRun { .. }
            | Effect::ContinueRun { .. }
            | Effect::EndPause { .. }
            | Effect::CancelRun { .. }
            | Effect::DropResult { .. } => {}
        }
    }
    all
}

fn rejections() -> Vec<Rejection> {
    let all = vec![
        Rejection::NotAllowed,
        Rejection::UnknownSource,
        Rejection::UnknownTab,
        Rejection::UnknownRun,
        Rejection::IdTaken,
        Rejection::OldRevision {
            current: Revision::FIRST,
            text: MARKER.into(),
        },
        Rejection::OutsideText,
        Rejection::AlreadyRunning(RunId::new(3)),
        Rejection::TooLate,
        Rejection::NotBuilt,
    ];
    for rejection in &all {
        match rejection {
            Rejection::NotAllowed
            | Rejection::UnknownSource
            | Rejection::UnknownTab
            | Rejection::UnknownRun
            | Rejection::IdTaken
            | Rejection::OldRevision { .. }
            | Rejection::OutsideText
            | Rejection::AlreadyRunning(_)
            | Rejection::TooLate
            | Rejection::NotBuilt => {}
        }
    }
    all
}

fn assert_clean(what: &str, shown: String) {
    assert!(!shown.contains(MARKER), "{what} shows the marker: {shown}");
}

#[test]
fn commands_hide_passwords_hosts_statements_and_what_the_server_said() {
    for command in commands() {
        let envelope = Envelope::new(
            CommandId::new(9),
            Actor::Human,
            Timestamp::from_micros(0),
            command,
        );
        assert_clean("a command", format!("{envelope:?} {envelope:#?}"));
    }
}

#[test]
fn events_and_effects_hide_them_too() {
    let events = vec![
        Event::SourceAdded(SourceId::new(1)),
        Event::SourceChanged(SourceId::new(1)),
        Event::TabOpened(TabId::new(2)),
        Event::TabEdited {
            tab: TabId::new(2),
            revision: Revision::FIRST,
        },
        Event::RunChanged {
            run: RunId::new(3),
            tab: TabId::new(2),
        },
    ];
    let applied = Applied {
        reply: Reply::Done,
        events,
        effects: effects(),
    };
    assert_clean("what a command caused", format!("{applied:?} {applied:#?}"));
}

#[test]
fn errors_hide_them_in_both_ways_of_printing() {
    for error in run_errors() {
        assert_clean("a failed run", format!("{error:?} {error}"));
    }
    for rejection in rejections() {
        assert_clean("a rejection", format!("{rejection:?} {rejection}"));
    }
    let (connect, database) = (connect_error(), database_error());
    assert_clean("a failed connection", format!("{connect:?} {connect}"));
    assert_clean("a database error", format!("{database:?} {database}"));
}

#[test]
fn what_the_workspace_holds_hides_them() {
    let tab = Tab {
        id: TabId::new(2),
        source: SourceId::new(1),
        title: Some(MARKER.into()),
        text: MARKER.into(),
        revision: Revision::FIRST,
        run: None,
    };
    assert_clean("a tab", format!("{tab:?}"));
    assert_clean("a run", format!("{:?}", run()));
    assert_clean("a source", format!("{:?}", source()));
    assert_clean(
        "the workspace",
        format!("{:?}", Workspace::new(vec![source()])),
    );
}

#[test]
fn what_is_left_is_enough_to_find_a_problem() {
    let shown = format!("{:?}", RunError::Database(Box::new(database_error())));
    assert!(shown.contains("22P02"), "{shown}");
    let shown = format!("{:?}", connect_error());
    assert!(shown.contains("UntrustedCertificate"), "{shown}");
}
