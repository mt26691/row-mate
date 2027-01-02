//! What stands in the log of a call. Nobody takes it away again, so it has nothing in it that an agent would not see.

use tandem_core::{GivenFor, Masks, SourcePolicy};

use super::*;

/// Calls that come when an agent has had all that it may have in a minute.
const MORE: u32 = 500;

const SECRETS: [&str; 5] = [
    "SELECT * FROM users WHERE email = 'zq.anna@example.com'",
    "password=hunter2zq",
    "postgres://app:hunter2zq@db.example.com/shop",
    "Bearer hunter2zq.hunter2zq.hunter2zq",
    // The name of a tab ends in the middle of it, and the first half does not look like one.
    "a comment that is long enough to push what follows to the end of what a tab takes as a name, zq.anna@example.com",
];

fn asked(house: &House) -> String {
    let calls = house.log.calls.lock().unwrap();
    let all = calls.iter().map(|entry| {
        assert!(!format!("{entry:?}").contains("zq"));
        serde_json::to_string(&entry.asked).unwrap()
    });
    all.collect()
}

#[tokio::test(start_paused = true)]
async fn what_is_masked_for_agents_is_masked_in_the_log() {
    let mut house = House::new(|_| yes());
    for secret in SECRETS {
        let comment = house.tab(OPEN, &format!("-- {secret}\nSELECT 1"));
        let block = house.tab(OPEN, &format!("/* {secret} */ SELECT 1"));
        let titled = house.tab(OPEN, "SELECT 1");
        house.press(Command::RenameTab {
            tab: titled,
            title: Some(secret.into()),
        });
        for tab in [comment, block, titled] {
            let run = house.run(tab);
            let result = Call::ResultRead {
                run,
                offset: 0,
                rows: None,
                columns: vec![secret.into()],
            };
            for call in [Call::TabRead { tab, from: 0 }, result] {
                house.gets(call).await.unwrap();
            }
        }
        // Also where nobody knows the source, or agents may not know of it.
        for source in [OPEN, OFF, SourceId::new(77)] {
            let text = || secret.into();
            let search = Call::SchemaSearch {
                source,
                text: text(),
            };
            let names = vec!["orders".into(), text()];
            for call in [search, Call::SchemaDescribe { source, names }] {
                let _ = house.gets(call).await;
            }
        }
        let text = asked(&house);
        assert_eq!(house.log.calls.lock().unwrap().len(), 12);
        for part in ["anna", "zq", "hunter2"] {
            assert!(!text.contains(part), "{part} of {secret}: {text}");
        }
        assert!(
            text.contains("orders") && text.contains("[masked"),
            "{text}"
        );
        house.log.calls.lock().unwrap().clear();
        advance(SECOND * 61).await;
    }
}

/// Somebody can have said what else is secret there, and only there.
#[tokio::test(start_paused = true)]
async fn the_log_goes_by_the_names_of_the_source() {
    let policy = SourcePolicy {
        given_for: Some(GivenFor::of(&source(OPEN))),
        masks: Arc::new(Masks::new(NameRule::new(["codename"]), None)),
        ..SourcePolicy::at_first()
    };
    let agents = StoredAgents {
        policies: [(OPEN, Arc::new(policy))].into(),
        ..StoredAgents::default()
    };
    let mut house = House::with(agents, |_, _, _| yes());
    let tab = house.tab(OPEN, "-- codename=hunter2zq");
    house.gets(Call::TabRead { tab, from: 0 }).await.unwrap();
    for source in [OPEN, OFF] {
        let text = "codename=hunter2zq".into();
        let _ = house.gets(Call::SchemaSearch { source, text }).await;
    }
    let text = asked(&house);
    assert_eq!(
        text.matches("codename=[masked:codename]").count(),
        2,
        "{text}"
    );
}

/// It is not looked into either, because that would take as long as the agent wants.
#[tokio::test(start_paused = true)]
async fn of_a_text_that_is_too_long_the_log_has_its_length_only() {
    let house = House::new(|_| yes());
    let text = "password=hunter2zq ".repeat(1_000);
    for call in [
        Call::SchemaSearch {
            source: OPEN,
            text: text.as_str().into(),
        },
        Call::SchemaDescribe {
            source: OPEN,
            names: vec!["password=hunter2zq".into(); MOST_NAMES + 1],
        },
    ] {
        assert_eq!(house.gets(call).await, Err(Code::NotAllowed));
    }
    let calls = house.log.calls.lock().unwrap();
    let [
        Request::SchemaSearch { text: long },
        Request::SchemaDescribe { names },
    ] = [0, 1].map(|at| &calls[at].asked)
    else {
        panic!("{calls:?}");
    };
    assert_eq!((long.all(), long.characters()), (1, text.len()));
    assert_eq!((names.all(), names.characters()), (51, 51 * 18));
    for noted in [long, names] {
        assert_eq!((noted.texts().len(), noted.is_whole()), (0, false));
    }
}

