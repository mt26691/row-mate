//! Each rule of sources and runs once, as a person or the runtime would meet it. Tabs, groups, what was stored and who
//! may send what have files of their own.

use std::time::Duration;

use tandem_core::*;

use crate::desk::{Desk, add_source, edit, edit_tab, open_tab, run_tab, source, tally, work};

const SECOND: Duration = Duration::from_secs(1);

// ---------------------------------------------------------------- sources

#[test]
fn a_source_is_there_at_once_and_its_password_is_on_the_way() {
    let mut desk = Desk::new();
    let applied = desk
        .send_as(50, Actor::Human, add_source(Some("pass")))
        .unwrap();
    let id = SourceId::new(50);
    let added = desk.source(id).unwrap().clone();
    assert_eq!(added.password, PasswordState::Saving);
    assert_eq!(applied.reply, Reply::SourceAdded(id));
    assert_eq!(applied.events, [Event::SourceAdded(id)]);
    assert_eq!(
        applied.effects,
        [
            Effect::SaveSource(added),
            Effect::SavePassword {
                source: id,
                password: Secret::new("pass"),
                may_be_stored: false,
            },
        ]
    );
}

#[test]
fn a_source_without_a_password_says_so() {
    let mut desk = Desk::new();
    let applied = desk.send_as(50, Actor::Human, add_source(None)).unwrap();
    let added = desk.source(SourceId::new(50)).unwrap().clone();
    assert_eq!(added.password, PasswordState::NotGiven);
    assert_eq!(applied.effects, [Effect::SaveSource(added)]);
}

/// What is stored must be right too, or the next start believes that a refused password is in the keychain.
#[test]
fn what_the_keychain_said_is_shown_and_stored() {
    let mut desk = Desk::new();
    let id = SourceId::new(1);
    let applied = desk
        .human(Command::SetPassword {
            source: id,
            password: Secret::new("pass"),
        })
        .unwrap();
    assert_eq!(desk.source(id).unwrap().password, PasswordState::Saving);
    assert_eq!(applied.events, [Event::SourceChanged(id)]);
    assert_eq!(
        applied.effects,
        [Effect::SavePassword {
            source: id,
            password: Secret::new("pass"),
            may_be_stored: false,
        }]
    );

    let refused = Command::SourceChanged {
        source: id,
        change: SourceChange::Password(PasswordState::OnlyThisSession),
    };
    let applied = desk.system(refused.clone()).unwrap();
    let now = desk.source(id).unwrap().clone();
    assert_eq!(now.password, PasswordState::OnlyThisSession);
    assert_eq!(applied.events, [Event::SourceChanged(id)]);
    assert_eq!(applied.effects, [Effect::SaveSource(now)]);

    let again = desk.system(refused).unwrap();
    assert_eq!((again.events, again.effects), (vec![], vec![]));
}

#[test]
fn a_source_that_the_disk_refused_says_so_until_it_is_saved() {
    let mut desk = Desk::new();
    let source = SourceId::new(1);
    assert!(desk.is_saved(source));
    for (saved, news) in [(true, false), (false, true), (false, false), (true, true)] {
        let change = SourceChange::Saved(saved);
        let applied = desk
            .system(Command::SourceChanged { source, change })
            .unwrap();
        assert_eq!(desk.is_saved(source), saved);
        assert_eq!(
            applied.events.contains(&Event::SourceChanged(source)),
            news,
            "{saved}"
        );
        // Saving again at once would fail again, for ever.
        assert_eq!(applied.effects, []);
    }
}

#[test]
fn only_a_password_that_the_keychain_has_taken_is_there_after_the_start() {
    let stored = [
        (PasswordState::NotGiven, PasswordState::NotGiven),
        (PasswordState::InKeychain, PasswordState::InKeychain),
        (PasswordState::OnlyThisSession, PasswordState::NotGiven),
        // The app ended while the keychain was asked. What is there can be the one before, for another server.
        (PasswordState::Saving, PasswordState::NotGiven),
    ];
    for (password, after_start) in stored {
        let stored = Source {
            password,
            ..source(3)
        };
        let workspace = Workspace::new(vec![stored]);
        let source = workspace.source(SourceId::new(3)).unwrap();
        assert_eq!(source.password, after_start);
    }
}

