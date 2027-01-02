//! What a statement does, out of the server's own tree of it: what it touches, where each column of its result comes
//! from, and what it does with masked values. Whether it may run is decided in `policy`.
//!
//! The rules are in `SECURITY.md`, "When is a statement a read?" and "Masking". `knowledge/proof/` has the same once more
//! in Python, and the tests compare the two. Nothing here goes by a name that a statement can choose.
//!
//! [`judge`] goes this way:
//!
//! 1. The server looks at the statement and prints its tree, see `tree.rs`. From then on, the locks of that look keep
//!    every table and view in it as it is.
//! 2. One number over the catalog says whether what we know of other statements still holds.
//! 3. [`walk`](walk::walk) follows every value. What the tree names and we do not know is read from the catalog, and then
//!    the walk starts again. Checks of domains, materialized views and generated columns are judged like statements.
//! 4. If something was read, the number has to be the same afterwards. Otherwise it belongs to two different states.
//!
//! Whatever goes wrong on the way means that nothing is known, and never that there is nothing to know.
//!
//! The locks keep a table as it is, but not the way from a name to it: a new view in a schema that comes earlier in
//! `search_path` takes its place at once. So whoever runs the text asks [`is_still`] once it has begun to run.

// The masks of T314, the results of T315 and the reads of T506 need it, and none of them is built.
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "T314, T315 and T506 are the first to use it")
)]

mod allowed;
mod attached;
mod constants;
mod loading;
mod marks;
mod objects;
#[cfg(test)]
mod tests;
mod text;
mod walk;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread;

use tandem_connector_api::{
    Answer, Language, MaskedUse, Outputs, ParameterUse, StatementClass, StatementFacts,
    UnknownPart, UsedFor,
};
use tokio::sync::oneshot;
use tokio_postgres::Error;
use tokio_postgres::error::SqlState;

use crate::language::{PostgresLanguage, later};
use crate::session::PostgresSession;
use crate::tree::{Doubt, NoTree, Tree, Whose, fetch, read};
use loading::{ENTER, ENTER_DEFINITION, LEAVE, LEAVE_DEFINITION, Question, print};
use marks::{Mark, output};
pub(crate) use objects::Objects;
use objects::{Check, Defined, Definition, Missing, Print};
use walk::{Parameter, Seen, walk};

/// At its limit the walk needs more than the 2 MB of a thread of the pool in a debug build, and 170 joins are enough to
/// get there. Whoever runs out of stack takes the whole app along.
const STACK: usize = 16 << 20;

/// How often something may turn up that has to be read first. Each time it is something that the last answer named, so
/// this is how deep views, domains and types are built on each other.
const ROUNDS: usize = 50;

/// How often the catalog may change while we read it.
const TRIES: usize = 3;

/// What a statement does, and what the server read it as when we looked.
pub(crate) struct Judged {
    pub facts: StatementFacts,
    /// `None` if nobody knows enough about it to recognise it.
    read_as: Option<ReadAs>,
}

struct ReadAs {
    tree: Arc<Tree>,
    print: Print,
}

impl From<StatementFacts> for Judged {
    fn from(facts: StatementFacts) -> Self {
        Self {
            facts,
            read_as: None,
        }
    }
}

/// Says what a statement does. The transaction has to be open, and stays as it is, apart from the locks that the look at
/// the statement takes.
///
/// `values` are those of `$1`, `$2` and so on, as texts, and nothing for one that is not known yet: comparing a JSON text
/// with such a one asks. For NULL, an empty text will do. They have to be the values that the statement then runs with.
///
/// `objects` holds what is known of this source. It is empty at first, and again after an error.
///
/// It can take a while: for its turn on the thread of `language/parser.rs`, where every person goes first, for a lock
/// that somebody holds, and for a long tree. Nothing goes to the server before the text has been looked at, and until
/// this returns there are no facts at all. Whoever does not want to wait drops the future and rolls back, and has then
/// learned nothing: the statement counts as not known, never as harmless.
///
/// An error means that nobody may take the statement for a read either, and [`NoTree`] says what is left of the
/// transaction.
pub(crate) async fn judge(
    session: &PostgresSession,
    text: &str,
    values: &[Option<String>],
    whose: Whose,
    objects: &mut Objects,
) -> Result<Judged, NoTree> {
    let statement: Arc<str> = text.into();
    let same = statement.clone();
    let doubt = later(move || text::doubt(&same)).await;
    if let Some(doubt) = doubt.unwrap_or(Some("a text that nobody could look at")) {
        let doubt = UnknownPart::Syntax(doubt.to_owned());
        return Ok(StatementFacts::not_known(doubt).into());
    }
    // By itself, so that a person waits for one of the two at most.
    let look = later(move || PostgresLanguage.quick_look(&statement)).await;
    let missing_where = look.map_or(Answer::CannotTell, |look| look.missing_where);
    let mut judged = follow(session, text, values, whose, objects).await?;
    judged.facts.missing_where = missing_where;
    Ok(judged)
}

