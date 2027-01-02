//! Who is connected and what agents may do. What is missing here opens something, so nothing may be missing without a
//! word.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{self, Command};
use std::sync::Arc;

use tandem_core::{
    AgentMode, AgentStore, Client, ClientId, ColumnRef, ColumnRule, GivenFor, KnownTables,
    MaskRule, Masks, NameRule, RelationRef, SourceId, SourcePolicy, SourceStore, StoreError,
    StoredAgents, Timestamp, TokenHash,
};

use super::saved_workspaces::Dice;
use super::{LONG, Place, StandIn, folder, in_process, source, with};
use crate::Store;
use crate::agents::save_clients;

pub fn at(micros: i64) -> Timestamp {
    Timestamp::from_micros(micros)
}

/// Looks like what a hash looks like, and no other number has the same one.
fn hash(number: u64) -> [u8; 32] {
    let mut dice = Dice(number.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xdead_beef);
    std::array::from_fn(|_| dice.below(256) as u8)
}

pub fn client(number: u64, name: &str) -> Arc<Client> {
    let client = Client {
        id: ClientId::new(number),
        name: name.into(),
        token: TokenHash::new(hash(number)),
        token_since: at(number as i64),
    };
    client.into()
}

fn with_token(client: &Arc<Client>, number: u64) -> Arc<Client> {
    let mut client = Client::clone(client);
    client.token = TokenHash::new(hash(number));
    client.into()
}

fn rule(table: u32, number: u32, name: &str, rule: MaskRule) -> ColumnRule {
    let relation = RelationRef {
        number: Some(table),
        schema: Some("public".to_owned()),
        name: "users".to_owned(),
    };
    let column = ColumnRef {
        relation,
        number: Some(number),
        name: name.to_owned(),
    };
    ColumnRule { column, rule }
}

/// In Draft, with every kind of rule.
pub fn policy(since: i64) -> SourcePolicy {
    let [kept, gone] = [None, Some(at(since))].map(|until| MaskRule::HadName {
        name: "e_mail\0'".to_owned(),
        until,
    });
    let since = at(since);
    let mut by_name = rule(1, 9, "Số điện thoại", MaskRule::Masked { since });
    by_name.column.number = None;
    by_name.column.relation.number = None;
    by_name.column.relation.schema = None;
    let rules = [
        rule(1, 1, "salary", MaskRule::Masked { since }),
        rule(1, 2, "phone_model", MaskRule::Shown { since }),
        rule(1, 3, "contact", kept),
        rule(u32::MAX, 4, "contact", gone),
        by_name,
    ];
    SourcePolicy {
        given_for: Some(GivenFor::of(&source(1))),
        mode: AgentMode::Draft,
        for_production: true,
        shares_work: false,
        masks: Masks::new(NameRule::default(), rules).into(),
        tables: Some(KnownTables {
            known: [1, 2, u32::MAX].into(),
            new: [(3, since), (4, at(-5))].into(),
        }),
    }
}

pub fn agents(
    clients: impl IntoIterator<Item = Arc<Client>>,
    policies: impl IntoIterator<Item = (u64, SourcePolicy)>,
) -> StoredAgents {
    let policies = policies.into_iter();
    StoredAgents {
        paused: false,
        clients: clients.into_iter().map(|one| (one.id, one)).collect(),
        policies: policies
            .map(|(source, policy)| (SourceId::new(source), policy.into()))
            .collect(),
    }
}

/// With everything that can stand there.
pub fn full() -> StoredAgents {
    let odd = SourcePolicy {
        mode: AgentMode::WriteWithApproval,
        tables: Some(KnownTables::default()),
        ..SourcePolicy::at_first()
    };
    let clients = [
        client(5, "claude in the terminal"),
        client(u64::MAX, "nháp '\0\n"),
    ];
    let policies = [
        (1, policy(7)),
        (2, SourcePolicy::at_first()),
        (u64::MAX, odd),
    ];
    StoredAgents {
        paused: true,
        ..agents(clients, policies)
    }
}

/// With a source for every policy of [`full`].
pub fn ready(store: &Store) {
    for number in [1, 2, 3, u64::MAX] {
        store.save_source(&source(number)).unwrap();
    }
}

fn run(store: &Store, sql: &str) {
    let changed = store.database.write(|data| data.execute_batch(sql));
    changed.unwrap();
}

/// While the store is open. This process must not open its files, because closing them would give up the lock.
fn files_now(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let names = ["tandem.db", "tandem.db-wal"].map(str::to_owned);
    names
        .map(|name| {
            let cat = Command::new("cat").arg(folder.join(&name)).output();
            (name, cat.unwrap().stdout)
        })
        .into()
}

