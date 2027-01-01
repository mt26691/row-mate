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
        group: Some(group()),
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
        cause: ConnectCause::UntrustedCertificate,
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

fn tab() -> Tab {
    Tab {
        id: TabId::new(2),
        source: SourceId::new(1),
        title: Some(MARKER.into()),
        from_text: Some(MARKER.into()),
        side: Side::Left,
        text: MARKER.into(),
        revision: Revision::FIRST,
        run: None,
        no_run: NoRun::Never,
    }
}

fn group() -> GroupName {
    GroupName::new(MARKER).unwrap()
}

fn layout() -> Layout {
    Layout {
        folded: vec![group()],
        ..Layout::default()
    }
}

fn stored_workspace() -> StoredWorkspace {
    StoredWorkspace {
        layout: layout(),
        tabs: vec![Arc::new(tab())],
        closed: vec![ClosedTab {
            tab: Arc::new(tab()),
            closed_at: Timestamp::from_micros(0),
            index: 0,
        }],
        ..StoredWorkspace::default()
    }
}

fn stored() -> Stored {
    Stored {
        sources: StoredSources {
            readable: vec![source()],
            unreadable: vec![UnreadableSource {
                id: SourceId::new(4),
                name: MARKER.into(),
                environment: Some(Environment::Production),
                group: Some(group()),
                why: Unreadable::Config,
            }],
        },
        workspace: stored_workspace(),
        set_aside: Some(SetAside {
            path: MARKER.into(),
            last_written: None,
        }),
    }
}

/// Everything that is known about a password question, in every kind.
fn questions() -> Vec<SourceChange> {
    let needs = vec![
        PasswordNeed::Missing(connect_error()),
        PasswordNeed::Refused(connect_error()),
        PasswordNeed::NotHandedOver,
    ];
    let question = |why| {
        SourceChange::Question(Some(PasswordQuestion {
            why,
            run: Some(RunId::new(3)),
            answered: false,
        }))
    };
    needs.into_iter().map(question).collect()
}

fn answer() -> PasswordAnswer {
    PasswordAnswer::Use {
        password: Secret::new(MARKER),
        keep: KeepPassword::InKeychain,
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
            group: Some(group()),
        },
        Command::SetPassword {
            source,
            password: Secret::new(MARKER),
        },
        Command::SetGroup {
            sources: vec![source],
            group: Some(group()),
        },
        Command::RenameGroup {
            from: group(),
            to: group(),
        },
        Command::StorePassword { source },
        Command::AnswerPassword {
            source,
            answer: answer(),
        },
        Command::ChangeSource {
            source,
            name: MARKER.into(),
            environment: Environment::Staging,
            config: config(),
            password: PasswordChange::New(Secret::new(MARKER)),
        },
        Command::RemoveSource {
            source,
            leave_password: false,
        },
        Command::RenameTab {
            tab,
            title: Some(MARKER.into()),
        },
        Command::MoveTab {
            tab,
            side: Side::Right,
            index: 0,
        },
        Command::DuplicateTab { tab },
        Command::CloseTab { tab },
        Command::ReopenTab { tab },
        Command::SetTabSource { tab, source },
        Command::EndSession { tab },
        Command::SetLayout(layout()),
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
        Command::SessionChanged { tab, open: true },
        Command::CatalogChanged { source },
        Command::StorageChanged(StorageState::NotSaved(StoreError::DiskFull)),
    ];
    all.extend(
        questions()
            .into_iter()
            .map(|change| Command::SourceChanged { source, change }),
    );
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
            | Command::ResultEvicted { .. }
            | Command::StorePassword { .. }
            | Command::SetGroup { .. }
            | Command::RenameGroup { .. }
            | Command::AnswerPassword { .. }
            | Command::ChangeSource { .. }
            | Command::RemoveSource { .. }
            | Command::RenameTab { .. }
            | Command::MoveTab { .. }
            | Command::DuplicateTab { .. }
            | Command::CloseTab { .. }
            | Command::ReopenTab { .. }
            | Command::SetTabSource { .. }
            | Command::EndSession { .. }
            | Command::SetLayout(_)
            | Command::SessionChanged { .. }
            | Command::CatalogChanged { .. }
            | Command::StorageChanged(_) => {}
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
        Effect::SaveSources(stored().sources),
        Effect::StorePassword {
            source: SourceId::new(1),
        },
        Effect::AnswerPassword {
            source: SourceId::new(1),
            answer: answer(),
        },
        Effect::ForgetPassword {
            source: SourceId::new(1),
        },
        Effect::RemoveSource {
            source: SourceId::new(1),
            leave_password: false,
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
        Effect::EndSession { tab: TabId::new(2) },
        Effect::SaveWorkspace(Arc::new(stored_workspace())),
    ];
    for effect in &all {
        match effect {
            Effect::SaveSource(_)
            | Effect::SavePassword { .. }
            | Effect::StartRun { .. }
            | Effect::ContinueRun { .. }
            | Effect::EndPause { .. }
            | Effect::CancelRun { .. }
            | Effect::DropResult { .. }
            | Effect::SaveSources(_)
            | Effect::StorePassword { .. }
            | Effect::AnswerPassword { .. }
            | Effect::ForgetPassword { .. }
            | Effect::RemoveSource { .. }
            | Effect::EndSession { .. }
            | Effect::SaveWorkspace(_) => {}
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
        Rejection::UnknownGroup,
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
            | Rejection::UnknownGroup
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
        Event::SourceRemoved(SourceId::new(1)),
        Event::TabChanged(TabId::new(2)),
        Event::TabClosed(TabId::new(2)),
        Event::LayoutChanged,
        Event::CatalogChanged(SourceId::new(1)),
        Event::StorageChanged,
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
    assert_clean("a tab", format!("{:?}", tab()));
    assert_clean("a run", format!("{:?}", run()));
    assert_clean("a source", format!("{:?}", source()));
    let stored = stored();
    assert_clean("what was stored", format!("{stored:?} {stored:#?}"));
    assert_clean("the workspace", format!("{:?}", Workspace::new(stored)));
}

#[test]
fn what_is_left_is_enough_to_find_a_problem() {
    let shown = format!("{:?}", RunError::Database(Box::new(database_error())));
    assert!(shown.contains("22P02"), "{shown}");
    let shown = format!("{:?}", connect_error());
    assert!(shown.contains("UntrustedCertificate"), "{shown}");
}
