use std::sync::Arc;
use std::thread;

use tandem_core::{
    ClientId, ClosedTab, Fills, GroupName, Layout, NoRun, Panel, Revision, RunId, Side, SourceId,
    SourceStore, StoreError, StoredWorkspace, Tab, TabId, Timestamp, WindowPlace, Within,
    WorkspaceId, WorkspaceStore,
};

use super::{Place, source};
use crate::Store;

const ID: WorkspaceId = WorkspaceId::FIRST;

pub fn tab(number: u64, text: &str) -> Tab {
    Tab {
        id: TabId::new(number),
        source: SourceId::new(1),
        title: None,
        from_text: None,
        side: Side::Left,
        text: text.into(),
        revision: Revision::FIRST,
        run: None,
        no_run: NoRun::Never,
        opened_by: None,
    }
}

pub fn workspace(tabs: impl IntoIterator<Item = Tab>) -> StoredWorkspace {
    StoredWorkspace {
        tabs: tabs.into_iter().map(Arc::new).collect(),
        ..StoredWorkspace::empty(ID)
    }
}

fn closed(tab: Tab, closed_at: i64, index: usize) -> ClosedTab {
    ClosedTab {
        tab: tab.into(),
        closed_at: Timestamp::from_micros(closed_at),
        index,
    }
}

fn saved(store: &Store) -> StoredWorkspace {
    store.workspace(ID).unwrap().expect("something was saved")
}

/// With everything that can stand there.
fn full() -> StoredWorkspace {
    // An end of text for C, an end for SQL, letters of several bytes, and a line that is long.
    let odd = "SELECT '\0', 'it''s', '🐘ế';\r\n\t-- \u{feff}\n";
    let layout = Layout {
        window: Some(WindowPlace {
            display: Some("DP-1".to_owned()),
            x: Within::new(-1200),
            y: Within::new(40),
            width: Within::new(1440),
            height: Within::new(900),
            fills: Fills::Desktop,
        }),
        sidebar: Panel {
            shown: false,
            width: Within::new(300),
        },
        divider: Within::new(333),
        left: Some(TabId::new(7)),
        right: Some(TabId::new(u64::MAX)),
        focused: Side::Right,
        folded: vec![GroupName::new("prod").unwrap()],
        ..Layout::default()
    };
    let named = Tab {
        title: Some("Đơn hàng\0".into()),
        from_text: Some("orders".into()),
        side: Side::Right,
        revision: Revision::new(u64::MAX),
        run: Some(RunId::new(1 << 63)),
        no_run: NoRun::OtherSource,
        opened_by: Some(ClientId::new(u64::MAX)),
        ..tab(u64::MAX, odd)
    };
    let restarted = Tab {
        no_run: NoRun::Restarted,
        ..tab(3, &"x".repeat(100_000))
    };
    let reopened = Tab {
        no_run: NoRun::Reopened,
        source: SourceId::new(u64::MAX),
        ..tab(4, "")
    };
    StoredWorkspace {
        closed: vec![closed(tab(2, odd), -1, 0), closed(tab(9, "b"), 99, 12)],
        layout,
        ..workspace([tab(7, "a"), named, restarted, reopened])
    }
}

#[test]
fn a_workspace_returns_exactly_as_it_was_saved() {
    let place = Place::new();
    let store = place.open().unwrap();
    assert_eq!(store.workspace(ID), Ok(None));
    store.save_workspace(&full(), None).unwrap();
    assert_eq!(saved(&store), full());
    drop(store);
    let store = place.open().unwrap();
    assert_eq!(store.stored().unwrap().workspace, full());
    assert_eq!(store.workspace(WorkspaceId::new(1)), Ok(None));
}

/// Two workspaces are for later, but nothing may be lost when they come.
#[test]
fn each_workspace_has_its_own_tabs() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_workspace(&full(), None).unwrap();
    let other = StoredWorkspace {
        id: WorkspaceId::new(5),
        ..workspace([tab(100, "other")])
    };
    // What is known of one says nothing about the other.
    store.save_workspace(&other, Some(&full())).unwrap();
    assert_eq!(store.workspace(other.id), Ok(Some(other)));
    assert_eq!(saved(&store), full());
}

/// Numbers that look like chance and are the same in every run.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, sides: usize) -> usize {
        // The constants are those of MMIX.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }
}

