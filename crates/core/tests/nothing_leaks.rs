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
        instance: Some(instance().into()),
    })
}

fn instance() -> InstanceLink {
    InstanceLink {
        name: InstanceName::AlloyDb {
            project: MARKER.into(),
            region: MARKER.into(),
            cluster: MARKER.into(),
            instance: MARKER.into(),
        },
        id: Some(MARKER.into()),
        way: Way::Private,
        certificate: Some(GoogleCertificate::Shared {
            authority: Authority {
                certificate: MARKER.into(),
                fingerprint: None,
            },
            dns_name: MARKER.into(),
        }),
    }
}

fn big_query() -> SourceConfig {
    SourceConfig::BigQuery(BigQueryConfig {
        account: MARKER.into(),
        project: MARKER.into(),
        shown: vec![MARKER.into()],
        dataset: Some(MARKER.into()),
        limits: CostLimits {
            ask_above: 1,
            refuse_above: 2,
            cents_per_tib: Some(625),
        },
    })
}

fn connect_error() -> ConnectError {
    ConnectError {
        cause: ConnectCause::UntrustedCertificate,
        code: Some("28P01".into()),
        message: MARKER.into(),
    }
}

fn cloud_error() -> ConnectError {
    let said = CloudRefusal::NoPermission {
        said: MARKER.into(),
    };
    ConnectError {
        cause: ConnectCause::Cloud(said),
        ..connect_error()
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
        RunError::Connect(cloud_error()),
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
        check: ResultCheck::Done(Arc::new(Checked {
            masks: MaskPlan::Columns(vec![ColumnMask::Masked([Origin::Column(column())].into())]),
            facts: facts(),
        })),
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
        opened_by: Some(ClientId::new(7)),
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
        agents: Ok(agents()),
        last_calls: [(ClientId::new(7), Timestamp::from_micros(0))].into(),
        set_aside: Some(SetAside {
            path: MARKER.into(),
            last_written: None,
        }),
    }
}

/// Prints as sixteen times `zq` if anybody prints it, and as a list of numbers if it is derived.
fn token() -> TokenHash {
    TokenHash::new([122; 32])
}

fn agents() -> StoredAgents {
    let client = Client {
        id: ClientId::new(7),
        name: MARKER.into(),
        token: token(),
        token_since: Timestamp::from_micros(0),
    };
    let policy = SourcePolicy {
        given_for: Some(GivenFor::of(&source())),
        mode: AgentMode::Draft,
        for_production: true,
        masks: masks().into(),
        ..SourcePolicy::at_first()
    };
    StoredAgents {
        paused: false,
        clients: [(client.id, Arc::new(client))].into(),
        policies: [(SourceId::new(1), Arc::new(policy))].into(),
    }
}

fn order() -> CheckOrder {
    CheckOrder {
        number: 1,
        masks: masks().into(),
    }
}

fn relation() -> RelationRef {
    RelationRef {
        number: Some(1),
        schema: Some(MARKER.into()),
        name: MARKER.into(),
    }
}

fn column() -> ColumnRef {
    ColumnRef {
        relation: relation(),
        number: Some(1),
        name: MARKER.into(),
    }
}

/// Of something that has no numbers.
fn field() -> ColumnRef {
    ColumnRef {
        relation: RelationRef {
            number: None,
            ..relation()
        },
        number: None,
        name: MARKER.into(),
    }
}

fn mask_rules() -> Vec<MaskRule> {
    let since = Timestamp::from_micros(0);
    vec![
        MaskRule::Masked { since },
        MaskRule::Shown { since },
        MaskRule::HadName {
            name: MARKER.into(),
            until: Some(since),
        },
    ]
}

fn masks() -> Masks {
    let rules = mask_rules().into_iter().enumerate();
    let rules = rules.map(|(at, rule)| ColumnRule {
        column: ColumnRef {
            number: Some(at as u32 + 1),
            ..column()
        },
        rule,
    });
    Masks::new(NameRule::default(), rules)
}

fn mask_list() -> MaskList {
    let why = vec![
        MaskReason::Name("email".into()),
        MaskReason::ByHand {
            since: Timestamp::from_micros(0),
        },
        MaskReason::HadName {
            name: MARKER.into(),
            until: None,
        },
        MaskReason::Copy {
            of: field(),
            how: CopiedBy::View,
        },
        MaskReason::NotKnown,
    ];
    for reason in &why {
        match reason {
            MaskReason::Name(_)
            | MaskReason::ByHand { .. }
            | MaskReason::HadName { .. }
            | MaskReason::Copy { .. }
            | MaskReason::NotKnown => {}
        }
    }
    MaskList {
        at: Timestamp::from_micros(0),
        masked: vec![MaskedColumn {
            column: column(),
            why,
        }],
        tables: vec![relation()],
    }
}

