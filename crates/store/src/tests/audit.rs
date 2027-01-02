//! What agents did. Whoever reads this later has nothing else to go by.

use std::collections::BTreeMap;
use std::process;
use std::time::Duration;

use rusqlite::Connection;
use tandem_core::{
    AgentMode, AgentStore, AuditEntry, AuditLog, CallId, ClientId, Conclusion, DecidedBy, Decision,
    Masked, Noted, Reason, Request, RunId, Sent, SourceId, SourceStore, StatementClass, StoreError,
    StoredAgents, TabId, TransactionStep, UnknownPart,
};

use super::saved_agents::{agents, at, client};
use super::{LONG, Place, StandIn, folder, in_process, source, with};

const ONE: ClientId = ClientId::new(5);
const OTHER: ClientId = ClientId::new(u64::MAX);

struct Looked<'a>(&'a str);

impl Masked for Looked<'_> {
    fn masked(&self) -> &str {
        self.0
    }
}

/// As if `policy` had looked at them.
pub fn noted(texts: &[&str]) -> Noted {
    let texts: Vec<_> = texts.iter().copied().map(Looked).collect();
    Noted::of(&texts)
}

pub fn call(client: ClientId, micros: i64) -> AuditEntry {
    AuditEntry {
        at: at(micros),
        client,
        name: "claude in the terminal".into(),
        asked: Request::SchemaSearch {
            text: noted(&["orders"]),
        },
        source: Some(SourceId::new(1)),
        statement: None,
        class: None,
        decision: Decision::Allowed {
            by: DecidedBy::Rules,
            sent: Sent::default(),
        },
        took: Duration::from_micros(1_234),
    }
}

/// As every call is recorded before anything is done for it.
fn asked(client: ClientId, micros: i64) -> AuditEntry {
    AuditEntry {
        decision: Decision::NotAnswered,
        took: Duration::ZERO,
        ..call(client, micros)
    }
}

fn end(decision: Decision) -> Conclusion {
    Conclusion {
        class: None,
        decision,
        took: Duration::from_micros(77),
    }
}

/// Every tool, every end, and what is odd about each.
fn all_kinds() -> Vec<AuditEntry> {
    let odd = "Đơn '\0\n\"hàng";
    let asked = [
        Request::WorkspaceContext,
        Request::SourcesList,
        Request::SchemaSearch {
            text: noted(&[odd]),
        },
        Request::SchemaSearch {
            text: Noted::lengths([odd].into_iter()),
        },
        Request::SchemaDescribe { names: noted(&[]) },
        Request::SchemaDescribe {
            names: noted(&["public.orders", &odd.repeat(50), odd]),
        },
        Request::TabRead {
            tab: TabId::new(u64::MAX),
            name: Some(noted(&[odd])),
        },
        Request::ResultRead {
            run: RunId::new(3),
            name: None,
        },
    ];
    let unknown = [
        UnknownPart::Tree,
        UnknownPart::Syntax("row lock".to_owned()),
        UnknownPart::Setting(Some("search_path".to_owned())),
    ];
    let sent = Sent {
        rows_loaded: u64::MAX,
        rows: 50,
        things: 7,
        masked: noted(&["email", odd]),
    };
    let by_human = Decision::Allowed {
        by: DecidedBy::Human,
        sent,
    };
    let decisions = [
        by_human,
        Decision::NotAnswered,
        Decision::Refused(Reason::Paused),
        Decision::Refused(Reason::Mode(AgentMode::Draft)),
        Decision::Refused(Reason::TooManyCalls { times: u32::MAX }),
        Decision::Refused(Reason::NotKnown(unknown.into())),
    ];
    let classes = [
        None,
        Some(StatementClass::Read),
        Some(StatementClass::Transaction(TransactionStep::Begin)),
    ];
    let number = asked.len();
    let all = asked.into_iter().cycle().take(3 * number).enumerate();
    all.map(|(number, asked)| AuditEntry {
        asked,
        name: odd.into(),
        source: (number % 2 == 0).then(|| SourceId::new(u64::MAX - number as u64)),
        decision: decisions[number % decisions.len()].clone(),
        class: classes[number % classes.len()],
        took: [Duration::ZERO, Duration::from_secs(100_000)][number % 2],
        ..call(OTHER, number as i64)
    })
    .collect()
}

