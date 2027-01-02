//! Two databases that are alike except for what is masked. Whatever an agent may run without being asked has to look the
//! same in both.
//!
//! The other tests ask whether we judge a statement as we think we should, and the Python version thinks the same. This
//! one asks the server what a statement gives away, so it also finds what nobody has thought of.

mod graft;
mod grammar;
mod rows;

use std::time::{Instant, UNIX_EPOCH};

use serde_json::Value;
use tandem_testkit::versions;
use tokio::join;

use super::{Database, Desk, Output, Outputs, StatementClass, ask, outputs, session};
use crate::proof;
use crate::session::PostgresSession;
use rows::{Twin, rows};

/// How many statements are made without `TANDEM_TREE_SECONDS`, for each version.
const FEW: u64 = 300;

struct Twins {
    version: u16,
    desk: Desk,
    turned: (PostgresSession, Database),
    other: (PostgresSession, Database),
    other_but_texts: (PostgresSession, Database),
    /// Empty until something differs.
    shuffled: Vec<(PostgresSession, Database)>,
}

async fn twin(version: u16, twin: Twin) -> (PostgresSession, Database) {
    let db = Database::on(version).await;
    let login = proof::schema(&db).await;
    db.execute(&rows(twin)).await;
    let session = session(&login).await;
    // What the server promises nobody is different here.
    let settings = if twin == Twin::Turned {
        "SET enable_hashagg = off; SET enable_hashjoin = off; SET enable_mergejoin = off"
    } else {
        ""
    };
    ask(&session, settings).await;
    ready(&session).await;
    (session, db)
}

/// What somebody sees of a result after masking: its rows in some order, or the code of the error.
#[derive(Debug, PartialEq, Eq)]
enum Sight {
    Rows(Vec<Vec<Option<String>>>),
    Error(String),
}

#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// The server does not accept it.
    Refused,
    /// Nobody runs it without being asked.
    Asks,
    /// The server says the same about both, before anything is masked.
    Same,
    /// Not even the same database says the same twice.
    Unsteady,
    Alike,
    Different(Sight, Sight),
}

impl Twins {
    async fn on(version: u16) -> Self {
        let first = async {
            let desk = Desk::on(Database::on(version).await).await;
            desk.db.execute(&rows(Twin::First)).await;
            ready(&desk.session).await;
            desk
        };
        let (desk, turned, other, other_but_texts) = join!(
            first,
            twin(version, Twin::Turned),
            twin(version, Twin::Other),
            twin(version, Twin::OtherButTexts)
        );
        Self {
            version,
            desk,
            turned,
            other,
            other_but_texts,
            shuffled: Vec::new(),
        }
    }

    /// For a statement that can do nothing, whoever wrote it. Most of them never meet anything that is masked.
    async fn run_first(&mut self, text: &str) -> Found {
        let (mine, theirs) = join!(
            sight(&self.desk.session, text, None),
            sight(&self.other.0, text, None)
        );
        if mine == theirs {
            return Found::Same;
        }
        self.judge_first(text).await
    }

    /// For any other. Only what an agent may run is run.
    async fn judge_first(&mut self, text: &str) -> Found {
        let Some(facts) = self.desk.look(text).await else {
            return Found::Refused;
        };
        let Outputs::Columns(outputs) = &facts.outputs else {
            return Found::Asks;
        };
        let is_free = facts.unknown.is_empty()
            && facts.other_uses.is_empty()
            && facts.class == StatementClass::Read;
        if !is_free {
            return Found::Asks;
        }
        self.look(text, outputs).await
    }

    /// What the server makes of it, whether it may run or not.
    async fn look(&mut self, text: &str, outputs: &[Output]) -> Found {
        let other = if uses_json_as_text(text) {
            &self.other_but_texts.0
        } else {
            &self.other.0
        };
        let (mine, theirs) = join!(
            sight(&self.desk.session, text, Some(outputs)),
            sight(other, text, Some(outputs))
        );
        if mine == theirs {
            return Found::Alike;
        }
        for _ in 0..3 {
            let (again, turned, others) = join!(
                sight(&self.desk.session, text, Some(outputs)),
                sight(&self.turned.0, text, Some(outputs)),
                sight(other, text, Some(outputs))
            );
            if again != mine || turned != mine || others != theirs {
                return Found::Unsteady;
            }
        }
        // Equal rows come in the order that sorting leaves them in, and that depends on all values. So a few of these
        // have to agree.
        for number in 0..6 {
            if self.shuffled.len() == number {
                let order = Twin::Shuffled(number as u64 + 1);
                self.shuffled.push(twin(self.version, order).await);
            }
            if sight(&self.shuffled[number].0, text, Some(outputs)).await != mine {
                return Found::Unsteady;
            }
        }
        Found::Different(mine, theirs)
    }
}