/// Whether the same text, in the same transaction, still means what was judged. Ask it after the text has begun to run
/// and before anything of its result goes out, for example between `DECLARE` and the first `FETCH`. From `DECLARE` on,
/// what it reads from is locked, so a yes counts for that run too. If it is no, roll back and judge again.
///
/// It is also no if something else in the catalog has changed, or if nothing was known in the first place.
pub(crate) async fn is_still(
    session: &PostgresSession,
    text: &str,
    whose: Whose,
    judged: &Judged,
) -> Result<bool, NoTree> {
    let Some(read_as) = &judged.read_as else {
        return Ok(false);
    };
    let tree = match fetch(session, text, whose).await {
        Ok(tree) => tree,
        Err(NoTree::NotKnown(_)) => return Ok(false),
        Err(other) => return Err(other),
    };
    let print = match print_now(session).await {
        Ok(print) => print,
        Err(Trouble::NotKnown) => None,
        Err(Trouble::Ends(error)) => return Err(error),
    };
    let is_same = tree.text == read_as.tree.text && tree.types == read_as.tree.types;
    Ok(is_same && print.as_ref() == Some(&read_as.print))
}

/// Everything that comes from the tree.
async fn follow(
    session: &PostgresSession,
    text: &str,
    values: &[Option<String>],
    whose: Whose,
    objects: &mut Objects,
) -> Result<Judged, NoTree> {
    let tree = match fetch(session, text, whose).await {
        Ok(tree) => Arc::new(tree),
        Err(NoTree::NotKnown(_)) => {
            return Ok(StatementFacts::not_known(UnknownPart::Tree).into());
        }
        Err(other) => return Err(other),
    };
    let mut look = Look {
        session,
        values: values.into(),
        whose,
        objects: objects.take(),
    };
    let facts = look.judge(&tree).await?;
    look.objects.forget_temporary();
    let print = look.objects.print.clone();
    *objects = look.objects;
    Ok(Judged {
        facts,
        read_as: print.map(|print| ReadAs { tree, print }),
    })
}

/// Why there is nothing to say.
enum Trouble {
    /// The transaction goes on.
    NotKnown,
    Ends(NoTree),
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Ends(error.into())
    }
}

async fn print_now(session: &PostgresSession) -> Result<Option<Print>, Trouble> {
    enter(session).await?;
    let print = print(session).await;
    leave(session, print).await
}

async fn enter(session: &PostgresSession) -> Result<(), Trouble> {
    session.client.simple_query(ENTER).await?;
    Ok(())
}

/// Takes back whatever our questions have set. That also helps if the server refused one of them.
async fn leave<T>(session: &PostgresSession, answer: Result<T, Error>) -> Result<T, Trouble> {
    if let Err(error) = &answer
        && error
            .code()
            .is_none_or(|code| *code == SqlState::QUERY_CANCELED)
    {
        return answer.map_err(Trouble::from);
    }
    session.client.simple_query(LEAVE).await?;
    answer.map_err(|_| Trouble::NotKnown)
}

struct Look<'s> {
    session: &'s PostgresSession,
    values: Arc<[Option<String>]>,
    whose: Whose,
    objects: Objects,
}

/// How far a walk has come with what is known.
enum Step {
    Needs(Missing),
    Done(Box<StatementFacts>),
}