#[test]
fn a_call_returns_exactly_as_it_was_recorded() {
    let place = Place::new();
    let store = place.open().unwrap();
    assert_eq!(store.last_calls(OTHER, 50), Ok(vec![]));
    assert_eq!(store.calls_since(OTHER, at(i64::MIN)), Ok(0));
    let mut all = all_kinds();
    for entry in &all {
        store.record(entry).unwrap();
    }
    drop(store);
    let store = place.open().unwrap();
    all.reverse();
    assert_eq!(store.last_calls(OTHER, usize::MAX), Ok(all.clone()));
    assert_eq!(store.last_calls(OTHER, 2), Ok(all[..2].to_vec()));
    assert_eq!(store.last_calls(OTHER, 0), Ok(vec![]));
}

#[test]
fn what_was_said_last_about_a_call_holds() {
    let place = Place::new();
    let store = place.open().unwrap();
    let first = store.record(&asked(ONE, 1)).unwrap();
    let second = store.record(&asked(ONE, 2)).unwrap();
    assert_ne!(first, second);
    assert_eq!(
        store.last_calls(ONE, 9),
        Ok(vec![asked(ONE, 2), asked(ONE, 1)])
    );

    let allowed = call(ONE, 1).decision;
    let sent = Conclusion {
        class: Some(StatementClass::Read),
        ..end(allowed.clone())
    };
    store.conclude(first, &sent).unwrap();
    let with = |micros, end: &Conclusion| AuditEntry {
        class: end.class,
        decision: end.decision.clone(),
        took: end.took,
        ..call(ONE, micros)
    };
    let calls = [asked(ONE, 2), with(1, &sent)];
    assert_eq!(store.last_calls(ONE, 9), Ok(calls.into()));

    // It was revoked in the last moment.
    let refused = end(Decision::Refused(Reason::UnknownClient));
    store.conclude(first, &refused).unwrap();
    store.conclude(second, &end(allowed.clone())).unwrap();
    drop(store);
    let store = place.open().unwrap();
    let calls = [with(2, &end(allowed)), with(1, &refused)];
    assert_eq!(store.last_calls(ONE, 9), Ok(calls.into()));
    assert_eq!(store.calls_since(ONE, at(0)), Ok(2));
}

/// Then something is wrong with us, and the agent must not get an answer that stands nowhere.
#[test]
fn nothing_can_be_said_about_a_call_that_is_not_there() {
    let place = Place::new();
    let store = place.open().unwrap();
    for call in [0, 7, u64::MAX] {
        let said = store.conclude(CallId::new(call), &end(Decision::NotAnswered));
        assert_eq!(said, Err(StoreError::NotWritable), "{call}");
    }
}

/// Answers take different times, so a call can be recorded after a later one. Of two at the same moment, the one that was
/// recorded last is the newest.
#[test]
fn calls_come_by_time_and_each_agent_has_its_own() {
    let place = Place::new();
    let store = place.open().unwrap();
    for micros in [10, 30, 20, 20, -1] {
        store.record(&call(ONE, micros)).unwrap();
    }
    let equal = AuditEntry {
        asked: Request::SourcesList,
        ..call(ONE, 30)
    };
    store.record(&equal).unwrap();
    assert_eq!(store.last_calls(ONE, 1), Ok(vec![equal]));
    store.record(&call(OTHER, 25)).unwrap();
    let times = |client, most| {
        let calls = store.last_calls(client, most).unwrap().into_iter();
        calls.map(|call| call.at.micros()).collect::<Vec<_>>()
    };
    assert_eq!(times(ONE, 5), [30, 30, 20, 20, 10]);
    assert_eq!(times(OTHER, 4), [25]);
    for (since, count) in [(i64::MIN, 6), (20, 4), (21, 2), (31, 0)] {
        assert_eq!(store.calls_since(ONE, at(since)), Ok(count), "{since}");
    }
}

