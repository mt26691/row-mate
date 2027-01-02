//! Who may send what, for every command there is. An agent can do nothing that is for the human alone.

use std::collections::BTreeSet;
use std::sync::Arc;

use tandem_core::*;

use crate::desk::{
    CLIENT, Desk, add_source, agent, agents, column, config, edit, edit_tab, last_search, open_tab,
    run_tab, seen, set_mode, source, tally,
};
use crate::instances;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Human,
    HumanOrAgent,
    HumanOrSystem,
    System,
}

impl Who {
    pub fn includes(self, actor: &Actor) -> bool {
        match actor {
            Actor::Human => self != Self::System,
            Actor::Agent { .. } => self == Self::HumanOrAgent,
            Actor::System => matches!(self, Self::System | Self::HumanOrSystem),
        }
    }
}

/// One list for both, so that a new command does not compile without a line here and does not pass without being sent.
macro_rules! senders {
    ($($command:pat => $name:literal, $who:ident;)*) => {
        pub const ALL: &[&str] = &[$($name),*];

        pub fn sender(command: &Command) -> (&'static str, Who) {
            match command {
                $($command => ($name, Who::$who),)*
            }
        }
    };
}

// The table of architecture 3, as far as it is built. An agent edits from S4 on, runs and cancels from S5 on.
senders! {
    Command::AddSource { .. } => "AddSource", Human;
    Command::SetPassword { .. } => "SetPassword", Human;
    Command::StorePassword { .. } => "StorePassword", Human;
    Command::AnswerPassword { .. } => "AnswerPassword", Human;
    Command::ChangeSource { .. } => "ChangeSource", Human;
    Command::FollowInstances(_) => "FollowInstances", Human;
    Command::SetGroup { .. } => "SetGroup", Human;
    Command::RenameGroup { .. } => "RenameGroup", Human;
    Command::RemoveSource { .. } => "RemoveSource", Human;
    Command::SaveSourcesAgain { .. } => "SaveSourcesAgain", Human;
    Command::OpenTab { .. } => "OpenTab", HumanOrAgent;
    Command::RenameTab { .. } => "RenameTab", Human;
    Command::MoveTab { .. } => "MoveTab", Human;
    Command::DuplicateTab { .. } => "DuplicateTab", Human;
    Command::CloseTab { .. } => "CloseTab", Human;
    Command::ReopenTab { .. } => "ReopenTab", Human;
    Command::SetTabSource { .. } => "SetTabSource", Human;
    Command::EndSession { .. } => "EndSession", Human;
    Command::EditTab { .. } => "EditTab", Human;
    Command::RunTab { .. } => "RunTab", Human;
    Command::CancelRun { .. } => "CancelRun", Human;
    Command::LoadMore { .. } => "LoadMore", Human;
    Command::SetLayout(_) => "SetLayout", Human;
    Command::AddClient { .. } => "AddClient", Human;
    Command::ChangeClient { .. } => "ChangeClient", Human;
    Command::ClientRevoked { .. } => "ClientRevoked", Human;
    Command::PauseAgents { .. } => "PauseAgents", Human;
    Command::SetAgentMode { .. } => "SetAgentMode", Human;
    Command::SetSharing { .. } => "SetSharing", Human;
    Command::SetMasks { .. } => "SetMasks", Human;
    Command::FindMasked { .. } => "FindMasked", HumanOrSystem;
    Command::CheckResult { .. } => "CheckResult", Human;
    Command::SelectionChanged { .. } => "SelectionChanged", Human;
    Command::ViewportChanged { .. } => "ViewportChanged", Human;
    Command::SourceChanged { .. } => "SourceChanged", System;
    Command::RunProgress { .. } => "RunProgress", System;
    Command::RunFinished { .. } => "RunFinished", System;
    Command::ResultEvicted { .. } => "ResultEvicted", System;
    Command::SessionChanged { .. } => "SessionChanged", System;
    Command::CatalogChanged { .. } => "CatalogChanged", System;
    Command::ResultChecked { .. } => "ResultChecked", System;
    Command::ClientSeen(_) => "ClientSeen", System;
    Command::StorageChanged(_) => "StorageChanged", System;
    Command::AgentStorageChanged(_) => "AgentStorageChanged", System;
    Command::AgentsSaved(_) => "AgentsSaved", System;
    Command::AgentsNotSaved { .. } => "AgentsNotSaved", System;
    Command::StartAgentsOver => "StartAgentsOver", Human;
}