/// What a human could do next. Everything that stays the same is the same `Arc`.
fn changed(before: &StoredWorkspace, dice: &mut Dice, next: &mut u64) -> StoredWorkspace {
    let mut now = before.clone();
    if now.tabs.is_empty() || dice.below(4) == 0 {
        *next += 1;
        let at = dice.below(now.tabs.len() + 1);
        now.tabs.insert(at, tab(*next, "new").into());
    }
    let at = dice.below(now.tabs.len());
    match dice.below(8) {
        0 => {
            let closed = closed(Tab::clone(&now.tabs.remove(at)), *next as i64, at);
            now.closed.insert(0, closed);
            now.closed.truncate(4);
        }
        1 if !now.closed.is_empty() => {
            let back = now.closed.remove(dice.below(now.closed.len()));
            now.tabs.insert(at, back.tab);
        }
        2 => {
            let tab = now.tabs.remove(at);
            now.tabs.insert(dice.below(now.tabs.len() + 1), tab);
        }
        3 => now.layout.sidebar.width = Within::new(200 + at as i32),
        4 => now.layout.left = now.tabs.get(at).map(|tab| tab.id),
        5 => {
            let tab = Arc::make_mut(&mut now.tabs[at]);
            tab.title = (dice.below(2) == 0).then(|| format!("name {next}").into());
            tab.run = Some(RunId::new(*next));
        }
        _ => {
            let tab = Arc::make_mut(&mut now.tabs[at]);
            tab.text = format!("text {} of {}", dice.below(1000), tab.id)
                .as_str()
                .into();
            tab.revision = tab.revision.next();
        }
    }
    now
}

/// The promise behind `before`: whatever was done, and however many steps were missed, the file says what is there now.
#[test]
fn after_any_change_the_file_says_what_is_there_now() {
    let place = Place::new();
    let store = place.open().unwrap();
    let (mut dice, mut next) = (Dice(7), 0);
    let mut now = workspace([]);
    let mut before = None;
    for round in 0..1500 {
        now = changed(&now, &mut dice, &mut next);
        if dice.below(3) == 0 {
            continue;
        }
        let known = before.as_ref().filter(|_| dice.below(10) > 0);
        store.save_workspace(&now, known).unwrap();
        assert_eq!(saved(&store), now, "round {round}");
        before = Some(now.clone());
    }
    let orphans = "SELECT (SELECT count(*) FROM tab_text) - (SELECT count(*) FROM tab)";
    let read = |data: &rusqlite::Connection| data.query_row(orphans, [], |row| row.get(0));
    assert_eq!(store.database.read::<i64>(read), Ok(0));
}

/// How many rows a save writes, or removes.
fn written(store: &Store, now: &StoredWorkspace, before: Option<&StoredWorkspace>) -> u64 {
    let total = || {
        store
            .database
            .read(|data| Ok(data.total_changes()))
            .unwrap()
    };
    let start = total();
    store.save_workspace(now, before).unwrap();
    total() - start
}

#[test]
fn one_key_writes_one_tab_and_not_the_others() {
    let place = Place::new();
    let store = place.open().unwrap();
    let tabs = || (1..=200).map(|number| tab(number, "SELECT 1"));
    let first = workspace(tabs());
    assert_eq!(written(&store, &first, None), 1 + 2 * 200);

    let mut typed = first.clone();
    let tab = Arc::make_mut(&mut typed.tabs[100]);
    tab.text = "SELECT 12".into();
    tab.revision = tab.revision.next();
    assert_eq!(written(&store, &typed, Some(&first)), 2, "text and tab");

    let mut ran = typed.clone();
    Arc::make_mut(&mut ran.tabs[100]).run = Some(RunId::new(900));
    assert_eq!(written(&store, &ran, Some(&typed)), 1, "only the tab");

    let mut folded = ran.clone();
    folded.layout.sidebar.shown = false;
    assert_eq!(written(&store, &folded, Some(&ran)), 1, "only the layout");

    // After a start nobody knows what is there, and that is no reason to write all of it.
    let same = workspace(tabs());
    store.save_workspace(&same, None).unwrap();
    assert_eq!(written(&store, &same, None), 0);
    assert_eq!(written(&store, &same, Some(&same)), 0);
}

#[test]
fn a_tab_outlives_its_source() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let tabs = workspace([tab(2, "SELECT 1")]);
    store.save_workspace(&tabs, None).unwrap();
    store.remove_source(SourceId::new(1)).unwrap();
    drop(store);
    let stored = place.open().unwrap().stored().unwrap();
    assert_eq!(stored.workspace, tabs);
    assert!(stored.sources.readable.is_empty());
    assert_eq!(stored.set_aside, None);
}

/// Here the second tab is not what the caller believes, and the first one comes before it. In the same way an error of
/// the disk can come in the middle.
#[test]
fn an_error_in_the_middle_changes_nothing() {
    let place = Place::new();
    let store = place.open().unwrap();
    let old = workspace([tab(1, "old"), tab(2, "old")]);
    store.save_workspace(&old, None).unwrap();
    let believed = workspace([tab(1, "old"), tab(2, "old"), tab(3, "old")]);
    let now = workspace([tab(1, "new"), tab(3, "new"), tab(2, "new")]);
    assert_eq!(
        store.save_workspace(&now, Some(&believed)),
        Err(StoreError::NotWritable)
    );
    assert_eq!(saved(&store), old);
    // Without the wrong belief it works.
    store.save_workspace(&now, None).unwrap();
    assert_eq!(saved(&store), now);
}

