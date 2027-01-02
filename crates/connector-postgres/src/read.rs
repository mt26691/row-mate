//! One run, from the text of a statement to its end.
//!
//! **The server keeps a run from writing, and not our look at the text.** Each run has a transaction of its own:
//!
//! 1. `BEGIN READ ONLY`, and one query of ours. From then on the server takes `READ WRITE` from nobody. It does not
//!    matter which settings an earlier statement left behind, because `BEGIN` names the mode itself.
//! 2. The statement is prepared before it runs, and the server prepares only one. Inside of a transaction, no function,
//!    procedure or `DO` can end it either.
//! 3. To run it, the server reads the text a second time. Preparing can run functions of anybody, and one could change
//!    how a text is read, so that a second statement appears in what was the inside of a string. So [`READING`] goes
//!    before each of the two, and nothing that runs foreign code comes between it and the text. Then both readings are
//!    the same, and no text can end the transaction and go on behind it. `COPY` is read only once.
//! 4. `ROLLBACK` is sent together with the statement and takes back what came through anyway. On 15 that is possible:
//!    there a function can use `RESET transaction_read_only`, and large objects can be written in every transaction.
//!    Only `SET`, `RESET` and `DISCARD` end with `COMMIT`. They change the session and can run nothing else.
//! 5. The next run starts only if the server said that no transaction is open.
//!
//! Why it is read twice: the driver runs a prepared statement only with binary values. SQL's own `EXECUTE` would answer
//! with text, but PgBouncer gives prepared statements names of its own and does not change the one in there, and
//! `pg_stat_activity` would hide the statement from everybody who wants to know what runs.
//!
//! That is a good default and no sandbox. What reaches out of the transaction stays: a function that connects to
//! another server, writes a file, or takes an advisory lock.
//!
//! One gap is known from reading and was never hit in a test: if a cancel or the server's time limit ends the first query
//! before its `BEGIN`, the text that is on its way already is prepared outside of our transaction. Only the setting
//! `default_transaction_read_only` holds then, and on 15 a function that runs while preparing can lift it. To close the
//! gap costs a third round trip, which the reads of an agent have to take.
//!
//! **Few ways over the network.** The first two steps go out together, and then the statement with what ends it. So a
//! run takes two round trips, and the transaction is over on the server as soon as its last row is on its way.

mod answer;
mod batch;
mod columns;
pub(crate) mod errors;
#[cfg(test)]
pub(crate) mod tests;
mod values;

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;
use std::time::{Duration, Instant};

use tandem_connector_api::{
    DatabaseError, Extent, Flow, Refusal, RowSink, RunError, RunLimits, RunSummary, Statement,
};
use tokio::time::timeout;
use tokio::{join, select};
use tokio_postgres::{Error, SimpleQueryStream};

use crate::language::plan::{Plan, plan};
use crate::session::PostgresSession;
use crate::sources::off_this_thread;
use answer::{Answer, Filled, read_all};
use batch::Batch;
use columns::Described;
use errors::Fault;

/// How long a read waits at its limit for somebody who wants more rows. So long it holds up a `DROP DATABASE`.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

/// How much earlier than the server we stop waiting, so that its own limit ends neither the read nor the session.
const AHEAD: Duration = Duration::from_millis(500);

/// How long the rest of an answer may take before the server is asked to cancel it. Most results are not much larger
/// than the limit, and then the server has finished long ago.
const ALMOST_OVER: Duration = Duration::from_millis(20);

/// A cancel can come too early, so it is repeated.
const ASK_AGAIN: Duration = Duration::from_millis(500);

/// A server that has not stopped after this time is given up. If somebody waits, the runtime does that sooner.
const STOP_LIMIT: Duration = Duration::from_secs(10);

/// The driver names what it prepares `s0`, `s1` and so on, and `PREPARE s1` is a likely thing to type. So many names in
/// a row can be taken.
const NAMES: usize = 20;

