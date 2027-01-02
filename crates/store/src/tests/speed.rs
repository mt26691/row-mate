//! How long saving takes, and how much goes to the disk. Says nothing in a debug build.

use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs};

use tandem_core::{
    AgentStore, AuditLog, ClientId, ColumnRule, Conclusion, KnownTables, MaskRule, Masks, NameRule,
    SourcePolicy, SourceStore, StoredWorkspace, Tab, WorkspaceStore,
};

use super::audit::call;
use super::saved_agents::{agents, at, client, policy};
use super::saved_workspaces::{tab, workspace};
use super::{Place, leniently, source};

/// What this process has handed to the system for its files so far.
pub fn written() -> u64 {
    let io = fs::read_to_string("/proc/self/io").unwrap();
    let line = io.lines().find_map(|line| line.strip_prefix("wchar: "));
    line.unwrap().parse().unwrap()
}

/// Lines as in a query, and not two the same.
pub fn text(bytes: usize) -> String {
    let lines = (0..)
        .map(|line| format!("SELECT {line} AS id, 'Đơn hàng' FROM orders WHERE id = {line};\n"));
    let mut text = String::new();
    for line in lines {
        if text.len() > bytes {
            break;
        }
        text.push_str(&line);
    }
    text
}

fn type_key(before: &StoredWorkspace, at: usize) -> StoredWorkspace {
    let mut now = before.clone();
    let tab: &mut Tab = Arc::make_mut(&mut now.tabs[at]);
    let text = &mut tab.text.clone().into_inner();
    text.insert(text.len() / 2, "x");
    tab.text = text.clone().into();
    tab.revision = tab.revision.next();
    now
}

/// On the disk that holds the folder for temporary files, so set `TMPDIR` if that is none.
#[test]
#[ignore = "measures"]
fn speed_of_saving() {
    println!("in {}", env::temp_dir().display());
    let many = || (0..200).map(|number| tab(number, &text(2_000)));
    let cases = [
        ("one tab of 2 KB", workspace([tab(1, &text(2_000))])),
        ("200 tabs of 2 KB", workspace(many())),
        ("one tab of 5 MB", workspace([tab(1, &text(5_000_000))])),
        (
            "200 tabs of 2 KB and one of 5 MB",
            workspace(many().chain([tab(900, &text(5_000_000))])),
        ),
    ];
    for (name, first) in cases {
        let place = Place::new();
        let store = leniently(&place.data()).unwrap();
        let timed = |now: &StoredWorkspace, before: Option<&StoredWorkspace>| {
            let (start, bytes) = (Instant::now(), written());
            store.save_workspace(now, before).unwrap();
            (start.elapsed(), written() - bytes)
        };
        let (took, bytes) = timed(&first, None);
        println!("{name}: all of it {took:?}, {} KB", bytes / 1000);
        let mut before = first;
        for at in [0, before.tabs.len() - 1] {
            let mut keys: Vec<(Duration, u64)> = Vec::new();
            for _ in 0..40 {
                let now = type_key(&before, at);
                keys.push(timed(&now, Some(&before)));
                before = now;
            }
            let bytes = keys.iter().map(|key| key.1).sum::<u64>() / 40_000;
            keys.sort();
            let (middle, longest) = (keys[20].0, keys[39].0);
            println!("  one key in tab {at}: {middle:?}, at most {longest:?}, {bytes} KB each");
        }
        let (took, bytes) = timed(&before.clone(), None);
        println!("  after a start, when nobody knows what is there: {took:?}, {bytes} bytes");
        drop(store);
        let start = Instant::now();
        let store = leniently(&place.data()).unwrap();
        let opened = start.elapsed();
        store.stored().unwrap();
        println!(
            "  opened in {opened:?}, and read in {:?}",
            start.elapsed() - opened
        );
    }
}