/// A desk, and for each command one that works there if its sender is the right one.
fn all_of_them() -> (Desk, Vec<Command>) {
    let group = |name: &str| GroupName::new(name).unwrap();
    let (first, asked, going) = (SourceId::new(1), SourceId::new(2), SourceId::new(3));
    let sources = vec![
        Source {
            group: Some(group("test")),
            ..source(1)
        },
        Source {
            config: SourceConfig::Postgres(instances::postgres("localhost", instances::link())),
            ..source(2)
        },
        source(3),
    ];
    let mut desk = Desk::with(Stored {
        agents: Ok(agents(AgentMode::Draft)),
        ..sources.into()
    });
    let unchecked = desk.open("SELECT 0");
    let unchecked = desk.started(unchecked);
    let order = desk.order(unchecked).unwrap();
    desk.system(Command::ResultChecked {
        run: unchecked,
        order,
        facts: None,
    })
    .unwrap();
    let search = desk.human(Command::FindMasked { source: first }).unwrap();
    let tab = desk.open("SELECT 1");
    let run = desk.paused(tab);
    let other = desk.open("SELECT 2");
    let closed = desk.open("SELECT 3");
    desk.human(Command::CloseTab { tab: closed }).unwrap();
    let password = PasswordState::OnlyThisSession;
    let question = PasswordQuestion {
        why: PasswordNeed::NotHandedOver,
        run: None,
        answered: false,
    };
    for (source, change) in [
        (first, SourceChange::Password(password)),
        (asked, SourceChange::Question(Some(question.clone()))),
    ] {
        desk.system(Command::SourceChanged { source, change })
            .unwrap();
    }
    desk.human(Command::RemoveSource {
        source: going,
        leave_password: false,
    })
    .unwrap();

    desk.human(Command::PauseAgents { pause: true }).unwrap();
    let resumed = desk.human(Command::PauseAgents { pause: false }).unwrap();
    let mut effects = resumed.effects.into_iter();
    let tried = effects.find_map(|effect| match effect {
        Effect::SaveAgents(agents) => Some(agents),
        _ => None,
    });

    let revision = Revision::FIRST;
    let commands = vec![
        add_source(None),
        Command::SetPassword {
            source: first,
            password: Secret::new("x"),
        },
        Command::StorePassword { source: first },
        Command::AnswerPassword {
            source: asked,
            answer: PasswordAnswer::DoNotConnect,
        },
        Command::ChangeSource {
            source: first,
            name: "test".into(),
            environment: Environment::Production,
            config: config(),
            password: PasswordChange::Keep,
        },
        Command::FollowInstances(vec![InstanceAddress {
            source: asked,
            host: "db.example.com".into(),
            port: 5432,
            instance: instances::link(),
        }]),
        Command::SetGroup {
            sources: vec![first],
            group: None,
        },
        Command::RenameGroup {
            from: group("test"),
            to: group("prod"),
        },
        Command::RemoveSource {
            source: first,
            leave_password: false,
        },
        Command::SaveSourcesAgain {
            sources: vec![first],
        },
        open_tab(""),
        Command::RenameTab {
            tab,
            title: Some("orders".into()),
        },
        Command::MoveTab {
            tab,
            side: Side::Right,
            index: 0,
        },
        Command::DuplicateTab { tab },
        Command::CloseTab { tab },
        Command::ReopenTab { tab: closed },
        Command::SetTabSource { tab, source: asked },
        Command::EndSession { tab },
        edit_tab(tab, revision, vec![edit(0, 0, "x")]),
        run_tab(other, revision, RunTarget::All),
        Command::CancelRun { run },
        Command::LoadMore { run },
        Command::SetLayout(Layout {
            left: Some(tab),
            ..desk.layout().clone()
        }),
        Command::SourceChanged {
            source: first,
            change: SourceChange::Password(PasswordState::InKeychain),
        },
        Command::SourceChanged {
            source: first,
            change: SourceChange::Saved(false),
        },
        Command::SourceChanged {
            source: first,
            change: SourceChange::PasswordLeftBehind,
        },
        Command::SourceChanged {
            source: first,
            change: SourceChange::Question(Some(question)),
        },
        Command::SourceChanged {
            source: going,
            change: SourceChange::Removed(Ok(())),
        },
        Command::RunProgress {
            run,
            progress: Progress::Rows(tally(20_000)),
        },
        Command::RunFinished {
            run,
            end: RunEnd::Succeeded(Extent::All),
            tally: tally(20_000),
        },
        Command::ResultEvicted { run },
        Command::SessionChanged { tab, open: true },
        Command::CatalogChanged { source: first },
        Command::StorageChanged(StorageState::NotSaved(StoreError::DiskFull)),
        Command::AddClient {
            name: "another".into(),
            token: TokenHash::new([1; 32]),
        },
        Command::ChangeClient {
            client: CLIENT,
            name: "another".into(),
            token: None,
        },
        Command::ClientRevoked { client: CLIENT },
        Command::PauseAgents { pause: true },
        set_mode(1, AgentMode::Off, false),
        Command::SetSharing {
            source: first,
            shares_work: false,
        },
        Command::SetMasks {
            source: first,
            columns: vec![(column(1, 1, "note"), MaskWish::Mask)],
            seen: vec![],
        },
        Command::FindMasked { source: first },
        Command::CheckResult { run: unchecked },
        Command::SelectionChanged {
            tab,
            selection: Selection::Text {
                revision,
                range: Some(TextRange::new(0, 1)),
            },
        },
        Command::ViewportChanged {
            tab,
            visible: Some(VisibleRows {
                run,
                cells: Cells::new(0..3, 0..1, 3),
            }),
        },
        Command::SourceChanged {
            source: first,
            change: SourceChange::MaskedColumns {
                order: last_search(&search),
                found: Err(RunError::ConnectionLost),
            },
        },
        Command::ResultChecked {
            run,
            order: desk.order(run).unwrap(),
            facts: None,
        },
        seen(desk.now),
        Command::AgentStorageChanged(StorageState::NotSaved(StoreError::DiskFull)),
        Command::AgentsSaved(Arc::default()),
        Command::AgentsNotSaved {
            tried: tried.unwrap(),
            there: Arc::default(),
        },
        Command::StartAgentsOver,
    ];
    (desk, commands)
}