#[test]
fn a_source_that_does_not_exist_is_named_as_the_problem() {
    let mut desk = Desk::new();
    let source = SourceId::new(404);
    let unknown = Err(Rejection::UnknownSource);
    let password = Secret::new("x");
    let change = SourceChange::Password(PasswordState::InKeychain);
    assert_eq!(
        desk.human(Command::OpenTab {
            source,
            title: None,
            text: "".into(),
        }),
        unknown
    );
    assert_eq!(
        desk.human(Command::SetPassword { source, password }),
        unknown
    );
    assert_eq!(
        desk.system(Command::SourceChanged { source, change }),
        unknown
    );
}

// ---------------------------------------------------------------- ids

#[test]
fn an_id_creates_one_thing_only() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    desk.send_as(50, Actor::Human, add_source(None)).unwrap();
    desk.send_as(51, Actor::Human, open_tab("")).unwrap();
    let run = run_tab(tab, Revision::FIRST, RunTarget::All);
    desk.send_as(52, Actor::Human, run.clone()).unwrap();
    desk.finish(RunId::new(52), RunEnd::Succeeded(Extent::All), tally(1))
        .unwrap();

    // 1 is a source from an earlier session, and its id came from a command too.
    for used in [1, 50, 51, 52] {
        for command in [add_source(None), open_tab(""), run.clone()] {
            assert_eq!(
                desk.send_as(used, Actor::Human, command),
                Err(Rejection::IdTaken)
            );
        }
    }
}

/// Such a command creates nothing, and a keystroke is never thrown away over a number.
#[test]
fn a_used_id_does_not_stop_an_edit() {
    let (mut desk, tab) = Desk::with_tab("");
    let typed = edit_tab(tab, Revision::FIRST, vec![edit(0, 0, "a")]);
    assert!(desk.send_as(1, Actor::Human, typed).is_ok());
}

// ---------------------------------------------------------------- starting a run

#[test]
fn a_run_starts_with_everything_it_needs() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1; SELECT 2;");
    let applied = desk
        .human(Command::RunTab {
            tab,
            revision: Revision::FIRST,
            target: RunTarget::AtCursor(12),
            limits: RunLimits::rows(50),
            reason: None,
        })
        .unwrap();
    let Reply::RunStarted(id) = applied.reply else {
        panic!("{applied:?}")
    };
    let run = desk.run(id).unwrap().clone();
    assert_eq!(
        *run,
        Run {
            id,
            tab,
            source: SourceId::new(1),
            actor: Actor::Human,
            revision: Revision::FIRST,
            text: "SELECT 1; SELECT 2;".into(),
            target: RunTarget::AtCursor(12),
            statement: None,
            limits: RunLimits::rows(50),
            reason: None,
            state: RunState::Queued,
            tally: Tally::default(),
            evicted: false,
            check: ResultCheck::NotWanted,
            created_at: desk.now,
            started_at: None,
            finished_at: None,
        }
    );
    assert_eq!(desk.tab(tab).unwrap().run, Some(id));
    assert_eq!(applied.events, [Event::RunChanged { run: id, tab }]);
    let source = desk.source(SourceId::new(1)).unwrap().clone();
    assert_eq!(work(&applied), [Effect::StartRun { run, source }]);
}

#[test]
fn a_text_the_human_has_not_seen_does_not_run() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    desk.human(edit_tab(tab, Revision::FIRST, vec![edit(7, 8, "2")]))
        .unwrap();
    let old = run_tab(tab, Revision::FIRST, RunTarget::All);
    assert_eq!(
        desk.human(old),
        Err(Rejection::OldRevision {
            current: Revision::new(2),
            text: "SELECT 2".into(),
        })
    );
    assert_eq!(desk.tab(tab).unwrap().run, None);
}