fn holds(files: &BTreeMap<String, Vec<u8>>, hash: &[u8]) -> bool {
    let mut parts = files.values().flat_map(|bytes| bytes.windows(hash.len()));
    parts.any(|part| part == hash)
}

#[test]
fn everything_returns_exactly_as_it_was_saved() {
    let place = Place::new();
    let store = place.open().unwrap();
    // A new folder knows that nobody is connected. That is not the same as not knowing it.
    assert_eq!(store.agents(), Ok(StoredAgents::default()));
    ready(&store);
    store.save_agents(&full(), None).unwrap();
    assert_eq!(store.agents(), Ok(full()));
    drop(store);
    let store = place.open().unwrap();
    assert_eq!(store.stored().unwrap().agents, Ok(full()));
}

/// The runtime knows at the first save what it has read, or it knows nothing.
#[test]
fn what_is_saved_is_all_there_is_whatever_was_there_before() {
    for knows in [true, false] {
        let place = Place::new();
        let store = place.open().unwrap();
        ready(&store);
        store.save_agents(&full(), None).unwrap();
        let before = knows.then(full);
        let now = agents(
            [client(6, "another"), client(u64::MAX, "renamed")],
            [(2, policy(3)), (3, policy(4))],
        );
        store.save_agents(&now, before.as_ref()).unwrap();
        assert_eq!(store.agents(), Ok(now));
        let nothing = StoredAgents::default();
        store.save_agents(&nothing, None).unwrap();
        assert_eq!(store.agents(), Ok(nothing));
    }
}

/// Thousands of rules stand in one policy, and a start with unknown contents is the usual one.
#[test]
fn what_has_not_changed_is_not_written_again() {
    let place = Place::new();
    let store = place.open().unwrap();
    ready(&store);
    let before = full();
    store.save_agents(&before, None).unwrap();
    for table in ["client", "policy"] {
        for change in ["INSERT", "UPDATE", "DELETE"] {
            let old = if change == "INSERT" { "new" } else { "old" };
            let refuse = format!(
                "CREATE TRIGGER no_{change}_{table} BEFORE {change} ON {table}
                WHEN {old}.id NOT IN (2, 6) BEGIN SELECT RAISE(ABORT, 'refused'); END;"
            );
            run(&store, &refuse);
        }
    }
    let mut now = before.clone();
    now.paused = false;
    now.clients.insert(ClientId::new(6), client(6, "new"));
    now.policies.insert(SourceId::new(2), policy(1).into());
    store.save_agents(&now, Some(&before)).unwrap();
    assert_eq!(store.agents(), Ok(now.clone()));
    // Other `Arc`s with the same in them, as after a start.
    store.save_agents(&store.agents().unwrap(), None).unwrap();
    store.save_agents(&before, None).unwrap();
    assert_eq!(store.agents(), Ok(before));
}

#[test]
#[ignore = "started by another test"]
fn revokes_and_crashes() {
    let store = with(&folder(), StandIn::default(), LONG).unwrap();
    let all = agents((0..40).map(|number| client(number, "one")), []);
    store.save_agents(&all, None).unwrap();
    let mut now = all.clone();
    now.clients.remove(&ClientId::new(7));
    store.save_agents(&now, Some(&all)).unwrap();
    process::abort();
}

#[test]
fn a_token_that_is_gone_is_in_no_file_any_more() {
    let place = Place::new();
    let store = place.open().unwrap();
    ready(&store);
    // More than one page of them, so that some move when others go.
    let mut now = agents((0..300).map(|number| client(number, "one")), []);
    let mut alive: BTreeMap<u64, u64> = (0..300).map(|number| (number, number)).collect();
    store.save_agents(&now, None).unwrap();
    let holds_all = |files: &BTreeMap<_, _>, alive: &BTreeMap<u64, u64>| {
        let mut tokens = alive.values().step_by(20);
        tokens.all(|token| holds(files, &hash(*token)))
    };
    assert!(
        holds_all(&files_now(&place.data()), &alive),
        "the search finds what is there"
    );

    let mut dice = Dice(3);
    for round in 0..60_u64 {
        let before = now.clone();
        let mut gone = Vec::new();
        for token in 1000 * (round + 1)..1000 * (round + 1) + 5 {
            let id = dice.below(300) as u64;
            let known = alive.get(&id).copied();
            gone.extend(known);
            match dice.below(3) {
                0 => {
                    now.clients.remove(&ClientId::new(id));
                    alive.remove(&id);
                }
                _ => {
                    let client =
                        with_token(&client(id, &"long name ".repeat(round as usize % 9)), token);
                    now.clients.insert(client.id, client);
                    alive.insert(id, token);
                }
            }
        }
        let before = (dice.below(2) == 0).then_some(&before);
        store.save_agents(&now, before).unwrap();
        let files = files_now(&place.data());
        for token in gone {
            assert!(!holds(&files, &hash(token)), "round {round}");
        }
        // Something that stands in the journal again.
        store.save_source(&source(1000 + round)).unwrap();
    }
    assert!(holds_all(&files_now(&place.data()), &alive));

    let place = Place::new();
    let mut child = in_process("saved_agents::revokes_and_crashes", &place.data());
    assert!(!child.output().unwrap().status.success());
    let files = place.files();
    assert!(!holds(&files, &hash(7)));
    assert!(holds(&files, &hash(8)));
    let known = place.open().unwrap().agents().unwrap().clients;
    assert_eq!(known.len(), 39);
    assert!(!known.contains_key(&ClientId::new(7)));
}