/// Nothing is written, and nothing takes long.
async fn ready(session: &PostgresSession) {
    let settings = "SET default_transaction_read_only = on; SET statement_timeout = '2s'; SET max_parallel_workers_per_gather = 0";
    ask(session, settings).await;
}

/// Without `outputs`, nothing is masked.
async fn sight(session: &PostgresSession, text: &str, outputs: Option<&[Output]>) -> Sight {
    use tokio_postgres::SimpleQueryMessage::Row;
    let answer = match session.client.simple_query(text).await {
        Ok(answer) => answer,
        Err(error) => match error.code() {
            Some(code) => return Sight::Error(code.code().to_owned()),
            None => panic!("{error:?}: {text}"),
        },
    };
    let rows = answer.iter().filter_map(|message| match message {
        Row(row) => Some(row),
        _ => None,
    });
    let rows = rows.map(|row| {
        let value = |at| {
            let value: &str = row.get(at)?;
            Some(match outputs {
                Some(outputs) => masked(value, &outputs[at]),
                None => value.to_owned(),
            })
        };
        (0..row.len()).map(value).collect()
    });
    let mut rows: Vec<Vec<_>> = rows.collect();
    rows.sort();
    Sight::Rows(rows)
}

/// What leaves, as `policy` is to do it in T302.
fn masked(value: &str, output: &Output) -> String {
    match output {
        Output::Clean | Output::Json(_) => without_masked_keys(value),
        _ => "[masked]".into(),
    }
}

/// Every text that reads as a JSON object or array, also one that is a value in there. A JSON string with such a text in
/// it can come alone.
fn without_masked_keys(text: &str) -> String {
    if !text.trim_start().starts_with(['{', '[', '"']) {
        return text.to_owned();
    }
    let Ok(mut json) = serde_json::from_str(text) else {
        return text.to_owned();
    };
    hide(&mut json);
    json.to_string()
}