/// All that decides how the server reads a text, see "How a text is read" in `facts/postgres.md`. It goes **directly**
/// before every text that is not ours. Itself it is read in the same way under any setting.
pub(crate) const READING: &str = "\
SET LOCAL client_encoding = 'UTF8';
SET LOCAL standard_conforming_strings = on";

/// Goes out with [`READING`] in front of the text.
const OPEN: &str = "\
BEGIN READ ONLY;
SELECT pg_catalog.current_setting('transaction_read_only'),
       pg_catalog.current_setting('statement_timeout'),
       pg_catalog.current_setting('transaction_timeout', true),
       pg_catalog.pg_is_in_recovery()";

pub(crate) async fn run(
    session: &PostgresSession,
    statement: &Statement,
    limits: RunLimits,
    rows: &mut dyn RowSink,
) -> Result<RunSummary, RunError> {
    // First, so that a cancel counts from the beginning.
    let _turn = session.turn().await;
    if let Some(at) = statement.text.find('\0') {
        return Err(errors::zero_byte(at).into());
    }
    let text = statement.text.clone();
    let plan = off_this_thread(move || plan(&text))
        .await
        .map_err(RunError::Refused)?;
    if !session.is_ready() {
        return Err(RunError::ConnectionLost);
    }
    let now = Instant::now();
    let mut run = Run {
        session,
        text: &statement.text,
        plan,
        began: now,
        sent: now,
        server: Server::default(),
    };
    let extent = run.carry_out(limits, rows).await?;
    Ok(RunSummary { extent })
}

/// What the server says about the transaction of a run.
#[derive(Default)]
struct Server {
    /// How long one statement may take, and the whole transaction. The second one came with version 17.
    statement_limit: Option<Duration>,
    transaction_limit: Option<Duration>,
    /// It follows another server.
    is_replica: bool,
}

struct Run<'a> {
    session: &'a PostgresSession,
    text: &'a str,
    plan: Plan,
    /// When we sent the beginning of the transaction, and what runs now. On the server both are a little later.
    began: Instant,
    sent: Instant,
    server: Server,
}