#[test]
fn a_run_points_into_its_text() {
    let (mut desk, tab) = Desk::with_tab("SELECT 'ế'");
    let end = "SELECT 'ế'".len();
    for target in [
        RunTarget::AtCursor(9),
        RunTarget::AtCursor(end + 1),
        RunTarget::Selection(TextRange::new(0, 10)),
        RunTarget::Selection(TextRange::new(0, end + 1)),
    ] {
        let run = run_tab(tab, Revision::FIRST, target);
        assert_eq!(desk.human(run), Err(Rejection::OutsideText), "{target:?}");
    }
    let run = run_tab(tab, Revision::FIRST, RunTarget::AtCursor(end));
    assert!(desk.human(run).is_ok());
}

#[test]
fn a_run_keeps_its_text_whatever_happens_to_the_tab() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.human(edit_tab(tab, Revision::FIRST, vec![edit(0, 8, "DROP")]))
        .unwrap();
    assert_eq!(desk.run(run).unwrap().text.to_string(), "SELECT 1");
    assert_eq!(desk.run(run).unwrap().revision, Revision::FIRST);
}

// ---------------------------------------------------------------- one active run per tab

#[test]
fn while_a_run_is_active_its_tab_starts_no_other() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    let busy = Err(Rejection::AlreadyRunning(run));
    assert_eq!(desk.run_all(tab), busy, "queued");
    desk.report(run, Progress::Started).unwrap();
    assert_eq!(desk.run_all(tab), busy, "running");
    desk.report(run, Progress::Rows(tally(1))).unwrap();
    assert_eq!(desk.run_all(tab), busy, "streaming");
    desk.human(Command::CancelRun { run }).unwrap();
    assert_eq!(desk.run_all(tab), busy, "the server has not answered yet");
    desk.finish(run, RunEnd::Cancelled(CancelReason::ByHuman), tally(1))
        .unwrap();
    assert!(desk.run_all(tab).is_ok());

    let other = desk.open("SELECT 2");
    assert!(desk.run_all(other).is_ok(), "other tabs do not wait");
}

/// "Another statement in the tab ends the paused read" (RUN-2). Nobody cancelled it, so it is not called that.
#[test]
fn another_run_ends_a_paused_one_where_it_is() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let old = desk.paused(tab);
    desk.wait(5 * SECOND);
    let applied = desk.run_all(tab).unwrap();
    let Reply::RunStarted(new) = applied.reply else {
        panic!("{applied:?}")
    };
    let ended = desk.run(old).unwrap();
    assert_eq!(
        ended.state,
        RunState::Finished(RunEnd::Succeeded(Extent::Limit))
    );
    assert_eq!(ended.finished_at, Some(desk.now));
    assert_eq!(ended.tally, tally(10_000));
    assert!(!ended.evicted, "its rows stay until there are others");
    assert_eq!(
        applied.events,
        [
            Event::RunChanged { run: old, tab },
            Event::RunChanged { run: new, tab },
        ]
    );
    let run = desk.run(new).unwrap().clone();
    let source = desk.source(SourceId::new(1)).unwrap().clone();
    assert_eq!(
        work(&applied),
        [
            Effect::EndPause { run: old },
            Effect::StartRun { run, source },
        ]
    );
    // The runtime ends the read and says so, as always. It is no news.
    assert_eq!(
        desk.finish(old, RunEnd::Succeeded(Extent::Limit), tally(10_000)),
        Err(Rejection::TooLate)
    );
}

/// A run of three rows, and another one behind it that has brought nothing yet.
fn rows_and_a_newer_run() -> (Desk, TabId, RunId, RunId) {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let old = desk.started(tab);
    desk.finish(old, RunEnd::Succeeded(Extent::All), tally(3))
        .unwrap();
    let applied = desk.run_all(tab).unwrap();
    assert!(
        matches!(&work(&applied)[..], [Effect::StartRun { .. }]),
        "{applied:?}"
    );
    let new = desk.tab(tab).unwrap().run.unwrap();
    desk.report(new, Progress::Started).unwrap();
    (desk, tab, old, new)
}

