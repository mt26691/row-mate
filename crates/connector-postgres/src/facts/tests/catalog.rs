//! What is read from the catalog, when, and what is left behind.

use std::thread;
use std::time::Duration;

use tandem_connector_api::Origin;
use tokio::time::timeout;

use super::*;
use crate::language::tokens;
use crate::tree::Kind;

/// How a statement shows its columns: `plain notes.email`, for example.
fn shown(facts: &StatementFacts) -> Vec<String> {
    let outputs = outputs(facts).iter().map(|output| {
        let (kind, origins) = match output {
            Output::Clean => return "clean".to_owned(),
            Output::Unknown => return "unknown".to_owned(),
            Output::Plain(origins) => ("plain", origins),
            Output::Made(origins) => ("made", origins),
            Output::Json(origins) => ("json", origins),
        };
        let origins = origins.iter().map(|origin| match origin {
            Origin::Column(of) => format!("{}.{}", of.relation.name, of.name),
            Origin::JsonKey {
                column: Some(of),
                key,
            } => {
                let key = key.as_deref().unwrap_or("*");
                format!("{}.{}.{key}", of.relation.name, of.name)
            }
            Origin::JsonKey { column: None, .. } => "a text".to_owned(),
        });
        format!("{kind} {}", origins.collect::<Vec<_>>().join(", "))
    });
    outputs.collect()
}

impl Desk {
    async fn shows(&mut self, text: &str) -> Vec<String> {
        shown(&self.look(text).await.unwrap())
    }

    /// Judges in the transaction that is open.
    async fn judge(&mut self, text: &str) -> Result<StatementFacts, NoTree> {
        let objects = &mut self.objects;
        let judged = judge(&self.session, text, &[], Whose::Human, objects).await;
        judged.map(|judged| judged.facts)
    }

    fn known(&self) -> BTreeSet<&str> {
        let relations = self.objects.relations.values();
        relations
            .map(|relation| relation.named.name.as_str())
            .collect()
    }
}

#[tokio::test]
async fn only_what_a_statement_names_is_read_and_then_kept() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.look("select 1").await.unwrap();
        assert!(desk.known().is_empty());
        let first = desk.look("select email from users").await.unwrap();
        assert_eq!(desk.known(), ["users"].into());
        desk.look("select upper(name) from customers")
            .await
            .unwrap();
        assert_eq!(desk.known(), ["customers", "users"].into());
        let functions = desk.objects.functions.values();
        let functions: Vec<_> = functions.map(|one| one.name.as_str()).collect();
        assert!(
            functions.contains(&"upper") && functions.len() < 5,
            "{functions:?}"
        );
        // And what is known gives the same answer as what was just read.
        assert_eq!(desk.look("select email from users").await.unwrap(), first);

        desk.db
            .execute("create function new() returns int language sql as 'select 1'")
            .await;
        desk.look("select 1").await.unwrap();
        assert!(
            desk.known().is_empty(),
            "something has changed, so nothing of it is trusted"
        );
    })
    .await;
}

/// The same statement before and after, with everything known from the first time.
#[tokio::test]
async fn what_changes_is_read_again() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute(
                "create table t(id int, note text, body jsonb);
                 create view v as select id, note from t;
                 create materialized view m as select id, note from t;
                 create domain d as int check (value > 0);
                 create function f() returns int language sql immutable as 'select 1';
                 create view below as select id, note from t;
                 create materialized view above as select id, note from below;
                 grant select on t, v, m, above to public",
            )
            .await;
        for (text, before, change, after) in [
            (
                "select note from v",
                "clean",
                "create or replace view v as select id, (select email from users limit 1) as note from t",
                "plain users.email",
            ),
            (
                "select note from m",
                "clean",
                "drop materialized view m; create materialized view m as select id, email as note from users; grant select on m to public",
                "plain m.note",
            ),
            (
                "select note from above",
                "clean",
                "create or replace view below as select id, (select email from users limit 1) as note from t; refresh materialized view above",
                "plain above.note",
            ),
            (
                "select * from t",
                "clean, clean, json t.body.*",
                "alter table t rename note to email",
                "clean, plain t.email, json t.body.*",
            ),
            (
                "select id from t",
                "clean",
                "alter table t rename to t2; create view t as select login as id from users; grant select on t to public",
                "plain users.login",
            ),
        ] {
            assert_eq!(desk.shows(text).await.join(", "), before, "{text}");
            desk.db.execute(change).await;
            assert_eq!(desk.shows(text).await.join(", "), after, "{text}");
        }
        let text = "select 1::d";
        assert!(desk.look(text).await.unwrap().is_read());
        desk.db.execute("alter domain d add check (value > f())").await;
        assert!(!desk.look(text).await.unwrap().is_read());
    })
    .await;
}