/// Every name that a statement can have, in every place where one can stand.
fn facts() -> StatementFacts {
    let code = || CodeRef {
        number: 1,
        signature: MARKER.into(),
    };
    let setting = UnknownPart::Setting(Some(MARKER.into()));
    let unknown = [
        UnknownPart::Function(code()),
        UnknownPart::Operator(code()),
        UnknownPart::Type(code()),
        UnknownPart::Relation(relation()),
        setting,
    ];
    let mut facts = StatementFacts::not_known(UnknownPart::Tree);
    facts.unknown = unknown.into();
    let of = Origin::Column(column());
    let origins: Origins = [
        Origin::Column(column()),
        Origin::JsonKey {
            column: Some(field()),
            key: Some(MARKER.into()),
        },
    ]
    .into();
    facts.side_effects = [
        SideEffect::Deletes(relation()),
        SideEffect::Changes(relation()),
        SideEffect::Trigger {
            on: relation(),
            name: MARKER.into(),
        },
    ]
    .into();
    facts.relations = [relation()].into();
    facts.other_uses = [MaskedUse {
        of,
        how: UsedFor::Other,
    }]
    .into();
    facts.parameters = [(1, ParameterUse::Compared([column()].into()))].into();
    facts.fills = [(column(), Output::Made(origins.clone()))].into();
    facts.outputs = Outputs::Columns(vec![
        Output::Clean,
        Output::Plain(origins.clone()),
        Output::Made(origins.clone()),
        Output::Json(origins),
        Output::Unknown,
    ]);
    facts
}

fn agent() -> Actor {
    Actor::Agent {
        client: ClientId::new(7),
        label: MARKER.into(),
    }
}

/// As if `policy` had looked at it.
struct Looked;

impl Masked for Looked {
    fn masked(&self) -> &str {
        MARKER
    }
}

fn noted() -> Noted {
    Noted::of(&[Looked])
}

fn call(asked: Request) -> AuditEntry {
    AuditEntry {
        at: Timestamp::from_micros(0),
        client: ClientId::new(7),
        name: MARKER.into(),
        asked,
        source: Some(SourceId::new(1)),
        statement: Some(MARKER.into()),
        class: Some(StatementClass::Read),
        decision: Decision::Allowed {
            by: DecidedBy::Rules,
            sent: Sent {
                masked: noted(),
                ..Sent::default()
            },
        },
        took: Duration::ZERO,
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
        Command::ChangeSource {
            source,
            name: MARKER.into(),
            environment: Environment::Staging,
            config: big_query(),
            password: PasswordChange::Keep,
        },
        Command::FollowInstances(vec![InstanceAddress {
            source,
            host: MARKER.into(),
            port: 5432,
            instance: instance(),
        }]),
        Command::RemoveSource {
            source,
            leave_password: false,
        },
        Command::SaveSourcesAgain {
            sources: vec![source],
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
        Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull)),
        Command::AddClient {
            name: MARKER.into(),
            token: token(),
        },
        Command::ChangeClient {
            client: ClientId::new(7),
            name: MARKER.into(),
            token: Some(token()),
        },
        Command::ClientRevoked {
            client: ClientId::new(7),
        },
        Command::ClientSeen(Caller::Client {
            id: ClientId::new(7),
            token: token(),
            at: Timestamp::from_micros(0),
        }),
        Command::AgentsSaved(Arc::new(agents())),
        Command::AgentsNotSaved {
            tried: Arc::new(agents()),
            there: Arc::new(agents()),
        },
        Command::StartAgentsOver,
        Command::PauseAgents { pause: true },
        Command::SetAgentMode {
            source,
            mode: AgentMode::Draft,
            for_production: true,
        },
        Command::SetSharing {
            source,
            shares_work: true,
        },
        Command::SetMasks {
            source,
            columns: vec![(column(), MaskWish::Mask), (field(), MaskWish::Show)],
            seen: vec![1],
        },
        Command::FindMasked { source },
        Command::CheckResult { run },
        Command::ResultChecked {
            run,
            order: 1,
            facts: None,
        },
        Command::SelectionChanged {
            tab,
            selection: Selection::Cells { run, cells: None },
        },
        Command::ViewportChanged { tab, visible: None },
        Command::SourceChanged {
            source,
            change: SourceChange::MaskedColumns {
                order: 1,
                found: Err(RunError::Connect(connect_error())),
            },
        },
        Command::SourceChanged {
            source,
            change: SourceChange::MaskedColumns {
                order: 1,
                found: Ok(FoundColumns::new(&order(), mask_list())),
            },
        },
        Command::ResultChecked {
            run,
            order: 1,
            facts: Some(Box::new(facts())),
        },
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
            | Command::FollowInstances(_)
            | Command::RemoveSource { .. }
            | Command::SaveSourcesAgain { .. }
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
            | Command::AddClient { .. }
            | Command::ChangeClient { .. }
            | Command::ClientRevoked { .. }
            | Command::ClientSeen(_)
            | Command::AgentsSaved(_)
            | Command::AgentsNotSaved { .. }
            | Command::StartAgentsOver
            | Command::PauseAgents { .. }
            | Command::SetAgentMode { .. }
            | Command::SetSharing { .. }
            | Command::SetMasks { .. }
            | Command::FindMasked { .. }
            | Command::CheckResult { .. }
            | Command::ResultChecked { .. }
            | Command::SelectionChanged { .. }
            | Command::ViewportChanged { .. }
            | Command::AgentStorageChanged(_)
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
            may_be_stored: true,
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
            may_be_stored: true,
            when: Forget::OnceSaved,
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
        Effect::SaveAgents(Arc::new(agents())),
        Effect::FindMasked {
            source: Arc::new(source()),
            order: order(),
        },
        Effect::CheckResult {
            run: Arc::new(run()),
            source: Arc::new(source()),
        },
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
            | Effect::SaveAgents(_)
            | Effect::FindMasked { .. }
            | Effect::CheckResult { .. }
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
        Rejection::UnknownClient,
        Rejection::AgentsNotKnown,
        Rejection::NotOffered,
        Rejection::OtherKind,
        Rejection::NeedsNoPassword,
        Rejection::OtherInstance,
        Rejection::AsksFirst,
        Rejection::Refused(Reason::Paused),
        Rejection::Refused(Reason::NotKnown(facts().unknown)),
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
            | Rejection::UnknownClient
            | Rejection::AgentsNotKnown
            | Rejection::NotOffered
            | Rejection::OtherKind
            | Rejection::NeedsNoPassword
            | Rejection::OtherInstance
            | Rejection::AsksFirst
            | Rejection::Refused(_) => {}
        }
    }
    all
}