fn before(desk: &Desk, tab: TabId) -> Option<RunId> {
    desk.rows_before(tab).map(|run| run.id)
}

/// Two thousand rows are not lost because a password was wrong.
#[test]
fn the_rows_before_stay_when_the_new_run_gets_no_answer() {
    let connect = || ConnectError {
        cause: ConnectCause::WrongPassword,
        code: None,
        message: String::new(),
    };
    let no_answer = [
        RunEnd::Failed(connect().into()),
        RunEnd::Failed(RunError::ConnectionLost),
        RunEnd::Failed(RunError::Refused(Refusal::OnlyReads)),
        RunEnd::Failed(RunError::Broken),
        RunEnd::Cancelled(CancelReason::ByHuman),
        RunEnd::Cancelled(CancelReason::NoPassword),
        RunEnd::Abandoned(Some(CancelReason::ByHuman)),
    ];
    for end in no_answer {
        let (mut desk, tab, old, new) = rows_and_a_newer_run();
        assert_eq!(before(&desk, tab), Some(old), "while it works");
        let applied = desk.finish(new, end.clone(), tally(0)).unwrap();
        assert_eq!(work(&applied), [], "{end:?}");
        assert_eq!(before(&desk, tab), Some(old), "{end:?}");

        // And once more, as when the password is wrong again.
        let third = desk.started(tab);
        assert_eq!(before(&desk, tab), Some(old), "{end:?}");
        let applied = desk
            .finish(third, RunEnd::Succeeded(Extent::All), tally(1))
            .unwrap();
        assert!(
            work(&applied).contains(&Effect::DropResult { run: old }),
            "{applied:?}"
        );
        assert_eq!(before(&desk, tab), None);
        assert!(desk.run(old).unwrap().evicted);
        assert_eq!(desk.run(old).unwrap().tally, tally(3), "the record stays");
    }
}

/// The newest run waits at its limit without a row, and then its source is removed. That ends it, and the tab shows an
/// empty result: that is its answer. Rows of the run before would look like rows of this one, and nobody could get more.
#[test]
fn a_tab_without_its_source_shows_no_rows_of_an_earlier_run() {
    let (mut desk, tab, old, new) = rows_and_a_newer_run();
    assert_eq!(before(&desk, tab), Some(old));
    let waits = Progress::Paused {
        tally: tally(0),
        left: SECOND,
    };
    desk.report(new, waits).unwrap();
    let source = desk.tab(tab).unwrap().source;
    let remove = Command::RemoveSource {
        source,
        leave_password: false,
    };
    desk.human(remove).unwrap();
    let change = SourceChange::Removed(Ok(()));
    desk.system(Command::SourceChanged { source, change })
        .unwrap();
    assert!(desk.source(source).is_none());
    let shown = desk.run(desk.tab(tab).unwrap().run.unwrap()).unwrap();
    assert_eq!((shown.id, shown.tally.rows), (new, 0));
    assert_eq!(
        shown.state,
        RunState::Finished(RunEnd::Succeeded(Extent::Limit))
    );
    assert_eq!(before(&desk, tab), None);
    assert!(desk.run(old).unwrap().evicted);
}