#[test]
fn what_this_version_does_not_know_costs_no_tab_and_stays_in_the_file() {
    let place = Place::new();
    let store = place.open().unwrap();
    let plain = StoredWorkspace {
        closed: vec![closed(tab(3, "c"), 5, 0)],
        ..workspace([tab(1, "a"), tab(2, "b")])
    };
    store.save_workspace(&plain, None).unwrap();
    let newer = r#"UPDATE tab SET side = 'Below', no_run = 'Imported', closed_index = -5 WHERE id <> 2;
        UPDATE workspace SET layout =
            '{"zoom":2,"sidebar":{"shown":false,"width":9999},"left":1}';"#;
    store
        .database
        .write(|data| data.execute_batch(newer))
        .unwrap();

    let found = saved(&store);
    assert_eq!((&found.tabs, &found.closed), (&plain.tabs, &plain.closed));
    let expected = Layout {
        sidebar: Panel {
            shown: false,
            width: Within::new(9999),
        },
        left: Some(TabId::new(1)),
        ..Layout::default()
    };
    assert_eq!(found.layout, expected);

    // The human types and resizes, with and without knowing what was there.
    for before in [Some(&found), None] {
        let mut now = found.clone();
        Arc::make_mut(&mut now.tabs[0]).text = "typed".into();
        now.layout.sidebar.width = Within::new(250);
        store.save_workspace(&now, before).unwrap();
        assert_eq!(saved(&store), now);
        let strings =
            "SELECT side || ' ' || no_run || ' ' || layout FROM tab, workspace WHERE tab.id = 1";
        let row: String = store
            .database
            .read(|data| data.query_row(strings, [], |row| row.get(0)))
            .unwrap();
        for kept in ["Below Imported", r#""zoom":2"#] {
            assert!(row.contains(kept), "{kept} is gone: {row}");
        }
    }

    for broken in ["", "not JSON", "[]", "{\"sidebar\":7}"] {
        let write = "UPDATE workspace SET layout = ?1";
        store
            .database
            .write(|data| data.execute(write, [broken]))
            .unwrap();
        assert_eq!(saved(&store).layout, Layout::default(), "{broken}");
        let now = StoredWorkspace {
            layout: expected.clone(),
            ..saved(&store)
        };
        store.save_workspace(&now, None).unwrap();
        assert_eq!(saved(&store), now, "{broken}");
    }
}

/// How much of such a layout can be read is for `core`. Here it counts that nobody writes over the rest.
#[test]
fn a_part_of_the_layout_that_cannot_be_read_stays_in_the_file() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_workspace(&workspace([]), None).unwrap();
    let newer = r#"UPDATE workspace SET layout = '{"focused":"Below","divider":"half"}'"#;
    let write = |data: &rusqlite::Transaction<'_>| data.execute(newer, []);
    store.database.write(write).unwrap();
    let found = saved(&store);
    for before in [Some(&found), None] {
        let mut now = found.clone();
        now.layout.sidebar.width = Within::new(250);
        store.save_workspace(&now, before).unwrap();
        let layout = "SELECT layout FROM workspace";
        let read = |data: &rusqlite::Connection| data.query_row(layout, [], |row| row.get(0));
        let layout: String = store.database.read(read).unwrap();
        for kept in [r#""focused":"Below""#, r#""divider":"half""#, "250"] {
            assert!(layout.contains(kept), "{kept} is gone: {layout}");
        }
    }
}

/// SQLite notices when a page has no order any more, and not when the disk changes a letter.
#[test]
fn a_text_with_a_broken_byte_is_read_without_it() {
    let place = Place::new();
    let store = place.open().unwrap();
    let tabs = workspace([tab(1, "SELECT 1"), tab(2, "SELECT 2")]);
    store.save_workspace(&tabs, None).unwrap();
    let broken = "UPDATE tab_text SET text = CAST(x'53454c454354ff31' AS TEXT) WHERE id = 1";
    store
        .database
        .write(|data| data.execute(broken, []))
        .unwrap();
    let text = |at: usize| saved(&store).tabs[at].text.to_string();
    assert_eq!(text(0), "SELECT\u{fffd}1");
    assert_eq!(text(1), "SELECT 2");
}

/// The runtime saves tabs while others save sources.
#[test]
fn tabs_and_sources_are_saved_side_by_side() {
    let place = Place::new();
    let store = place.open().unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            for number in 0..100 {
                store.save_source(&source(number)).unwrap();
            }
        });
        for number in 0..100 {
            let now = workspace([tab(1000, &format!("text {number}"))]);
            store.save_workspace(&now, None).unwrap();
            assert_eq!(saved(&store), now);
        }
    });
    assert_eq!(store.sources().unwrap().readable.len(), 100);
}