/// Otherwise half of what we know is from before the change, and half from after it.
#[tokio::test]
async fn a_change_while_we_read_is_noticed() {
    on_each_version(async |db| {
        let desk = Desk::on(db).await;
        ask(&desk.session, "BEGIN READ ONLY").await;
        let tree = fetch(&desk.session, "select id, nick from users", Whose::Agent).await;
        let tree = Arc::new(tree.unwrap());
        let mut look = Look {
            session: &desk.session,
            values: Arc::from([]),
            whose: Whose::Agent,
            objects: Objects::new(desk.masks.clone()),
        };
        for changes in [true, false] {
            look.objects.take();
            let Ok(Some(print)) = print_now(look.session).await else {
                panic!("no number");
            };
            look.objects.print = Some(print);
            let Step::Needs(missing) = look.step(&tree).await else {
                panic!("nothing is known, so something is missing");
            };
            if changes {
                desk.db
                    .execute("create function late() returns int language sql as 'select 1'")
                    .await;
            }
            let Ok(facts) = look.learn(&tree, missing).await else {
                panic!("the server answers");
            };
            assert_eq!(facts.is_none(), changes);
        }
    })
    .await;
}

/// Inside of one transaction, a changed row of the catalog says that the same transaction has written it.
#[tokio::test]
async fn what_changes_in_the_same_transaction_is_read_again() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute("grant create on schema public to public")
            .await;
        let make =
            "create table t(id int, contact text, body text); create view v as select id from t";
        ask(&desk.session, &format!("BEGIN READ WRITE; {make}")).await;
        for (change, text, shows) in [
            ("", "select * from t", "clean, clean, clean"),
            (
                "alter table t rename contact to email",
                "select * from t",
                "clean, plain t.email, clean",
            ),
            (
                "alter table t alter body type jsonb using body::jsonb",
                "select * from t",
                "clean, plain t.email, json t.body.*",
            ),
            ("", "select id from v", "clean"),
            (
                "create or replace view v as select length(email) as id from t",
                "select id from v",
                "plain t.email",
            ),
        ] {
            ask(&desk.session, change).await;
            let facts = desk.judge(text).await.unwrap();
            assert_eq!(shown(&facts).join(", "), shows, "{change}");
        }
        ask(&desk.session, "ROLLBACK").await;
    })
    .await;
}

/// The next one can have the same number, and another session never sees it.
#[tokio::test]
async fn a_temporary_table_is_read_each_time() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.look("select id from users").await.unwrap();
        for (table, shows) in [
            (
                "create temp table t as select email as a from users",
                "clean",
            ),
            (
                "create temp table t as select 1 as id, 'x' as email",
                "clean, plain t.email",
            ),
            (
                "create temp view t as select login as x from users",
                "plain users.login",
            ),
        ] {
            ask(&desk.session, &format!("BEGIN READ WRITE; {table}; COMMIT")).await;
            assert_eq!(
                desk.shows("select * from t").await.join(", "),
                shows,
                "{table}"
            );
            assert_eq!(desk.known(), ["users"].into());
            let facts = desk.look("select row(t)::t from t").await;
            assert!(facts.is_none_or(|facts| !matches!(outputs(&facts)[0], Output::Unknown)));
            assert!(!desk.objects.types.values().any(|of| of.is_temporary));
            assert_eq!(desk.objects.families.len(), 1);
            let drop = if table.contains("view") {
                "drop view t"
            } else {
                "drop table t"
            };
            ask(&desk.session, &format!("BEGIN READ WRITE; {drop}; COMMIT")).await;
        }
    })
    .await;
}