#[test]
fn the_rows_before_go_once_with_the_first_answer() {
    let drops = |applied: &Applied, run| {
        assert_eq!(work(applied), [Effect::DropResult { run }]);
        assert!(
            applied
                .events
                .iter()
                .any(|event| matches!(event, Event::RunChanged { run: one, .. } if *one == run))
        );
    };
    let (mut desk, tab, old, new) = rows_and_a_newer_run();
    let nothing_yet = desk.report(new, Progress::Rows(tally(0))).unwrap();
    assert_eq!(work(&nothing_yet), []);
    let applied = desk.report(new, Progress::Rows(tally(1))).unwrap();
    drops(&applied, old);
    assert_eq!(before(&desk, tab), None);
    let applied = desk.report(new, Progress::Rows(tally(2))).unwrap();
    assert_eq!(work(&applied), []);

    let (mut desk, tab, old, new) = rows_and_a_newer_run();
    let waits = Progress::Paused {
        tally: tally(0),
        left: SECOND,
    };
    drops(&desk.report(new, waits).unwrap(), old);
    assert_eq!(before(&desk, tab), None);

    let error = DatabaseError {
        code: "42601".into(),
        message: String::new(),
        detail: None,
        hint: None,
        position: None,
        schema: None,
        table: None,
        column: None,
        constraint: None,
        cause: None,
        ran: false,
    };
    for end in [RunEnd::Failed(error.into()), RunEnd::Succeeded(Extent::All)] {
        let (mut desk, tab, old, new) = rows_and_a_newer_run();
        drops(&desk.finish(new, end, tally(0)).unwrap(), old);
        assert_eq!(before(&desk, tab), None);
    }
}

#[test]
fn the_rows_before_go_with_their_tab_their_source_and_the_memory() {
    let (mut desk, tab, old, _) = rows_and_a_newer_run();
    let applied = desk.human(Command::CloseTab { tab }).unwrap();
    assert!(work(&applied).contains(&Effect::DropResult { run: old }));
    assert_eq!(before(&desk, tab), None);

    let (mut desk, tab, old, _) = rows_and_a_newer_run();
    let Reply::SourceAdded(source) = desk.human(add_source(None)).unwrap().reply else {
        panic!("no other source")
    };
    let applied = desk.human(Command::SetTabSource { tab, source }).unwrap();
    assert!(work(&applied).contains(&Effect::DropResult { run: old }));
    assert_eq!(before(&desk, tab), None);

    let (mut desk, tab, old, _) = rows_and_a_newer_run();
    desk.system(Command::ResultEvicted { run: old }).unwrap();
    assert_eq!(before(&desk, tab), None);
}

/// The paused read still holds its rows when the new run is refused.
#[test]
fn a_refused_run_leaves_the_paused_one_alone() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let old = desk.paused(tab);
    for refused in [
        run_tab(tab, Revision::new(9), RunTarget::All),
        run_tab(tab, Revision::FIRST, RunTarget::AtCursor(99)),
    ] {
        assert!(desk.human(refused).is_err());
    }
    assert!(matches!(desk.state(old), RunState::Paused { .. }));
    assert!(!desk.run(old).unwrap().evicted);
}

// ---------------------------------------------------------------- how a run gets on

#[test]
fn a_run_passes_its_states_in_order() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1; SELECT 2");
    let run = desk.started(tab);
    let found = TextRange::new(10, 18);

    let applied = desk.report(run, Progress::Found(found)).unwrap();
    assert_eq!(applied.events, [Event::RunChanged { run, tab }]);
    assert_eq!(desk.run(run).unwrap().statement, Some(found));
    assert_eq!(desk.state(run), RunState::Queued);

    desk.wait(SECOND);
    let sent = desk.now;
    desk.report(run, Progress::Started).unwrap();
    assert_eq!(desk.state(run), RunState::Running);
    assert_eq!(desk.run(run).unwrap().started_at, Some(sent));

    desk.wait(SECOND);
    desk.report(run, Progress::Rows(tally(500))).unwrap();
    assert_eq!(desk.state(run), RunState::Streaming);
    assert_eq!(desk.run(run).unwrap().tally, tally(500));

    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(700))
        .unwrap();
    let ended = desk.run(run).unwrap();
    assert_eq!(
        ended.state,
        RunState::Finished(RunEnd::Succeeded(Extent::All))
    );
    assert_eq!(ended.tally, tally(700));
    assert_eq!(ended.started_at, Some(sent));
    assert_eq!(ended.finished_at, Some(desk.now));
}

#[test]
fn a_report_without_news_wakes_nobody() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    for progress in [
        Progress::Found(TextRange::new(0, 8)),
        Progress::Started,
        Progress::Rows(tally(5)),
    ] {
        assert_eq!(desk.report(run, progress).unwrap().events.len(), 1);
        assert_eq!(desk.report(run, progress).unwrap().events, []);
    }
}