#[test]
fn everyone_sends_only_what_is_theirs() {
    let (desk, commands) = all_of_them();
    let unreadable = Workspace::new(Stored {
        agents: Err(StoreError::NotReadable),
        ..Stored::default()
    });
    let sent: BTreeSet<_> = commands.iter().map(|command| sender(command).0).collect();
    assert_eq!(sent, ALL.iter().copied().collect(), "one is never sent");

    for command in commands {
        let (name, who) = sender(&command);
        for actor in [Actor::Human, agent(), Actor::System] {
            let may = who.includes(&actor);
            // Each one starts from the same place, where the command is fine if its sender is.
            let before = match command {
                Command::StartAgentsOver => &unreadable,
                _ => &*desk,
            };
            let mut workspace = before.clone();
            let id = CommandId::new(900);
            let result = workspace.apply(
                Envelope::new(id, actor.clone(), desk.now, command.clone()),
                &desk.gate,
            );
            if may {
                let applied = result.expect(name);
                let nothing =
                    applied.events.is_empty() && applied.effects.is_empty() && workspace == *before;
                assert!(!nothing, "{name} from {actor:?} did nothing");
            } else {
                assert_eq!(result, Err(Rejection::NotAllowed), "{name} from {actor:?}");
                assert!(
                    workspace == *before,
                    "{name} from {actor:?} changed something"
                );
            }
        }
    }
}

/// Nobody learns from the answer whether something exists that they may not touch.
#[test]
fn a_forbidden_sender_hears_only_that() {
    let mut desk = Desk::new();
    let (tab, source) = (TabId::new(404), SourceId::new(404));
    let run = RunId::new(404);
    for command in [
        Command::CancelRun { run },
        Command::CloseTab { tab },
        Command::SetTabSource { tab, source },
    ] {
        assert_eq!(desk.send(agent(), command), Err(Rejection::NotAllowed));
    }
}