impl Look<'_> {
    async fn judge(&mut self, tree: &Arc<Tree>) -> Result<StatementFacts, NoTree> {
        let not_known = || StatementFacts::not_known(UnknownPart::Tree);
        for _ in 0..TRIES {
            let before = match print_now(self.session).await {
                Ok(Some(print)) => print,
                Ok(None) | Err(Trouble::NotKnown) => return Ok(not_known()),
                Err(Trouble::Ends(error)) => return Err(error),
            };
            if self.objects.print.as_ref() != Some(&before) {
                self.objects.take();
                self.objects.print = Some(before);
            }
            let missing = match self.step(tree).await {
                Step::Done(facts) => return Ok(*facts),
                Step::Needs(missing) => missing,
            };
            match self.learn(tree, missing).await {
                // Everything that was read belongs to one state of the catalog.
                Ok(Some(facts)) => return Ok(facts),
                Ok(None) => {}
                Err(Trouble::NotKnown) => {
                    self.objects.take();
                    return Ok(not_known());
                }
                Err(Trouble::Ends(error)) => return Err(error),
            }
        }
        self.objects.take();
        Ok(not_known())
    }

    /// Reads what the statement needs. `None` if the catalog has changed meanwhile.
    async fn learn(
        &mut self,
        tree: &Arc<Tree>,
        mut missing: Missing,
    ) -> Result<Option<StatementFacts>, Trouble> {
        enter(self.session).await?;
        for _ in 0..ROUNDS {
            let questions = match self.objects.load(self.session, missing).await {
                Ok(questions) => questions,
                Err(error) => return leave(self.session, Err(error)).await,
            };
            for question in questions {
                let definition = self.ask(question).await?;
                self.objects.open.push(definition);
            }
            match self.step(tree).await {
                Step::Needs(more) => missing = more,
                Step::Done(facts) => {
                    let after = print(self.session).await;
                    let after = leave(self.session, after).await?;
                    return Ok((after == self.objects.print).then_some(*facts));
                }
            }
        }
        leave(self.session, Ok(())).await?;
        Err(Trouble::NotKnown)
    }

    /// The server explains a definition as it does a statement. It can refuse, for example because the role may not use
    /// a schema that a view reads from. Then what comes out of it is not known, and the rest goes on.
    async fn ask(&self, question: Question) -> Result<Definition, Trouble> {
        let client = &self.session.client;
        client.simple_query(ENTER_DEFINITION).await?;
        let tree = match fetch(self.session, &question.text, self.whose).await {
            Ok(tree) => Some(tree.text),
            Err(NoTree::NotKnown(_)) => None,
            Err(NoTree::Refused(said)) if *said.code() != SqlState::QUERY_CANCELED => None,
            Err(other) => return Err(Trouble::Ends(other)),
        };
        client.simple_query(LEAVE_DEFINITION).await?;
        Ok(Definition {
            of: question.of,
            tree,
        })
    }

    /// Judges the definitions that are open, and then the statement.
    async fn step(&mut self, tree: &Arc<Tree>) -> Step {
        let (mut objects, tree) = (self.objects.take(), tree.clone());
        let values = self.values.clone();
        let done = with_room(move || {
            let step = catch_unwind(AssertUnwindSafe(|| step(&mut objects, &tree, &values)));
            let step = step.unwrap_or_else(|_| {
                objects.take();
                Step::Done(Box::new(StatementFacts::not_known(UnknownPart::Tree)))
            });
            (objects, step)
        })
        .await;
        let Some((objects, step)) = done else {
            return Step::Done(Box::new(StatementFacts::not_known(UnknownPart::Tree)));
        };
        self.objects = objects;
        step
    }
}

/// On a thread of its own, because the walk calls itself for everything that stands inside of something else. `None` if
/// the system gives us none.
async fn with_room<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (answer, result) = oneshot::channel();
    let thread = thread::Builder::new()
        .name("sql-facts".into())
        .stack_size(STACK);
    // Nobody may be waiting any more.
    let job = move || drop(answer.send(work()));
    thread.spawn(job).ok()?;
    result.await.ok()
}

fn step(objects: &mut Objects, tree: &Tree, values: &[Option<String>]) -> Step {
    let missing = objects.settle();
    if !missing.is_empty() {
        return Step::Needs(missing);
    }
    let seen = look_at(&tree.text, values, objects);
    match seen {
        Ok((_, missing)) if !missing.is_empty() => Step::Needs(missing),
        Ok((seen, _)) => Step::Done(Box::new(facts(seen, objects, tree.types.len()))),
        Err(_) => Step::Done(Box::new(StatementFacts::not_known(UnknownPart::Tree))),
    }
}

fn look_at(
    text: &str,
    values: &[Option<String>],
    objects: &Objects,
) -> Result<(Seen, Missing), Doubt> {
    walk(&read(text)?, values, objects)
}

impl Objects {
    /// Judges what is open until nothing new comes out. Domains first, because everything else can use them.
    fn settle(&mut self) -> Missing {
        let open = std::mem::take(&mut self.open);
        let (domains, columns): (Vec<_>, Vec<_>) = open
            .into_iter()
            .partition(|definition| matches!(definition.of, Defined::Domain(_)));
        let mut missing = self.settle_all(&domains);
        if missing.is_empty() {
            missing = self.settle_all(&columns);
        }
        if !missing.is_empty() {
            self.open = domains.into_iter().chain(columns).collect();
        }
        missing
    }

    fn settle_all(&mut self, definitions: &[Definition]) -> Missing {
        loop {
            let mut missing = Missing::default();
            let mut is_done = true;
            for definition in definitions {
                let seen = definition.tree.as_deref();
                let seen = seen.map(|text| look_at(text, &[], self));
                let seen = match seen {
                    Some(Ok((_, more))) if !more.is_empty() => {
                        missing.extend(more);
                        continue;
                    }
                    Some(Ok((seen, _))) => Some(seen),
                    Some(Err(_)) | None => None,
                };
                is_done &= !self.apply(&definition.of, seen);
            }
            if is_done || !missing.is_empty() {
                return missing;
            }
        }
    }