/// Reports can pass each other. What is known stays known.
#[test]
fn a_late_report_does_not_turn_a_run_back() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.report(run, Progress::Rows(tally(500))).unwrap();
    let first_sign = desk.now;
    desk.wait(SECOND);
    desk.report(run, Progress::Started).unwrap();
    desk.report(run, Progress::Rows(tally(100))).unwrap();
    let seen = desk.run(run).unwrap();
    assert_eq!(seen.state, RunState::Streaming);
    assert_eq!(seen.tally, tally(500));
    assert_eq!(
        seen.started_at,
        Some(first_sign),
        "rows prove that it had started"
    );

    desk.report(
        run,
        Progress::Paused {
            tally: tally(900),
            left: SECOND,
        },
    )
    .unwrap();
    let until = desk.now + SECOND;
    desk.report(run, Progress::Rows(tally(950))).unwrap();
    assert_eq!(
        desk.state(run),
        RunState::Paused { until },
        "only \"Load more\" ends a pause"
    );
    assert_eq!(desk.run(run).unwrap().tally, tally(950));
}

#[test]
fn a_statement_is_found_inside_the_text_of_its_run_and_only_once() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    assert_eq!(
        desk.report(run, Progress::Found(TextRange::new(0, 9))),
        Err(Rejection::OutsideText)
    );
    desk.report(run, Progress::Found(TextRange::new(0, 8)))
        .unwrap();
    desk.report(run, Progress::Found(TextRange::new(0, 1)))
        .unwrap();
    let statement = desk.run(run).unwrap().statement;
    assert_eq!(statement, Some(TextRange::new(0, 8)));
}

#[test]
fn a_report_about_a_run_that_is_over_or_unknown_is_harmless() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let over = desk.started(tab);
    let end = RunEnd::Failed(RunError::ConnectionLost);
    desk.finish(over, end.clone(), tally(3)).unwrap();
    for (run, rejection) in [
        (over, Rejection::TooLate),
        (RunId::new(404), Rejection::UnknownRun),
    ] {
        for progress in [
            Progress::Found(TextRange::new(0, 8)),
            Progress::Started,
            Progress::Rows(tally(9)),
            Progress::Paused {
                tally: tally(9),
                left: SECOND,
            },
        ] {
            assert_eq!(desk.report(run, progress), Err(rejection.clone()));
        }
        assert_eq!(
            desk.finish(run, RunEnd::Succeeded(Extent::All), tally(9)),
            Err(rejection)
        );
    }
    assert_eq!(desk.state(over), RunState::Finished(end));
}

#[test]
fn rows_that_had_arrived_stay_when_a_run_fails() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.report(run, Progress::Rows(tally(3_500))).unwrap();
    desk.finish(
        run,
        RunEnd::Failed(RunError::ConnectionLost),
        Tally::default(),
    )
    .unwrap();
    assert_eq!(desk.run(run).unwrap().tally, tally(3_500));
}

// ---------------------------------------------------------------- "Load more"

#[test]
fn load_more_goes_on_once_for_each_pause() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.paused(tab);
    desk.wait(59 * SECOND);
    let applied = desk.human(Command::LoadMore { run }).unwrap();
    assert_eq!(applied.effects, [Effect::ContinueRun { run }]);
    assert_eq!(applied.events, [Event::RunChanged { run, tab }]);
    assert_eq!(desk.state(run), RunState::Streaming);
    assert_eq!(
        desk.human(Command::LoadMore { run }),
        Err(Rejection::TooLate),
        "the second click of a double click"
    );

    let again = Progress::Paused {
        tally: tally(20_000),
        left: 60 * SECOND,
    };
    desk.report(run, again).unwrap();
    assert!(desk.human(Command::LoadMore { run }).is_ok());
}

#[test]
fn load_more_ends_with_the_time_the_server_gave() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.paused(tab);
    desk.wait(60 * SECOND);
    assert_eq!(
        desk.human(Command::LoadMore { run }),
        Err(Rejection::TooLate)
    );
}

