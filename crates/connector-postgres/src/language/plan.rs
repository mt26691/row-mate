//! What this version runs, and how. It only reads, until T703.
//!
//! This is not what keeps a statement from writing. The server does that, see `read.rs`, also for what nobody can see
//! in the text. Here the human gets a clear answer early, and the few statements that reach around a transaction are
//! kept out. So what runs is a list, and everything else is refused.

use pg_query::NodeEnum;
use pg_query::protobuf::{CopyStmt, VariableSetKind, VariableSetStmt};
use tandem_connector_api::{Refusal, StatementClass};

use super::look::class_alone;
use super::parser;
use super::scan::{Kind, Scanner};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// It changes settings of the session and nothing else, so what it did has to stay.
    pub keeps: bool,
    /// It answers with lines and not with rows.
    pub copies: bool,
    /// We cannot read it, so the server may explain what is wrong with it. If nothing is, it is still not run.
    pub is_unknown: bool,
}

pub(crate) fn plan(statement: &str) -> Result<Plan, Refusal> {
    let Some(first) = first_word(statement) else {
        return Err(Refusal::NoStatement);
    };
    let Some(tree) = parser::parse(statement) else {
        // A query of a version that our grammar does not know, a very long one, or one with a mistake in it.
        let begins_a_query = [
            "(", "select", "with", "values", "table", "explain", "show", "fetch", "execute",
        ]
        .iter()
        .any(|word| first.eq_ignore_ascii_case(word));
        return Ok(Plan {
            is_unknown: !begins_a_query,
            ..Plan::default()
        });
    };
    let mut statements = tree
        .stmts
        .iter()
        .filter_map(|raw| raw.stmt.as_ref()?.node.as_ref());
    match (statements.next(), statements.next()) {
        (None, _) => Err(Refusal::NoStatement),
        (Some(only), None) => plan_of(only).ok_or(Refusal::OnlyReads),
        _ => Err(Refusal::SeveralStatements),
    }
}

fn plan_of(statement: &NodeEnum) -> Option<Plan> {
    use NodeEnum as N;
    let plan = Plan::default();
    match statement {
        N::SelectStmt(_) | N::ExplainStmt(_) => {
            let writes = matches!(
                class_alone(statement),
                StatementClass::Write | StatementClass::Ddl
            );
            (!writes).then_some(plan)
        }
        // What `DO`, a procedure or a prepared statement does is out of sight. The server refuses it if it writes.
        N::VariableShowStmt(_)
        | N::CallStmt(_)
        | N::DoStmt(_)
        | N::PrepareStmt(_)
        | N::ExecuteStmt(_)
        | N::DeallocateStmt(_)
        | N::FetchStmt(_)
        | N::ClosePortalStmt(_) => Some(plan),
        N::CopyStmt(copy) => {
            let copies = is_sent_to_us(copy) && class_alone(statement) != StatementClass::Write;
            copies.then_some(Plan { copies, ..plan })
        }
        N::VariableSetStmt(set) => {
            let keeps = !lifts_read_only(set);
            keeps.then_some(Plan { keeps, ..plan })
        }
        N::DiscardStmt(_) => Some(Plan {
            keeps: true,
            ..plan
        }),
        // Also refused: `BEGIN` and its like, and `DECLARE`, `LOCK` and `SAVEPOINT`, which mean nothing without one.
        // `LISTEN`, because nobody would show what arrives. `LOAD`, `CHECKPOINT`, `VACUUM`, `ANALYZE` and `REINDEX`,
        // which a read-only transaction allows.
        _ => None,
    }
}

/// And not to a file or a program on the server.
fn is_sent_to_us(copy: &CopyStmt) -> bool {
    !copy.is_from && !copy.is_program && copy.filename.is_empty()
}

fn lifts_read_only(set: &VariableSetStmt) -> bool {
    let names = |name: &str| set.name.eq_ignore_ascii_case(name);
    match set.kind() {
        // `SET TRANSACTION` belongs to a transaction, and the other one to all that follow.
        VariableSetKind::VarSetMulti => {
            !names("SESSION CHARACTERISTICS")
                || set.args.iter().any(|arg| {
                    matches!(&arg.node, Some(NodeEnum::DefElem(mode)) if mode.defname == "transaction_read_only")
                })
        }
        // The session started with it on, so a reset is harmless.
        VariableSetKind::VarReset | VariableSetKind::VarSetDefault => names("transaction_read_only"),
        VariableSetKind::VarResetAll => false,
        _ => names("transaction_read_only") || names("default_transaction_read_only"),
    }
}