impl Run<'_> {
    async fn carry_out(
        &mut self,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<Extent, RunError> {
        let mut tries = 1;
        let prepared = loop {
            match self.prepare().await {
                Ok(prepared) => break prepared,
                Err(RunError::ConnectionLost) => return Err(RunError::ConnectionLost),
                Err(error) => {
                    roll_back(self.session).await?;
                    if tries == NAMES || !errors::is_name_taken(&error) {
                        return Err(error);
                    }
                    tries += 1;
                }
            }
        };
        let client = &self.session.client;
        let types = self.session.heard.take_types();
        let columns = columns::described(prepared.columns(), &types);
        let names = columns::ask_for_names(&columns);
        let before = names.map_or_else(
            || READING.to_owned(),
            |names| format!("{names};\n{READING}"),
        );
        let before = client.simple_query_raw(&before).await.map_err(lost)?;
        self.sent = Instant::now();
        let (answer, ending) = self.send(prepared).await?;

        let read = async {
            let names = read_all(before).await?;
            let mut answer = answer?;
            let (columns, batch) = if self.plan.copies {
                (vec![columns::of_lines()], Batch::new([None]))
            } else {
                let batch = Batch::new(columns.iter().map(Described::native));
                (columns::named(columns, names), batch)
            };
            rows.columns(columns);
            let read = self.read(&mut answer, batch, limits, rows).await;
            if matches!(read, Err(Fault::Unreadable)) {
                self.stop(&mut answer).await?;
            }
            read
            // Here the answer goes, and what is left of it. The end of the transaction comes behind it.
        };
        let read = read.await;
        let read = match read {
            Ok(extent) => Ok(extent),
            Err(fault) => Err(self.explain(fault, true)?),
        };

        let ended = match read_all(ending).await {
            Ok(_) => Ok(()),
            Err(fault) => Err(self.explain(fault, true)?),
        };
        // A cancel that came late can hit the end instead of the statement.
        if !self.session.heard.is_idle() {
            roll_back(self.session).await?;
        }
        let extent = read?;
        if self.plan.keeps {
            ended?;
        } else if self.session.heard.take_other_encoding() {
            return Err(errors::another_encoding().into());
        }
        Ok(extent)
    }

    /// Opens the transaction and lets the server look at the statement. Nothing of it has run then, except for functions
    /// that the server needs for the look itself, such as the check of a domain.
    async fn prepare(&mut self) -> Result<tokio_postgres::Statement, RunError> {
        self.began = Instant::now();
        self.sent = self.began;
        let client = &self.session.client;
        // What a `SET` of the human did, and we took back.
        self.session.heard.take_other_encoding();
        let opening = format!("{OPEN};\n{READING}");
        let opening = client.simple_query_raw(&opening).await.map_err(lost)?;
        let (opening, prepared, looked) = join!(
            // They are sent in this order.
            biased;
            read_all(opening),
            client.prepare(self.text),
            async { read_all(client.simple_query_raw(READING).await?).await },
        );
        let opening = match opening {
            Ok(opening) => opening,
            Err(fault) => return Err(self.explain(fault, false)?.into()),
        };
        let [is_read_only, statement, transaction, is_replica] = opening.as_slice() else {
            return Err(RunError::ConnectionLost);
        };
        self.server = Server {
            statement_limit: statement.as_deref().and_then(limit),
            transaction_limit: transaction.as_deref().and_then(limit),
            is_replica: is_replica.as_deref() == Some("t"),
        };
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(error) => return Err(self.explain(error.into(), false)?.into()),
        };
        if let Err(fault) = looked {
            return Err(self.explain(fault, false)?.into());
        }
        // Then the names of the columns are in doubt already.
        if self.session.heard.take_other_encoding() {
            return Err(errors::another_encoding().into());
        }
        // Somebody between us and the server did something else with it.
        if is_read_only.as_deref() != Some("on") || !self.session.heard.is_in_transaction() {
            return Err(RunError::ConnectionLost);
        }
        if self.session.was_cancelled() {
            return Err(errors::cancelled_early().into());
        }
        if self.plan.is_unknown {
            return Err(RunError::Refused(Refusal::OnlyReads));
        }
        Ok(prepared)
    }

    /// Sends the statement and, right behind it, what ends the transaction.
    async fn send(
        &self,
        prepared: tokio_postgres::Statement,
    ) -> Result<(Result<Answer, Fault>, SimpleQueryStream), RunError> {
        let client = &self.session.client;
        let end = if self.plan.keeps {
            // Between two runs it is always this one, so that we notice when a statement changes it.
            "SET client_encoding = 'UTF8'; COMMIT"
        } else {
            "ROLLBACK"
        };
        if !self.plan.copies {
            let answer = client.simple_query_raw(self.text).await.map_err(lost)?;
            // Before the end, because behind it a pooler can give us another server, and this one keeps the name.
            drop(prepared);
            let ending = client.simple_query_raw(end).await.map_err(lost)?;
            return Ok((Ok(Answer::of_rows(answer)), ending));
        }
        let mut lines = pin!(client.copy_out(&prepared));
        // The first look sends it. Waiting for the answer first would leave the transaction open in between.
        let begun = poll_fn(|context| Poll::Ready(lines.as_mut().poll(context))).await;
        let ending = client.simple_query_raw(end).await.map_err(lost)?;
        let lines = match begun {
            Poll::Ready(lines) => lines,
            Poll::Pending => lines.await,
        };
        Ok((lines.map(Answer::of_lines).map_err(Fault::from), ending))
    }

    async fn read(
        &self,
        answer: &mut Answer,
        mut batch: Batch,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<Extent, Fault> {
        let mut left = limits.max_rows();
        loop {
            let filled = answer.fill(&mut batch, left).await;
            left -= batch.rows();
            let flow = match batch.take()? {
                Some(ready) => rows.rows(ready).await,
                None => Flow::GoOn,
            };
            // Also after an error: the rows before it have arrived.
            let has_ended = matches!(filled?, Filled::ToTheEnd);
            if has_ended {
                return Ok(Extent::All);
            }
            if flow == Flow::Stop {
                let has_more = self.stop(answer).await?;
                return Ok(if has_more {
                    Extent::Memory
                } else {
                    Extent::All
                });
            }
            if left > 0 {
                continue;
            }
            // The limit is reached only if there is one more.
            let Some(next) = answer.row().await? else {
                return Ok(Extent::All);
            };
            if self.pause(rows).await == Flow::Stop {
                self.stop(answer).await?;
                return Ok(Extent::Limit);
            }
            batch.push(&next)?;
            left = limits.page();
        }
    }

    /// Waits until somebody wants more rows. Nothing is read meanwhile, so the server waits too.
    async fn pause(&self, rows: &mut dyn RowSink) -> Flow {
        let left = |limit: Option<Duration>, since: Instant| {
            limit.map(|limit| limit.saturating_sub(since.elapsed() + AHEAD))
        };
        let left = [
            left(self.server.statement_limit, self.sent),
            left(self.server.transaction_limit, self.began),
        ]
        .into_iter()
        .flatten()
        .fold(self.session.patience, Duration::min);
        if left.is_zero() {
            return Flow::Stop;
        }
        select! {
            biased;
            () = self.session.cancelled() => Flow::Stop,
            flow = timeout(left, rows.limit_reached(left)) => flow.unwrap_or(Flow::Stop),
        }
    }

    /// Ends the answer before its time. Returns whether it had more rows, as far as we know.
    async fn stop(&self, answer: &mut Answer) -> Result<bool, Fault> {
        let start = Instant::now();
        let mut rest = pin!(answer.skip());
        if let Ok(has_more) = timeout(ALMOST_OVER, &mut rest).await {
            return has_more;
        }
        while start.elapsed() < STOP_LIMIT {
            // A server that waits for us to read can sleep through a cancel until somebody reads, so both at once.
            let ((), rest) = join!(self.session.ask_to_cancel(), timeout(ASK_AGAIN, &mut rest));
            if let Ok(has_more) = rest {
                return has_more;
            }
        }
        Err(Fault::Lost)
    }

    /// What the server said, for the human. `ran` tells whether the statement was at work.
    fn explain(&self, fault: Fault, ran: bool) -> Result<DatabaseError, RunError> {
        let (said, text) = match fault {
            Fault::Said(said) => (said, Some(self.text)),
            Fault::SaidToUs(said) => (said, None),
            Fault::Unreadable => return Ok(errors::another_encoding()),
            Fault::Lost => return Err(RunError::ConnectionLost),
        };
        let cause = errors::cause(
            &said,
            text,
            self.session.was_cancelled(),
            self.server
                .statement_limit
                .filter(|limit| self.sent.elapsed() >= *limit),
            self.server.is_replica,
        );
        Ok(errors::database_error(&said, text, cause, ran))
    }
}

/// Makes sure that no transaction is open. Otherwise nobody may use the session again.
pub(crate) async fn roll_back(session: &PostgresSession) -> Result<(), RunError> {
    for _ in 0..3 {
        let answer = session.client.simple_query_raw("ROLLBACK").await;
        let _ = read_all(answer.map_err(lost)?).await;
        if session.heard.is_idle() {
            return Ok(());
        }
    }
    Err(RunError::ConnectionLost)
}

/// Sending fails only if the connection is gone.
fn lost(_: Error) -> RunError {
    RunError::ConnectionLost
}

/// Reads a limit as the server writes it, such as `2s` or `1min`. `0` is none.
pub(crate) fn limit(text: &str) -> Option<Duration> {
    let unit = text.find(|c: char| !c.is_ascii_digit())?;
    let (number, unit) = text.split_at(unit);
    let milliseconds = match unit {
        "ms" => 1,
        "s" => 1_000,
        "min" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return None,
    };
    let number: u64 = number.parse().ok()?;
    Some(Duration::from_millis(number.checked_mul(milliseconds)?))
}