/// The rows after the limit without those before it would be a result that nobody asked for.
#[test]
fn load_more_needs_the_rows_that_came_before() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.paused(tab);
    desk.system(Command::ResultEvicted { run }).unwrap();
    assert_eq!(
        desk.human(Command::LoadMore { run }),
        Err(Rejection::TooLate)
    );
}

#[test]
fn load_more_works_only_while_a_run_is_paused() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    let late = Err(Rejection::TooLate);
    assert_eq!(desk.human(Command::LoadMore { run }), late);
    desk.finish(run, RunEnd::Succeeded(Extent::All), tally(1))
        .unwrap();
    assert_eq!(desk.human(Command::LoadMore { run }), late);
    assert_eq!(
        desk.human(Command::LoadMore {
            run: RunId::new(404)
        }),
        Err(Rejection::UnknownRun)
    );
}

// ---------------------------------------------------------------- cancelling

#[test]
fn a_cancelled_run_waits_for_the_answer_of_the_server() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    let reason = CancelReason::ByHuman;
    let applied = desk.human(Command::CancelRun { run }).unwrap();
    assert_eq!(applied.effects, [Effect::CancelRun { run, reason }]);
    assert_eq!(applied.events, [Event::RunChanged { run, tab }]);
    assert_eq!(desk.state(run), RunState::Cancelling(reason));

    // What was on its way still counts, but nothing brings the run back.
    desk.report(run, Progress::Started).unwrap();
    desk.report(run, Progress::Rows(tally(40))).unwrap();
    assert_eq!(desk.state(run), RunState::Cancelling(reason));
    assert_eq!(desk.run(run).unwrap().tally, tally(40));
    assert_eq!(desk.run(run).unwrap().started_at, Some(desk.now));
    assert_eq!(
        desk.human(Command::LoadMore { run }),
        Err(Rejection::TooLate)
    );

    desk.finish(run, RunEnd::Cancelled(reason), tally(40))
        .unwrap();
    assert_eq!(
        desk.state(run),
        RunState::Finished(RunEnd::Cancelled(reason))
    );
}

#[test]
fn pressing_cancel_twice_asks_the_server_once() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.paused(tab);
    desk.human(Command::CancelRun { run }).unwrap();
    let again = desk.human(Command::CancelRun { run }).unwrap();
    assert_eq!((again.events, again.effects), (vec![], vec![]));
}

/// The answer crossed the cancel request on its way.
#[test]
fn a_run_that_ended_first_is_not_called_cancelled() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    desk.human(Command::CancelRun { run }).unwrap();
    let end = RunEnd::Succeeded(Extent::All);
    desk.finish(run, end.clone(), tally(1)).unwrap();
    assert_eq!(desk.state(run), RunState::Finished(end));
    assert_eq!(
        desk.human(Command::CancelRun { run }),
        Err(Rejection::TooLate)
    );
    assert_eq!(
        desk.human(Command::CancelRun {
            run: RunId::new(404)
        }),
        Err(Rejection::UnknownRun)
    );
}

// ---------------------------------------------------------------- rows that had to go

#[test]
fn a_result_that_left_memory_is_marked_and_its_end_stays() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    let run = desk.started(tab);
    let end = RunEnd::Succeeded(Extent::All);
    desk.finish(run, end.clone(), tally(8)).unwrap();
    let applied = desk.system(Command::ResultEvicted { run }).unwrap();
    assert_eq!(applied.events, [Event::RunChanged { run, tab }]);
    let gone = desk.run(run).unwrap();
    assert!(gone.evicted);
    assert_eq!(
        (gone.state.clone(), gone.tally),
        (RunState::Finished(end), tally(8))
    );

    let again = desk.system(Command::ResultEvicted { run }).unwrap();
    assert_eq!(again.events, []);
    assert_eq!(
        desk.system(Command::ResultEvicted {
            run: RunId::new(404)
        }),
        Err(Rejection::UnknownRun)
    );
}