/// The word or the sign that the statement begins with.
fn first_word(statement: &str) -> Option<&str> {
    Scanner::new(statement)
        .find(|token| !matches!(token.kind, Kind::Comment | Kind::Semicolon))
        .map(|token| &statement[token.start..token.end])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNS: Plan = Plan {
        keeps: false,
        copies: false,
        is_unknown: false,
    };
    const KEEPS: Plan = Plan {
        keeps: true,
        ..RUNS
    };
    const COPIES: Plan = Plan {
        copies: true,
        ..RUNS
    };
    const UNKNOWN: Plan = Plan {
        is_unknown: true,
        ..RUNS
    };

    fn assert_plans(expected: Result<Plan, Refusal>, statements: &[&str]) {
        for statement in statements {
            assert_eq!(plan(statement), expected, "{statement}");
        }
    }

    #[test]
    fn what_reads_runs() {
        assert_plans(
            Ok(RUNS),
            &[
                "SELECT 1",
                "  -- xếp theo ngày 🗓\n/* a /* b */ */ select 1",
                "WITH a AS (SELECT 1) TABLE a",
                "(VALUES (1))",
                "SELECT my_function()",
                "SELECT set_config('default_transaction_read_only', 'off', false)",
                "SELECT 1 FOR UPDATE",
                "SHOW ALL",
                "EXPLAIN SELECT 1",
                "EXPLAIN UPDATE a SET b = 1",
                "CALL a()",
                "DO 'BEGIN END'",
                "PREPARE a AS SELECT 1",
                "EXECUTE a",
                "DEALLOCATE ALL",
                "FETCH a",
                "CLOSE ALL",
            ],
        );
        assert_plans(
            Ok(COPIES),
            &["COPY a TO STDOUT", "COPY (SELECT 1) TO STDOUT (FORMAT csv)"],
        );
    }

    #[test]
    fn settings_stay() {
        assert_plans(
            Ok(KEEPS),
            &[
                "SET work_mem = '1MB'",
                "SET LOCAL work_mem = '1MB'",
                "SET TIME ZONE 'Asia/Ho_Chi_Minh'",
                "SET ROLE reader",
                "RESET work_mem",
                "RESET ALL",
                "RESET default_transaction_read_only",
                "SET default_transaction_read_only TO DEFAULT",
                "SET SESSION CHARACTERISTICS AS TRANSACTION ISOLATION LEVEL SERIALIZABLE",
                "DISCARD PLANS",
            ],
        );
    }

    #[test]
    fn what_writes_or_belongs_to_a_transaction_is_refused() {
        assert_plans(
            Err(Refusal::OnlyReads),
            &[
                "UPDATE a SET b = 1",
                "WITH a AS (DELETE FROM b RETURNING *) SELECT * FROM a",
                "SELECT 1 INTO a",
                "CREATE TEMP TABLE a (b int)",
                "EXPLAIN ANALYZE DELETE FROM a",
                "BEGIN",
                "START TRANSACTION READ WRITE",
                "COMMIT",
                "COMMIT AND CHAIN",
                "ROLLBACK",
                "SAVEPOINT a",
                "PREPARE TRANSACTION 'a'",
                "SET default_transaction_read_only = off",
                "SET \"DEFAULT_transaction_read_only\" TO off",
                "SET SESSION default_transaction_read_only = off",
                "SET transaction_read_only = off",
                "RESET transaction_read_only",
                "SET TRANSACTION READ WRITE",
                "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE",
                "SET SESSION CHARACTERISTICS AS TRANSACTION ISOLATION LEVEL SERIALIZABLE, READ WRITE",
                "COPY a FROM STDIN",
                "COPY a TO '/tmp/a'",
                "COPY a TO PROGRAM 'cat'",
                "COPY (DELETE FROM a RETURNING *) TO STDOUT",
                "DECLARE a CURSOR WITH HOLD FOR SELECT 1",
                "LOCK TABLE a",
                "LISTEN a",
                "NOTIFY a",
                "LOAD 'a'",
                "CHECKPOINT",
                "VACUUM",
                "ANALYZE",
                "REINDEX TABLE a",
                "ALTER SYSTEM SET work_mem = '1MB'",
            ],
        );
    }

    #[test]
    fn one_run_is_one_statement() {
        assert_plans(
            Err(Refusal::NoStatement),
            &["", " \n", ";", "-- nothing", "/* nothing */ ; "],
        );
        assert_plans(
            Err(Refusal::SeveralStatements),
            &["SELECT 1; SELECT 2", "COMMIT; DELETE FROM a"],
        );
    }

    /// Too long and too deep for us. The server could still run it.
    #[test]
    fn what_we_cannot_read_runs_only_if_it_begins_like_a_query() {
        let long = format!("/* {} */", "x".repeat(1 << 20));
        let deep = "1+".repeat(5_000) + "1";
        for read in ["SELECT 1", "(SELECT 1)", "with a AS (SELECT 1) TABLE a"] {
            assert_plans(Ok(RUNS), &[&format!("{long} {read}")]);
        }
        assert_plans(Ok(RUNS), &[&format!("SELECT {deep}"), "SELECT FROM WHERE"]);
        for other in [
            "COPY a TO PROGRAM 'cat'",
            "COMMIT",
            "DO 'BEGIN END'",
            "ALTER SYSTEM RESET ALL",
        ] {
            assert_plans(Ok(UNKNOWN), &[&format!("{long} {other}")]);
        }
        assert_plans(
            Ok(UNKNOWN),
            &[
                &format!("COPY (SELECT {deep}) TO PROGRAM 'cat'"),
                "SELCT 1",
                "'",
            ],
        );
    }
}