/// Then a new one never gets the number of an old one, and nobody reads the calls of the one as those of the other.
#[test]
fn the_start_knows_the_last_call_of_every_agent_there_ever_was() {
    let place = Place::new();
    let store = place.open().unwrap();
    assert_eq!(store.stored().unwrap().last_calls, BTreeMap::new());
    let revoked = agents([client(5, "one")], []);
    store.save_agents(&revoked, None).unwrap();
    for (client, micros) in [(ONE, 3), (ONE, 9), (ONE, 4), (OTHER, -7), (OTHER, -9)] {
        store.record(&call(client, micros)).unwrap();
    }
    store
        .save_agents(&StoredAgents::default(), Some(&revoked))
        .unwrap();
    let stored = store.stored().unwrap();
    assert_eq!(stored.last_calls, [(ONE, at(9)), (OTHER, at(-7))].into());
    assert_eq!(stored.highest_number(), Some(u64::MAX));
    // What it did stays.
    assert_eq!(store.last_calls(ONE, 9).unwrap().len(), 3);
}

#[test]
fn nothing_changes_or_takes_away_what_was_recorded() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let number = store.record(&asked(ONE, 1)).unwrap();
    let answered = end(call(ONE, 1).decision);
    store.conclude(number, &answered).unwrap();
    let before = store.last_calls(ONE, 9);
    let change = [
        "UPDATE agent_call SET decision = '{\"Refused\":\"Paused\"}'",
        "DELETE FROM agent_call",
        "INSERT INTO agent_call SELECT * FROM agent_call WHERE true
            ON CONFLICT (id) DO UPDATE SET name = 'somebody else'",
        "INSERT OR REPLACE INTO agent_call
            SELECT id, at, client, 'somebody else', asked, source, class, decision, took FROM agent_call",
        "REPLACE INTO agent_call (id, at, client, name, asked, decision, took)
            VALUES (1, 1, 5, 'somebody else', '', '', 0)",
        "UPDATE agent_answer SET decision = '{\"Refused\":\"Paused\"}'",
        "DELETE FROM agent_answer",
        "INSERT OR REPLACE INTO agent_answer
            SELECT id, call, class, '{\"Refused\":\"Paused\"}', took FROM agent_answer",
    ];
    for sql in change {
        let changed = store.database.write(|data| data.execute(sql, []));
        assert_eq!(changed, Err(StoreError::NotWritable), "{sql}");
    }
    store.remove_source(SourceId::new(1)).unwrap();
    assert_eq!(before.as_ref().unwrap().len(), 1);
    assert_eq!(store.last_calls(ONE, 9), before);
}

/// Then nobody knows what they did, and the next call could not be recorded either.
#[test]
fn without_their_log_agents_are_stopped_and_the_human_is_not() {
    for table in ["agent_call", "agent_answer"] {
        let place = Place::new();
        let store = place.open().unwrap();
        store.save_source(&source(1)).unwrap();
        let lose = format!("DROP TABLE {table}");
        let lost = store.database.write(|data| data.execute_batch(&lose));
        lost.unwrap();
        assert!(store.agents().is_ok());
        let stored = store.stored().unwrap();
        assert_eq!(stored.agents, Err(StoreError::NotReadable), "{table}");
        assert_eq!(stored.sources.readable, [source(1)]);
    }
}

/// The agent gets its answer only after that.
#[test]
fn what_was_recorded_is_there_after_a_crash() {
    let place = Place::new();
    let mut child = in_process("audit::records_and_crashes", &place.data());
    assert!(!child.output().unwrap().status.success());
    let store = place.open().unwrap();
    let answered = AuditEntry {
        took: end(Decision::NotAnswered).took,
        ..call(ONE, 1)
    };
    // Nobody knows what came of the second one, and it says so.
    let calls = [asked(ONE, 2), answered];
    assert_eq!(store.last_calls(ONE, 9), Ok(calls.into()));
}

#[test]
#[ignore = "started by another test"]
fn records_and_crashes() {
    let store = with(&folder(), StandIn::default(), LONG).unwrap();
    let number = store.record(&asked(ONE, 1)).unwrap();
    let answered = end(call(ONE, 1).decision);
    store.conclude(number, &answered).unwrap();
    store.record(&asked(ONE, 2)).unwrap();
    process::abort();
}