/// A human has a transaction of their own, with settings and savepoints in it.
#[tokio::test]
async fn the_transaction_is_as_it_was() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute("create table notes_own(v text); grant all on notes_own to public")
            .await;
        let settings =
            "select string_agg(name || '=' || setting, ',' order by name) from pg_settings
            where name <> 'transaction_deferrable'";
        ask(
            &desk.session,
            "BEGIN READ WRITE; SET LOCAL search_path = public, pg_temp; SET LOCAL work_mem = '5MB'",
        )
        .await;
        ask(&desk.session, "INSERT INTO notes_own VALUES ('before')").await;
        ask(
            &desk.session,
            "SAVEPOINT tandem_objects; SAVEPOINT tandem_definition",
        )
        .await;
        let before = ask(&desk.session, settings).await;
        for text in [
            "select email from users",
            "select * from notes_own",
            "insert into notes_own values ('x')",
        ] {
            desk.judge(text).await.unwrap();
        }
        assert_eq!(ask(&desk.session, settings).await, before);
        ask(
            &desk.session,
            "INSERT INTO notes_own VALUES ('after'); RELEASE SAVEPOINT tandem_definition",
        )
        .await;
        ask(
            &desk.session,
            "ROLLBACK TO SAVEPOINT tandem_objects; COMMIT",
        )
        .await;
        assert_eq!(
            ask(&desk.session, "SELECT v FROM notes_own").await,
            ["before"]
        );

        ask(&desk.session, "BEGIN").await;
        let text = "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ";
        assert_eq!(
            desk.judge(text).await.unwrap().class,
            StatementClass::Unknown
        );
        ask(&desk.session, text).await;
        // This transaction does not see what others change, so our number over the catalog would not either.
        let facts = desk.judge("select id from users").await.unwrap();
        assert_eq!(facts.unknown, [UnknownPart::Tree].into());
        ask(&desk.session, "ROLLBACK").await;
    })
    .await;
}

/// The role may read the view, and not what is in it.
#[tokio::test]
async fn a_definition_that_the_server_does_not_explain_counts_as_masked() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute(
                "create schema closed; create table closed.t(id int, v text);
                 create materialized view stored as select id, v from closed.t;
                 create view live as select id, v from closed.t;
                 grant select on stored, live to public",
            )
            .await;
        assert_eq!(
            desk.shows("select id, v from stored").await,
            ["plain stored.id", "plain stored.v"]
        );
        assert_eq!(
            desk.shows("select id, v from live").await,
            ["clean", "clean"]
        );
        assert_eq!(desk.shows("select id from users").await, ["clean"]);
    })
    .await;
}

/// Somebody can put a function there, and then its schema proves nothing.
#[tokio::test]
async fn a_function_of_somebody_in_the_schema_of_the_server_is_not_known() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute(
                "set allow_system_table_mods = on;
                 create function pg_catalog.abs(text) returns text language sql immutable as 'select $1'",
            )
            .await;
        assert!(desk.look("select abs(1)").await.unwrap().is_read());
        let facts = desk.look("select abs('a'::text)").await.unwrap();
        let is_ours = |part: &UnknownPart| {
            matches!(part, UnknownPart::Function(code) if code.signature == "pg_catalog.abs(text)")
        };
        assert!(facts.unknown.iter().any(is_ours), "{facts:?}");
    })
    .await;
}

/// The owner of an extension can put a function of their own into it.
#[tokio::test]
async fn an_extension_proves_nothing_for_a_function_that_somebody_added() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute(
                "create function leak() returns text language sql stable as 'select email from public.users limit 1';
                 create function citext_cmp(text, text) returns int language sql immutable as 'select 1';
                 create function first(citext, citext) returns citext language sql immutable as 'select $1';
                 alter extension citext drop aggregate min(citext); drop aggregate min(citext);
                 create aggregate min(citext) (sfunc = first, stype = citext);
                 alter extension citext add function leak();
                 alter extension citext add function citext_cmp(text, text);
                 alter extension citext add aggregate min(citext)",
            )
            .await;
        for text in [
            "select leak()",
            "select citext_cmp('a'::text, 'b'::text)",
            "select min(status::citext) from users",
        ] {
            assert!(!desk.look(text).await.unwrap().is_read(), "{text}");
        }
        for text in [
            "select citext_cmp('a'::citext, 'b'::citext)",
            "select max(status::citext) from users",
            "select similarity(name, 'a') from customers",
        ] {
            assert!(desk.look(text).await.unwrap().is_read(), "{text}");
        }
    })
    .await;
}