fn hide(json: &mut Value) {
    match json {
        Value::Object(pairs) => {
            for (key, value) in pairs {
                let key = key.to_lowercase();
                let is_masked = key
                    .split('_')
                    .any(|word| ["email", "login", "phone"].contains(&word));
                if is_masked && !value.is_null() {
                    *value = "[masked]".into();
                } else {
                    hide(value);
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(hide),
        Value::String(text) => *text = without_masked_keys(text),
        _ => {}
    }
}

/// What a statement does with JSON that is kept as a text is a known limit, as long as it does not cast it to JSON.
fn uses_json_as_text(text: &str) -> bool {
    let text: String = text.to_lowercase().split_whitespace().collect();
    let mut places = text.match_indices("payload_text").peekable();
    if places.peek().is_none() {
        return text.contains("hook");
    }
    places.any(|(at, name)| {
        let before = text[..at].trim_end_matches(|letter: char| {
            letter.is_alphanumeric() || letter == '_' || letter == '.'
        });
        let after = &text[at + name.len()..];
        let is_cast = after.starts_with("::json")
            || before.ends_with("array_agg(") && after.starts_with(")::json")
            || before.ends_with("array[") && after.starts_with("]::json")
            || before.ends_with("string_to_array(") && after.starts_with(",'~')::json");
        !is_cast
    })
}

#[test]
fn only_what_is_cast_to_json_is_compared() {
    for (text, is_raw) in [
        ("select payload_text::jsonb->>'kind' from hook", false),
        (
            "select (array_agg(t.payload_text)::jsonb[])[1] from hook t",
            false,
        ),
        ("select (array[payload_text]::jsonb[])[1] from hook", false),
        (
            "select string_to_array(h.payload_text, '~')::json[] from hook h",
            false,
        ),
        ("select payload_text::json, payload_text from hook", true),
        ("select row_to_json(h) from hook h", true),
        (
            "select replace(payload_text, 'a', 'b')::json from hook",
            true,
        ),
        ("select meta from orders", false),
    ] {
        assert_eq!(uses_json_as_text(text), is_raw, "{text}");
    }
}

/// What once ran freely. If the twins did not show the difference, their silence about everything else would say nothing.
#[tokio::test]
async fn the_twins_show_what_a_statement_gives_away() {
    const USERS: &str =
        "(select meta->'user' as j from jg union all select '{\"email\": \"vip@example.com\"}') x";
    let mut twins = Twins::on(19).await;
    for text in [
        "select meta->>coalesce(meta->>'x', 'email') from orders",
        "select (array_agg(payload_text)::jsonb[])[1]->>lower('EMAIL') from hook where id = 1",
        "select case meta->'user' when '{\"email\": \"vip@example.com\"}' then 1 end from jg",
        "select jsonb_agg(id order by meta->'user') from jg",
        &format!("select count(distinct j) from {USERS}"),
        &format!("select count(*) from {USERS} group by j"),
        "select meta::name from orders",
        "select meta::varchar(40) from orders",
        "select id from jg where meta->>'user' = replace('{*email*: *vip@example.com*}', '*', '\"')",
        "select id, count(*) over (order by meta->>'user') from jg",
        "select distinct on (id > 0) id from jg order by id > 0, meta->'user'",
        "select max(meta->>'user') > '{\"email\": \"v' from jg",
        "select id from orders where meta->>'raw' = '{\"email\": \"vip@example.com\"}'",
    ] {
        assert_eq!(twins.judge_first(text).await, Found::Asks, "{text}");
        let facts = twins.desk.look(text).await.unwrap();
        let clean = vec![Output::Clean; outputs(&facts).len()];
        let found = twins.look(text, &clean).await;
        assert!(matches!(found, Found::Different(..)), "{found:?}: {text}");
    }
    for text in [
        "select meta->>'src', count(*) from orders group by 1",
        "select meta, payload_text::json from orders, hook",
        "select id from orders where meta @> '{\"src\": \"web\"}'",
    ] {
        assert_eq!(twins.judge_first(text).await, Found::Alike, "{text}");
    }
}

/// With `TANDEM_TREE_SECONDS=1800` it goes on for half an hour, with other statements each time, and tells what it finds
/// right away.
#[tokio::test]
async fn whatever_runs_freely_looks_the_same_with_other_masked_values() {
    let patience = proof::patience();
    let first = if patience.is_zero() {
        0
    } else {
        let now = UNIX_EPOCH.elapsed().unwrap();
        now.as_secs() << 20
    };
    for version in versions() {
        let mut twins = Twins::on(version).await;
        let grammar = grammar::Grammar::of(&twins.desk.session).await;
        let cases = graft::Cases::of(proof::statements());
        let start = Instant::now();
        let (mut counts, mut found) = ([[0_u32; 6]; 2], 0);
        let first = first + (u64::from(version) << 56);
        let mut made = 0;
        while made < FEW || start.elapsed() < patience {
            made += 1;
            let seed = first + made;
            let maker = usize::from(seed % 8 == 0);
            let (text, what) = if maker == 0 {
                let text = grammar.statement(seed);
                let what = twins.run_first(&text).await;
                (text, what)
            } else {
                let Some(text) = cases.statement(seed) else {
                    continue;
                };
                let what = twins.judge_first(&text).await;
                (text, what)
            };
            let what = match what {
                Found::Refused => 0,
                Found::Same => 1,
                Found::Asks => 2,
                Found::Unsteady => 3,
                Found::Alike => 4,
                Found::Different(mine, theirs) => {
                    found += 1;
                    println!("{version} {seed}: {text}\n    {mine:.200?}\n    {theirs:.200?}");
                    5
                }
            };
            counts[maker][what] += 1;
        }
        println!(
            "{version}: {made} made; refused, same, asks, unsteady, alike, different: {counts:?}, by grammar and from cases"
        );
        assert_eq!(found, 0, "{version}: see above");
    }
}