/// The first try has deleted the token, and the disk was full when the journal had to be emptied.
#[test]
fn the_second_try_finishes_what_the_first_one_left_in_the_journal() {
    let place = Place::new();
    let store = place.open().unwrap();
    let all = agents([client(7, "one"), client(8, "two")], []);
    store.save_agents(&all, None).unwrap();
    let mut now = all.clone();
    now.clients.remove(&ClientId::new(7));
    let first = store.database.write(|data| save_clients(data, &now));
    assert_eq!(first, Ok(true));
    let journal = |place: &Place| holds(&files_now(&place.data()), &hash(7));
    assert!(journal(&place), "the journal has nothing to lose");
    store.save_agents(&now, None).unwrap();
    assert!(!journal(&place));
}

/// What is not understood could be the one mask that matters.
#[test]
fn one_thing_that_is_not_understood_is_an_error_for_all() {
    let masks = |rule: &str| {
        let column = r#"{"relation":{"number":1,"schema":null,"name":"t"},"number":1,"name":"c"}"#;
        format!(r#"UPDATE policy SET masks = '[{{"column":{column},"rule":{rule}}}]' WHERE id = 2"#)
    };
    let readable = masks(r#"{"Masked":{"since":1}}"#);
    let damages = [
        "UPDATE policy SET mode = 'Everything' WHERE id = 2",
        "UPDATE policy SET given_for = '{}' WHERE id = 1",
        "UPDATE policy SET given_for = '' WHERE id = 2",
        "UPDATE policy SET masks = '' WHERE id = 1",
        "UPDATE policy SET masks = '{}' WHERE id = 1",
        "UPDATE policy SET masks = CAST(x'5bff5d' AS TEXT) WHERE id = 1",
        "UPDATE policy SET tables = '[1, 2]' WHERE id = 1",
        "UPDATE client SET name = CAST(x'ff' AS TEXT) WHERE id = 5",
        "DELETE FROM agents",
        &masks(r#"{"ShownUntil":{"since":1}}"#),
        &masks(r#"{"Shown":{}}"#),
    ];
    for damage in damages {
        let place = Place::new();
        let store = place.open().unwrap();
        ready(&store);
        store.save_agents(&full(), None).unwrap();
        run(&store, &readable);
        assert!(store.agents().is_ok(), "{readable}");
        run(&store, damage);
        assert_eq!(store.agents(), Err(StoreError::NotReadable), "{damage}");
        // The human goes on working.
        let stored = store.stored().unwrap();
        assert_eq!(stored.agents, Err(StoreError::NotReadable), "{damage}");
        assert_eq!(stored.sources.readable.len(), 4);
        // And can begin anew.
        store.save_agents(&full(), None).unwrap();
        assert_eq!(store.agents(), Ok(full()), "{damage}");
    }
}

/// As if the disk broke in the middle of it. Each step is one that the file can keep alone.
#[test]
fn a_policy_that_is_refused_stops_no_other_and_keeps_no_token() {
    for (knows, number) in [(true, 1), (false, 1), (true, 3), (false, 3)] {
        let place = Place::new();
        let store = place.open().unwrap();
        ready(&store);
        let before = agents(
            [client(5, "revoked"), client(6, "stays")],
            [(1, policy(1)), (2, policy(1)), (3, policy(1))],
        );
        store.save_agents(&before, None).unwrap();
        for change in ["INSERT", "UPDATE"] {
            let refuse = format!(
                "CREATE TRIGGER no_{change} BEFORE {change} ON policy
                WHEN new.id = {number} BEGIN SELECT RAISE(ABORT, 'refused'); END;"
            );
            run(&store, &refuse);
        }
        let now = agents(
            [client(6, "stays")],
            [1, 2, 3].map(|source| (source, SourcePolicy::at_first())),
        );
        let saved = store.save_agents(&now, knows.then_some(&before));
        assert_eq!(saved, Err(StoreError::NotWritable));
        let found = store.agents().unwrap();
        assert_eq!(found.clients, now.clients);
        let refused = SourceId::new(number);
        for source in [1, 2, 3].map(SourceId::new) {
            let expected = match source == refused {
                false => now.policies.get(&source),
                // What nobody has vouched for is taken away first. What was known stays, and the human is told.
                true => before.policies.get(&source).filter(|_| knows),
            };
            assert_eq!(found.policies.get(&source), expected, "{knows} {source}");
        }
        assert!(!holds(&files_now(&place.data()), &hash(5)));

        // The next try, when it works again, catches up.
        run(&store, "DROP TRIGGER no_INSERT; DROP TRIGGER no_UPDATE;");
        store.save_agents(&now, None).unwrap();
        assert_eq!(store.agents(), Ok(now));
    }
}

/// Otherwise an agent could come back while the human reads that it was revoked.
#[test]
fn a_client_that_cannot_be_revoked_is_an_error_and_nothing_else_changes() {
    let place = Place::new();
    let store = place.open().unwrap();
    ready(&store);
    store.save_agents(&full(), None).unwrap();
    let refuse = "CREATE TRIGGER no BEFORE DELETE ON client BEGIN SELECT RAISE(ABORT, 'no'); END;";
    run(&store, refuse);
    let now = agents([client(6, "new")], [(1, policy(99))]);
    for before in [Some(&full()), None] {
        let saved = store.save_agents(&now, before);
        assert_eq!(saved, Err(StoreError::NotWritable));
        assert_eq!(store.agents(), Ok(full()));
    }
}

#[test]
fn a_policy_without_its_source_is_left_out_and_goes_with_it() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let one = agents([], [(1, policy(1))]);
    let both = agents([], [(1, policy(1)), (2, policy(2))]);
    for before in [None, Some(&one)] {
        store.save_agents(&both, before).unwrap();
        assert_eq!(store.agents(), Ok(one.clone()));
    }
    store.save_source(&source(2)).unwrap();
    store.save_agents(&both, Some(&one)).unwrap();
    assert_eq!(store.agents(), Ok(both));

    // Saving a source again is no reason to lose what the human has masked there.
    store.save_source(&source(2)).unwrap();
    store.remove_source(SourceId::new(1)).unwrap();
    // Numbers can repeat after a start that could not read them, and this is another source.
    store.save_source(&source(1)).unwrap();
    assert_eq!(store.agents(), Ok(agents([], [(2, policy(2))])));
}

/// One that this version cannot read still has its masks, and a newer version will find them.
#[test]
fn the_policy_of_a_source_that_cannot_be_read_stays() {
    let place = Place::new();
    let store = place.open().unwrap();
    ready(&store);
    store.save_agents(&full(), None).unwrap();
    run(&store, "UPDATE source SET config = '{}' WHERE id = 1");
    assert_eq!(store.sources().unwrap().unreadable.len(), 1);
    assert_eq!(store.agents(), Ok(full()));
}

/// Words of the human's own have no column before S5. Without them, more would be open after a start.
#[test]
fn words_that_cannot_be_stored_are_an_error() {
    let place = Place::new();
    let store = place.open().unwrap();
    ready(&store);
    let own = SourcePolicy {
        masks: Masks::new(NameRule::new(["salary"]), None).into(),
        ..policy(1)
    };
    let saved = store.save_agents(&agents([], [(1, own), (2, policy(1))]), None);
    assert_eq!(saved, Err(StoreError::NotWritable));
    assert_eq!(store.agents(), Ok(agents([], [(2, policy(1))])));
}

/// Whatever is saved after whatever, the next start finds the last of it.
#[test]
fn any_order_of_changes_ends_in_what_was_saved_last() {
    let place = Place::new();
    let store = place.open().unwrap();
    for number in 0..6 {
        store.save_source(&source(number)).unwrap();
    }
    let mut dice = Dice(1);
    let mut before = StoredAgents::default();
    for round in 0..400_u64 {
        let mut now = before.clone();
        for _ in 0..=dice.below(3) {
            let number = dice.below(6) as u64;
            let (client_id, source_id) = (ClientId::new(number), SourceId::new(number));
            match dice.below(6) {
                0 => now.paused = !now.paused,
                1 => drop(now.clients.remove(&client_id)),
                2 => drop(now.policies.remove(&source_id)),
                3 => {
                    let another = with_token(&client(number, "one"), round + 10);
                    now.clients.insert(client_id, another);
                }
                4 => {
                    let first = SourcePolicy::at_first();
                    now.policies.insert(source_id, first.into());
                }
                _ => drop(now.policies.insert(source_id, policy(round as i64).into())),
            }
        }
        let known = (dice.below(4) > 0).then_some(&before);
        store.save_agents(&now, known).unwrap();
        assert_eq!(store.agents().as_ref(), Ok(&now), "round {round}");
        before = now;
    }
}