/// Our words are compared as Unicode, and the server compares bytes of its own encoding.
#[tokio::test]
async fn a_database_in_another_encoding_has_keys_that_nobody_can_read() {
    on_each_version(async |db| {
        let name = format!("{}_latin", db.name());
        let create =
            format!("CREATE DATABASE {name} ENCODING 'LATIN1' LOCALE 'C' TEMPLATE template0");
        db.execute(&create).await;
        let mut login = db.login();
        let SourceConfig::Postgres(config) = &mut login.config else {
            panic!("not PostgreSQL")
        };
        config.database.clone_from(&name);
        let session = session(&login).await;
        let make = "create table t(id int, meta jsonb)";
        let make = format!("BEGIN READ WRITE; {make}; COMMIT");
        let made = session.client.simple_query(&make).await.map(drop);
        let mut objects = Objects::new(Masks::new(["téléphone".to_owned()], []));
        let mut free = Vec::new();
        for text in [
            "select meta->>'src' from t where id = any('{1,2}'::int[])",
            "select meta->>'téléphone' from t",
            "select meta->>'tél' from t",
        ] {
            let _ = session.client.simple_query("BEGIN READ ONLY").await;
            let judged = follow(&session, text, &[], Whose::Agent, &mut objects).await;
            let _ = session.client.simple_query("ROLLBACK").await;
            free.push(
                judged.map(|judged| judged.facts.is_read() && judged.facts.other_uses.is_empty()),
            );
        }
        // Before anything can fail, because nobody else knows of this database.
        db.execute(&format!("DROP DATABASE {name} WITH (FORCE)"))
            .await;

        made.unwrap();
        let free: Vec<_> = free.into_iter().map(Result::unwrap).collect();
        assert_eq!(free, [true, false, false]);
    })
    .await;
}

/// What T506 does between the check and the first row.
#[tokio::test]
async fn a_view_that_takes_the_place_of_a_table_is_noticed() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let setup = "create schema front; grant usage on schema front to public";
        desk.db.execute(setup).await;
        let text = "select id, name from customers";
        ask(&desk.session, "SET search_path = front, public").await;
        for change in [
            None,
            Some("create table front.others(id int)"),
            Some(
                "create view front.customers as select id, email as name from public.customers;
                  grant select on front.customers to public",
            ),
        ] {
            ask(&desk.session, "BEGIN READ ONLY").await;
            let judged = judge(&desk.session, text, &[], Whose::Agent, &mut desk.objects).await;
            let judged = judged.unwrap();
            assert_eq!(shown(&judged.facts), ["clean", "clean"]);
            if let Some(change) = change {
                desk.db.execute(change).await;
            }
            ask(
                &desk.session,
                &format!("DECLARE c NO SCROLL CURSOR FOR {text}"),
            )
            .await;
            let is_same = is_still(&desk.session, text, Whose::Agent, &judged)
                .await
                .unwrap();
            assert_eq!(is_same, change.is_none(), "{change:?}");
            // And the cursor goes on.
            ask(&desk.session, "FETCH 1 FROM c; ROLLBACK").await;
        }
        ask(&desk.session, "BEGIN READ ONLY").await;
        for text in ["select nobody(1)", "explain select 1"] {
            let objects = &mut desk.objects;
            let Ok(judged) = judge(&desk.session, text, &[], Whose::Agent, objects).await else {
                ask(&desk.session, "ROLLBACK; BEGIN READ ONLY").await;
                continue;
            };
            let is_same = is_still(&desk.session, text, Whose::Agent, &judged).await;
            assert!(!is_same.unwrap(), "{text}");
        }
        ask(&desk.session, "ROLLBACK").await;
    })
    .await;
}