fn assert_clean(what: &str, shown: String) {
    assert!(!shown.contains(MARKER), "{what} shows the marker: {shown}");
    let bytes = [", 122", "7a7a", "7A7A", "zz"];
    let has_token = bytes.iter().any(|bytes| shown.contains(bytes));
    assert!(!has_token, "{what} shows the hash of a token: {shown}");
}

#[test]
fn commands_hide_passwords_hosts_statements_and_what_the_server_said() {
    for command in commands() {
        let envelope = Envelope::new(
            CommandId::new(9),
            agent(),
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
        Event::AgentsChanged,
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
    let cloud = cloud_error();
    assert_clean("what Google refuses", format!("{cloud:?} {cloud}"));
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
    let workspace = Workspace::new(stored);
    assert_clean("the workspace", format!("{workspace:?}"));
    let snapshot = workspace.snapshot();
    assert_eq!(
        (
            snapshot.sources().len(),
            snapshot.tabs(ClientId::new(7)).count()
        ),
        (1, 1)
    );
    assert_clean("what agents see", format!("{snapshot:?}"));
}

/// What was asked is for the human, who reads it in the app and not in a log.
#[test]
fn the_record_of_a_call_hides_what_was_asked_and_what_was_masked() {
    let all = vec![
        Request::WorkspaceContext,
        Request::SourcesList,
        Request::SchemaSearch { text: noted() },
        Request::SchemaDescribe { names: noted() },
        Request::TabRead {
            tab: TabId::new(2),
            name: Some(noted()),
        },
        Request::ResultRead {
            run: RunId::new(3),
            name: Some(noted()),
        },
    ];
    for asked in all {
        match &asked {
            Request::WorkspaceContext
            | Request::SourcesList
            | Request::SchemaSearch { .. }
            | Request::SchemaDescribe { .. }
            | Request::TabRead { .. }
            | Request::ResultRead { .. } => {}
        }
        assert_clean("the record of a call", format!("{:?}", call(asked)));
    }
}

#[test]
fn what_is_left_is_enough_to_find_a_problem() {
    let shown = format!("{:?}", RunError::Database(Box::new(database_error())));
    assert!(shown.contains("22P02"), "{shown}");
    let shown = format!("{:?}", connect_error());
    assert!(shown.contains("UntrustedCertificate"), "{shown}");
}