const FILL: &str = r#"
    WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < ?1 - 1)
    INSERT INTO agent_call (at, client, name, asked, source, decision, took)
    SELECT i, 5 + i % 2, 'claude in the terminal',
        '{"TabRead":{"tab":4294967296,"name":"orders of this week"}}', 4294967297, '"NotAnswered"', 0
    FROM n"#;

const ANSWER: &str = r#"INSERT INTO agent_answer (call, decision, took)
    SELECT id, '{"Allowed":{"by":"Rules","sent":{"rows_loaded":0,"rows":0,"things":1,"masked":[]}}}', 900
    FROM agent_call ORDER BY id"#;

/// Nothing is ever deleted there, so the last of these is what a year or two leave behind.
#[test]
#[ignore = "measures"]
fn speed_of_the_log_of_agents() {
    let (one, other) = (ClientId::new(5), ClientId::new(6));
    for calls in [1, 100_000, 1_000_000] {
        let place = Place::new();
        let store = leniently(&place.data()).unwrap();
        let filled = store.database.write(|data| data.execute(FILL, [calls]));
        assert_eq!(filled, Ok(calls as usize));
        let filled = store.database.write(|data| data.execute(ANSWER, []));
        assert_eq!(filled, Ok(calls as usize));
        drop(store);

        let start = Instant::now();
        let store = leniently(&place.data()).unwrap();
        let opened = start.elapsed();
        store.stored().unwrap();
        let read = start.elapsed() - opened;
        let size = fs::metadata(place.data().join("tandem.db")).unwrap().len();
        let size = size / 1_000_000;
        println!("{calls} calls, {size} MB: opened in {opened:?}, read in {read:?}");

        let record = |more| {
            let start = Instant::now();
            let call = call(one, calls + more);
            let number = store.record(&call).unwrap();
            let end = Conclusion {
                class: None,
                decision: call.decision,
                took: call.took,
            };
            store.conclude(number, &end).unwrap();
            start.elapsed()
        };
        let mut each: Vec<_> = (0..200).map(record).collect();
        each.sort();
        let (middle, longest) = (each[100], each[199]);
        println!("  recording one and its answer: {middle:?}, at most {longest:?}");
        let start = Instant::now();
        store.last_calls(other, 50).unwrap();
        let last = start.elapsed();
        let today = store.calls_since(one, at(calls - 5_000)).unwrap();
        let counted = start.elapsed() - last;
        println!("  the last 50: {last:?}, and {today} of today counted: {counted:?}");
    }
}

/// 20,000 masked columns are more than a large company has.
#[test]
#[ignore = "measures"]
fn speed_of_saving_what_agents_may_do() {
    let place = Place::new();
    let store = leniently(&place.data()).unwrap();
    store.save_source(&source(1)).unwrap();
    let first = policy(1);
    let like = first.masks.columns().next().unwrap().column.clone();
    let rules = (0..20_000).map(|number| {
        let mut column = like.clone();
        column.number = Some(number % 100);
        column.relation.number = Some(number / 100);
        let name = "email".to_owned();
        let rule = MaskRule::HadName { name, until: None };
        ColumnRule { column, rule }
    });
    let large = SourcePolicy {
        masks: Masks::new(NameRule::default(), rules).into(),
        tables: Some(KnownTables {
            known: (0..20_000).collect(),
            ..KnownTables::default()
        }),
        ..first
    };
    let one = agents([client(5, "one")], [(1, large)]);
    let none = agents([], [(1, policy(2))]);
    for (what, now, before) in [
        ("all of it, and nothing is known", &one, None),
        ("the same again", &one, Some(&one)),
        ("after a start, and nothing has changed", &one, None),
        ("another list, and a token goes", &none, Some(&one)),
    ] {
        let start = Instant::now();
        store.save_agents(now, before).unwrap();
        println!("{what}: {:?}", start.elapsed());
        let start = Instant::now();
        assert_eq!(store.agents().as_ref(), Ok(now));
        println!("  read in {:?}", start.elapsed());
    }
}