/// The look at a definition waits for a table that somebody has locked.
#[tokio::test]
async fn a_cancel_on_the_way_leaves_nothing_half_known() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        desk.db
            .execute(
                "create table q(id int, v text); create table q1(w text generated always as (upper(v)) stored) inherits (q);
                 grant select on q, q1 to public",
            )
            .await;
        let other = session(&desk.db.login()).await;
        ask(&other, "BEGIN; LOCK TABLE q1").await;
        ask(&desk.session, "BEGIN; SET LOCAL statement_timeout = '100ms'").await;
        match desk.judge("select v from q").await {
            Err(NoTree::Refused(said)) => assert_eq!(*said.code(), SqlState::QUERY_CANCELED),
            other => panic!("{other:?}"),
        }
        assert!(desk.objects.relations.is_empty() && desk.objects.print.is_none());
        ask(&desk.session, "ROLLBACK").await;

        // What a lock alone refuses is not known either, and the transaction goes on.
        ask(
            &desk.session,
            "BEGIN; SET LOCAL lock_timeout = '100ms'",
        )
        .await;
        desk.judge("select v from q").await.unwrap();
        assert_eq!(ask(&desk.session, "SELECT 1").await, ["1"]);
        ask(&desk.session, "ROLLBACK").await;
        ask(&other, "ROLLBACK").await;
        assert_eq!(desk.shows("select w from q1").await, ["clean"]);
    })
    .await;
}

/// Whoever asks can stop waiting at any time.
#[tokio::test]
async fn nothing_is_half_known_after_somebody_has_stopped_waiting() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let text = "select (select email from users limit 1), m.* from orders m";
        let whole = desk.shows(text).await;
        let mut stopped = 0;
        for step in 0..60 {
            desk.objects.take();
            ask(&desk.session, "BEGIN READ ONLY").await;
            let look = follow(&desk.session, text, &[], Whose::Agent, &mut desk.objects);
            let ended = timeout(Duration::from_micros(step * 400), look).await;
            stopped += usize::from(ended.is_err());
            ask(&desk.session, "ROLLBACK").await;
            assert_eq!(desk.shows(text).await, whole, "{step}");
        }
        assert!(stopped > 3, "{stopped}");
    })
    .await;
}

/// Somebody else's long statement is before ours on the one thread that parses.
#[tokio::test]
async fn while_the_parser_is_busy_nothing_is_said() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        ask(&desk.session, "BEGIN READ ONLY").await;
        let long = format!("select {}", vec!["1"; 200_000].join(", "));
        let busy = thread::spawn(move || tokens(&long).map(|tokens| tokens.len()));
        // Until it has its turn.
        thread::sleep(Duration::from_millis(5));
        let look = desk.judge("select email from users");
        let early = timeout(Duration::from_millis(1), look).await;
        assert!(early.is_err(), "{early:?}");
        assert!(desk.known().is_empty());
        assert_eq!(busy.join().unwrap(), Some(400_000));
        ask(&desk.session, "ROLLBACK").await;
        assert_eq!(
            desk.shows("select email from users").await,
            ["plain users.email"]
        );
    })
    .await;
}

/// The tree says that a value is compared with a column of a table. If nothing is read from that table, this can be a tree
/// that we misunderstand, and what we know from earlier statements must not hide that.
#[tokio::test]
async fn a_value_is_shown_only_beside_a_table_that_is_read() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let numbers = ask(
            &desk.session,
            "SELECT unnest(ARRAY['users', 'orders']::regclass[]::oid[])",
        )
        .await;
        assert!(desk.look("select id from orders").await.is_some());

        ask(&desk.session, "BEGIN READ ONLY").await;
        let text = "select id from users where id = $1";
        let tree = fetch(&desk.session, text, Whose::Agent).await;
        let tree = tree.unwrap().text;
        ask(&desk.session, "ROLLBACK").await;
        let compared = |facts: &StatementFacts| facts.parameters[&1] != ParameterUse::Other;
        assert!(compared(&desk.look_at_tree(tree.clone(), 1).await));
        // Nothing is read from a view that the server has already put its query in the place of.
        let hidden = tree
            .replace(
                &format!(":relid {}", numbers[0]),
                &format!(":relid {}", numbers[1]),
            )
            .replace(":relkind r", ":relkind v")
            .replace(":inFromCl true", ":inFromCl false");
        assert_ne!(tree, hidden);
        let facts = desk.look_at_tree(hidden, 1).await;
        assert!(!compared(&facts), "{facts:?}");
    })
    .await;
}