/// What a folder does that may not be written is in `going_on.rs`.
#[test]
fn a_call_that_cannot_be_recorded_is_an_error_until_it_can() {
    let place = Place::new();
    let store = place.open().unwrap();
    let limit = |pages: u32| {
        let set = |data: &Connection| data.pragma_update(None, "max_page_count", pages);
        store.database.read(set).unwrap();
    };
    limit(1);
    let errors = (0..1000).map(|number| store.record(&call(ONE, number)));
    let errors: Vec<_> = errors.skip_while(Result::is_ok).collect();
    assert!(errors.len() > 100, "the disk was never full");
    assert!(
        errors
            .iter()
            .all(|saved| *saved == Err(StoreError::DiskFull))
    );
    limit(1_000_000);
    store.record(&call(ONE, 5_000)).unwrap();
    let recorded = 1000 - errors.len() as u64 + 1;
    assert_eq!(store.calls_since(ONE, at(0)), Ok(recorded));

    let refuse = "CREATE TRIGGER no BEFORE INSERT ON agent_call
        BEGIN SELECT RAISE(ABORT, 'no'); END;";
    let broken = store.database.write(|data| data.execute_batch(refuse));
    broken.unwrap();
    let saved = store.record(&call(ONE, 6_000));
    assert_eq!(saved, Err(StoreError::NotWritable));

    // The call itself can still be there when its answer cannot be recorded.
    let end = end(Decision::NotAnswered);
    store.conclude(CallId::new(1), &end).unwrap();
    let refuse = refuse
        .replace("agent_call", "agent_answer")
        .replace(" no ", " never ");
    let broken = store.database.write(|data| data.execute_batch(&refuse));
    broken.unwrap();
    let saved = store.conclude(CallId::new(1), &end);
    assert_eq!(saved, Err(StoreError::NotWritable));
}

/// A statement can have the values of a customer in it. Until it is decided what of it may be written, it is refused and
/// not left out, or the log would say less than what happened.
#[test]
fn a_statement_is_refused_and_written_nowhere() {
    let place = Place::new();
    let store = place.open().unwrap();
    let entry = AuditEntry {
        statement: Some("SELECT * FROM users WHERE email = 'zq-marker@example.com'".into()),
        class: Some(StatementClass::Read),
        ..call(ONE, 1)
    };
    assert_eq!(store.record(&entry), Err(StoreError::NotBuilt));
    assert_eq!(store.last_calls(ONE, 9), Ok(vec![]));
    drop(store);
    assert_eq!(super::passwords::has(&place.files(), "zq-marker"), [""; 0]);
}

/// A new column needs a look at what can stand in it.
#[test]
fn there_is_no_column_for_a_value() {
    let place = Place::new();
    let store = place.open().unwrap();
    for (table, expected) in [
        (
            "agent_call",
            "id at client name asked source class decision took",
        ),
        ("agent_answer", "id call class decision took"),
    ] {
        let columns = store.database.read(|data| {
            let columns = "SELECT group_concat(name, ' ') FROM pragma_table_info(?1)";
            data.query_row(columns, [table], |row| row.get::<_, String>(0))
        });
        assert_eq!(columns.unwrap(), expected);
    }
}

/// Nobody may take the rest for all there is.
#[test]
fn a_call_that_is_not_understood_is_an_error_and_no_gap() {
    let damages = [
        "'x', 'WorkspaceContext', '{\"Refused\":\"Paused\"}', 1",
        "'x', '\"WorkspaceContext\"', '{\"Refused\":\"Bored\"}', 1",
        "'x', '\"WorkspaceContext\"', '{\"Refused\":\"Paused\"}', -1",
        "CAST(x'ff' AS TEXT), '\"WorkspaceContext\"', '{\"Refused\":\"Paused\"}', 1",
    ];
    for damage in damages {
        let place = Place::new();
        let store = place.open().unwrap();
        store.record(&call(ONE, 1)).unwrap();
        let add = format!(
            "INSERT INTO agent_call (at, client, name, asked, decision, took) VALUES (2, 5, {damage})"
        );
        let added = store.database.write(|data| data.execute_batch(&add));
        added.unwrap();
        let read = store.last_calls(ONE, 9);
        assert_eq!(read, Err(StoreError::NotReadable), "{damage}");
        // That it has called is known all the same.
        assert_eq!(store.stored().unwrap().last_calls, [(ONE, at(2))].into());
    }
}