/// What the human does, what an agent asks for then, and what it hears if the log works.
type Try = (fn(&mut House), Call, Code);

/// Otherwise it would hear something that the human cannot read anywhere.
#[tokio::test(start_paused = true)]
async fn no_reason_leaves_before_it_is_in_the_log() {
    let mut house = House::new(|_| yes());
    let tries: [Try; 3] = [
        (|_| {}, search(OFF), Code::NotFound),
        (|_| {}, too_long(), Code::NotAllowed),
        (|house| house.pause(true), search(OPEN), Code::PausedByHuman),
    ];
    for (change, call, code) in tries {
        change(&mut house);
        *house.log.record.lock().unwrap() = Mood::Fails;
        let stopped = Err(Code::SourceUnavailable);
        assert_eq!(house.gets(call.clone()).await, stopped);
        *house.log.record.lock().unwrap() = Mood::Works;
        assert_eq!(house.door.journal.try_again().await, StorageState::Works);
        assert_eq!(house.gets(call).await, Err(code));
        let decisions = house.log.decisions();
        assert_eq!(decisions[decisions.len() - 2], refused(Reason::Stopped));
    }
}

fn times(decisions: &[Decision]) -> Vec<u32> {
    let times = decisions.iter().filter_map(|decision| match decision {
        Decision::Refused(Reason::TooManyCalls { times }) => Some(*times),
        _ => None,
    });
    times.collect()
}

/// A full disk is when a wild agent is the most likely reason, and its number the most useful.
#[tokio::test(start_paused = true)]
async fn the_number_of_refused_calls_waits_for_a_log_that_takes_nothing() {
    for (taken, breaks_before) in [(0, false), (1, false), (MORE, false), (0, true)] {
        let house = House::new(|_| yes());
        for _ in 1..A_MINUTE {
            house.gets(Call::SourcesList).await.unwrap();
        }
        let fail = || {
            *house.log.record.lock().unwrap() = Mood::Fails;
            *house.log.conclude.lock().unwrap() = Mood::Fails;
        };
        // Either one of the calls that may come through finds out about the disk, or one of the others.
        if breaks_before {
            fail();
        }
        let _ = house.gets(Call::SourcesList).await;
        for number in 0..MORE {
            if number == taken {
                fail();
            }
            house.gets(Call::SourcesList).await.unwrap_err();
        }
        fail();
        sleep_until(Instant::now() + SECOND * 200).await;
        let sum = || times(&house.log.decisions()).iter().sum::<u32>();
        assert!(sum() <= 1, "nothing can be written");
        *house.log.record.lock().unwrap() = Mood::Works;
        *house.log.conclude.lock().unwrap() = Mood::Works;
        sleep_until(Instant::now() + AGAIN * 2).await;
        until(|| sum() == MORE).await;
        let entries = times(&house.log.decisions()).len();
        assert!(entries <= 2, "{entries}");
    }
}

/// Nobody is left who could wait, and it must not go on trying for ever.
#[tokio::test(start_paused = true)]
async fn the_number_does_not_wait_longer_than_the_runtime() {
    let house = House::new(|_| yes());
    for _ in 0..A_MINUTE {
        house.gets(Call::SourcesList).await.unwrap();
    }
    *house.log.record.lock().unwrap() = Mood::Fails;
    for _ in 0..MORE {
        house.gets(Call::SourcesList).await.unwrap_err();
    }
    sleep_until(Instant::now() + SECOND * 100).await;
    let tries = house.log.tries.load(Ordering::SeqCst);
    let door = Arc::downgrade(&house.door);
    let (shared, log) = (house.shared.clone(), house.log.clone());
    house.door.journal.close().await;
    shared.send_replace(None);
    drop(house);
    sleep_until(Instant::now() + SECOND * 100).await;
    assert_eq!(log.tries.load(Ordering::SeqCst), tries);
    assert!(door.upgrade().is_none());
}