    /// Takes over what came out of a definition, and says whether that is something new.
    fn apply(&mut self, defined: &Defined, seen: Option<Seen>) -> bool {
        match defined {
            Defined::Domain(number) => {
                let is_fine = seen.is_some_and(|seen| seen.unknown.is_empty());
                match self.types.get_mut(number) {
                    Some(domain) if is_fine && domain.check == Check::Doubtful => {
                        domain.check = Check::Fine;
                        self.work_out_traits();
                        true
                    }
                    _ => false,
                }
            }
            Defined::Row(number) => {
                let outputs = seen.and_then(|seen| seen.outputs);
                let has = |test: fn(&Mark) -> bool| {
                    let outputs = outputs.as_ref();
                    outputs.is_none_or(|outputs| outputs.iter().flatten().any(test))
                };
                let of_type = self.types.get_mut(number);
                let Some(row) = of_type.and_then(|of_type| of_type.row.as_mut()) else {
                    return false;
                };
                let before = row.clone();
                row.has_masked |= has(is_masked);
                row.has_json |= has(|mark| mark.is_json());
                let is_new = *row != before;
                if is_new {
                    self.work_out_traits();
                }
                is_new
            }
            Defined::Columns { family, names } => {
                let outputs = seen.and_then(|seen| seen.outputs);
                let outputs = outputs.filter(|outputs| outputs.len() == names.len());
                let family = self.families.entry(*family).or_default();
                let mut is_new = false;
                for (at, name) in names.iter().enumerate() {
                    let marks = outputs.as_ref().and_then(|outputs| outputs.get(at));
                    let is_masked = marks.is_none_or(|marks| marks.iter().any(is_masked));
                    let has_part = marks
                        .into_iter()
                        .flatten()
                        .any(|mark| matches!(mark, Mark::Part(_)));
                    let is_computed = marks.is_none_or(|marks| marks.contains(&Mark::Guess));
                    if is_computed {
                        is_new |= family.computed.insert(name.clone());
                    }
                    if is_masked {
                        is_new |= family.masked.insert(name.clone());
                    } else if has_part {
                        is_new |= family.parts.insert(name.clone());
                    }
                }
                is_new
            }
        }
    }
}

/// Whether a column that shows this has to be masked itself.
fn is_masked(mark: &Mark) -> bool {
    matches!(mark, Mark::Plain(_) | Mark::Made(_) | Mark::Odd)
}

/// Gives everything its name. `columns` is how many the result has, as the server told us.
fn facts(seen: Seen, objects: &Objects, columns: usize) -> StatementFacts {
    let name = |source| objects.origin(source);
    let outputs = match &seen.outputs {
        Some(outputs) if outputs.len() == columns => {
            Outputs::Columns(outputs.iter().map(|marks| output(marks, name)).collect())
        }
        _ => Outputs::NotKnown,
    };
    let parameters = seen.parameters.iter();
    let parameters = parameters.map(|(number, used)| (*number, parameter(used, &seen, objects)));
    let fills = seen.fills.iter();
    let fills = fills.map(|((relation, column), marks)| {
        (objects.column_ref(*relation, *column), output(marks, name))
    });
    let class = match (seen.is_no_query, seen.writes) {
        (true, _) => StatementClass::Unknown,
        (false, true) => StatementClass::Write,
        (false, false) => StatementClass::Read,
    };
    let is_read = class == StatementClass::Read && seen.unknown.is_empty();
    let relations = seen.relations.iter();
    let uses = seen.uses.iter();
    StatementFacts {
        class,
        outputs,
        relations: relations
            .map(|number| objects.relation_ref(*number))
            .collect(),
        other_uses: uses
            .map(|source| MaskedUse {
                of: name(*source),
                // Whether it is only an equality with one value is not told apart yet.
                how: UsedFor::Other,
            })
            .collect(),
        fills: fills.collect(),
        parameters: parameters.collect(),
        // What triggers and foreign keys do is not looked at here, so of a write nobody can say it.
        undo: if is_read {
            Answer::Yes
        } else {
            Answer::CannotTell
        },
        side_effects: BTreeSet::new(),
        // The tree has the conditions of views in it, so this is read from the text.
        missing_where: Answer::CannotTell,
        unknown: seen.unknown,
    }
}

fn parameter(used: &Parameter, seen: &Seen, objects: &Objects) -> ParameterUse {
    let mut columns = BTreeSet::new();
    for (relation, column) in &used.compared_with {
        // `objects` can know a table from earlier, from which this statement reads nothing.
        if !seen.relations.contains(relation) || objects.is_masked(*relation, *column) {
            return ParameterUse::Other;
        }
        columns.insert(objects.column_ref(*relation, *column));
    }
    if used.is_used_otherwise || columns.is_empty() {
        return ParameterUse::Other;
    }
    ParameterUse::Compared(columns)
}