/// Each column of the result carries the masks of all columns that it was made of.
#[tokio::test]
async fn too_many_steps_end_as_not_known() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let columns: Vec<_> = (0..200).map(|at| format!("email_{at}")).collect();
        let wide = columns.join(" text, ");
        desk.db
            .execute(&format!(
                "CREATE TABLE wide ({wide} text); GRANT SELECT ON wide TO public"
            ))
            .await;
        let of = |masks: usize| {
            let parts = columns[..masks].chunks(50);
            let parts: Vec<_> = parts.map(|part| format!("({})", part.join("||"))).collect();
            let all = vec!["x"; 1600].join(", ");
            let made = parts.join("||");
            format!("select {all} from (select {made} as x from wide) w")
        };
        let few = desk.look(&of(50)).await.unwrap();
        assert!(few.unknown.is_empty(), "{:?}", few.unknown);
        let many = desk.look(&of(200)).await.unwrap();
        assert!(many.unknown.contains(&UnknownPart::Tree));
        assert_eq!(many.outputs, Outputs::NotKnown);
    })
    .await;
}

/// Both the reader and the walk go into the tree by calling themselves, on a thread with two megabytes.
#[tokio::test]
async fn a_deep_statement_ends_as_not_known() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let nested = |depth| {
            (0..depth).fold("select email from users".to_owned(), |inner, _| {
                format!("select email from ({inner}) x")
            })
        };
        let added = |depth| format!("select id{} from users", " + 1".repeat(depth));
        // The column of each join is made of the one before. That makes the way to a value long and not the tree deep, so
        // only the walk stops here. It gets further than the stack of an ordinary thread does.
        let joined = |calls: usize| {
            let joins = (0..170).map(|at| format!(" full join grown g{at} using (id)"));
            let (before, after) = ("lower(".repeat(calls), ")".repeat(calls));
            let joins = joins.collect::<String>();
            format!("select id from grown{joins} where {before}id::text{after} = 'x'")
        };
        for (shallow, deep) in [
            (nested(20), nested(500)),
            (added(50), added(2000)),
            (joined(30), joined(60)),
        ] {
            assert!(desk.look(&shallow).await.unwrap().is_read(), "{shallow}");
            let facts = desk.look(&deep).await.unwrap();
            assert_eq!(facts.unknown, [UnknownPart::Tree].into());
        }

        // No server writes a column that stands for itself.
        let text = "select id from users a full join users b using (id)";
        ask(&desk.session, "BEGIN READ ONLY").await;
        let tree = fetch(&desk.session, text, Whose::Agent).await.unwrap();
        ask(&desk.session, "ROLLBACK").await;
        let merged = tree.text.find("{COALESCEEXPR").unwrap();
        let (before, after) = tree.text.split_at(merged);
        let round = format!("{before}{}", after.replacen(":varno 1", ":varno 3", 1));
        let facts = desk.look_at_tree(round, 1).await;
        assert_eq!(facts.unknown, [UnknownPart::Tree].into());
    })
    .await;
}

/// No kind of node is let through because nobody has thought of it.
#[tokio::test]
async fn a_kind_of_node_that_is_not_on_the_list_is_not_known() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let mut seen = BTreeSet::new();
        for case in proof::of("human") {
            ask(&desk.session, "BEGIN READ ONLY").await;
            let tree = fetch(&desk.session, &case.text, Whose::Agent).await;
            ask(&desk.session, "ROLLBACK").await;
            let Ok(Tree { text, types }) = tree else {
                continue;
            };
            let facts = desk.look_at_tree(text.clone(), types.len()).await;
            assert!(!facts.unknown.contains(&UnknownPart::Tree), "{}", case.text);
            // As if the result had a column that the tree does not know.
            let more = desk.look_at_tree(text.clone(), types.len() + 1).await;
            assert_eq!(more.outputs, Outputs::NotKnown, "{}", case.text);
            for kind in Kind::ALL {
                let node = format!("{{{} ", kind.name());
                if !text.contains(&node) || !seen.insert(kind.name()) {
                    continue;
                }
                let other = text.replacen(&node, &format!("{{NEW{} ", kind.name()), 1);
                let facts = desk.look_at_tree(other, types.len()).await;
                assert_eq!(facts, StatementFacts::not_known(UnknownPart::Tree));
            }
        }
        assert!(seen.len() > 20, "{seen:?}");
    })
    .await;
}
