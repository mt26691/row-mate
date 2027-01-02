use std::collections::{BTreeSet, HashMap};
use std::mem::take;
use std::sync::Arc;

use tandem_connector_api::{
    Cached, CatalogScope, CatalogView, Known, Reading, Relation, Schema, SchemaList,
    StatementClass, Timestamp, TransactionStep,
};
use tandem_core::{
    DatabaseCause, DatabaseError, RunEnd, RunError, SharedSource, Source, SourceConfig, SourceId,
    TabId,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use super::AfterRun;
use super::reader::Order;
use crate::effects::Work;
use crate::passwords::NotConnected;

/// What is known, and what is wanted. Every change takes a moment only, and is complete.
pub(super) struct State {
    entries: HashMap<SourceId, Entry>,
    /// Tabs in which somebody has begun a transaction. What it changes can be seen by others when it ends.
    transactions: HashMap<TabId, Transaction>,
    /// Where the sources lead that were changed or removed since the start, and `None` for one that is gone. Whoever
    /// still has an older one in his hands must not bring us back to its server.
    leads_to: HashMap<SourceId, Option<SourceConfig>>,
    changed: BTreeSet<SourceId>,
    /// Tells the entries of one source apart.
    last_number: u64,
    work: UnboundedSender<Work>,
    closed: bool,
}

/// What one source leads to.
struct Entry {
    number: u64,
    /// As it was when somebody wanted something the last time.
    source: Arc<Source>,
    view: Arc<CatalogView>,
    /// What is being read, or waits for it. The view says so too.
    jobs: HashMap<CatalogScope, Job>,
    /// Statements that named something that is not there. The next list of schemas tells where to look.
    not_found: Vec<NotFound>,
    /// Its reader ends when this is gone.
    orders: Option<UnboundedSender<Order>>,
    /// For the reader, which begins with the first wish.
    waiting: Option<UnboundedReceiver<Order>>,
}

#[derive(Default)]
struct Job {
    at_work: bool,
    /// Something has changed since it began, so what it finds can be old already.
    again: bool,
}

struct Transaction {
    source: SourceId,
    has_changed: bool,
}

pub(super) struct NotFound {
    pub statement: String,
    pub at: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    /// Somebody wants to see it, however old it is.
    Opened,
    /// Somebody wants it new.
    Asked,
    /// What is read up to this moment can be wrong.
    Changed,
}

/// On its way to the reader, through the same hands as the effects. So it comes after the password and the address that
/// the human gave before.
pub(crate) struct Wish {
    pub source: Arc<Source>,
    pub scope: CatalogScope,
    pub to: UnboundedSender<Order>,
    /// If there is no reader yet.
    pub reader: Option<(Of, UnboundedReceiver<Order>)>,
}

/// The entry that a reader works for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Of {
    pub source: SourceId,
    number: u64,
}

/// What a reader needs to know when it begins.
pub(super) struct Started {
    pub before: Arc<CatalogView>,
    pub not_found: Vec<NotFound>,
}

/// What came of reading one scope.
pub(super) enum Content {
    Schemas {
        list: SchemaList,
        /// Somebody did not find something in these.
        suspects: Vec<String>,
    },
    Schema(Arc<Schema>),
    Relation(Arc<Relation>),
}

/// What is going on with a scope, whatever it contains.
enum Now {
    Idle,
    UnderWay,
    Failed(RunError),
}

impl<T> From<Now> for Reading<T> {
    fn from(now: Now) -> Self {
        match now {
            Now::Idle => Self::Idle,
            Now::UnderWay => Self::UnderWay { so_far: None },
            Now::Failed(error) => Self::Failed(error),
        }
    }
}

impl State {
    pub fn new(work: UnboundedSender<Work>) -> Self {
        Self {
            entries: HashMap::new(),
            transactions: HashMap::new(),
            leads_to: HashMap::new(),
            changed: BTreeSet::new(),
            last_number: 0,
            work,
            closed: false,
        }
    }

    pub fn view(&self, source: &Source) -> Arc<CatalogView> {
        let entry = self.entries.get(&source.id);
        let entry = entry.filter(|entry| entry.source.config.is_same_place(&source.config));
        entry.map(|entry| entry.view.clone()).unwrap_or_default()
    }

    /// The same for an agent, and empty too if the human has changed the address since.
    pub fn view_for_agent(&self, source: &SharedSource) -> Arc<CatalogView> {
        let entry = self.entries.get(&source.id());
        let entry = entry.filter(|entry| source.leads_to(&entry.source.config));
        entry.map(|entry| entry.view.clone()).unwrap_or_default()
    }

    /// What has changed since the last time, and whether this is the end.
    pub fn take_changed(&mut self) -> (BTreeSet<SourceId>, bool) {
        (take(&mut self.changed), self.closed)
    }

    pub fn want(&mut self, source: &Arc<Source>, scope: &CatalogScope, why: Why) {
        if let Some(mut entry) = self.entry(source) {
            entry.want(scope, why);
        }
    }

    pub fn want_all(&mut self, source: &Arc<Source>) {
        if let Some(mut entry) = self.entry(source) {
            entry.want(&CatalogScope::Schemas, Why::Asked);
            entry.want_contents(Why::Asked);
        }
    }

    /// Returns what nobody needs any more. To free it takes a while.
    pub fn source_is(&mut self, source: &Arc<Source>) -> Option<Arc<CatalogView>> {
        let config = Some(source.config.clone());
        self.leads_to.insert(source.id, config);
        self.adopt(source)
    }

    pub fn forget(&mut self, source: SourceId) -> Option<Arc<CatalogView>> {
        self.leads_to.insert(source, None);
        self.drop_entry(source)
    }

    pub fn hang_up(&mut self, source: SourceId) {
        let entry = self.entries.get(&source);
        if let Some(orders) = entry.and_then(|entry| entry.orders.as_ref()) {
            // Without a reader there is no connection either.
            let _ = orders.send(Order::HangUp);
        }
    }

    fn adopt(&mut self, source: &Arc<Source>) -> Option<Arc<CatalogView>> {
        let entry = self.entries.get_mut(&source.id)?;
        if entry.source.config.is_same_place(&source.config) {
            entry.source = source.clone();
            return None;
        }
        self.drop_entry(source.id)
    }

    fn drop_entry(&mut self, source: SourceId) -> Option<Arc<CatalogView>> {
        self.transactions.retain(|_, one| one.source != source);
        let entry = self.entries.remove(&source)?;
        self.changed.insert(source);
        Some(entry.view)
    }

    /// What is known stays, for a window that is painted once more.
    pub fn close(&mut self) {
        self.closed = true;
        for entry in self.entries.values_mut() {
            entry.orders = None;
        }
    }

    pub fn after_run(&mut self, run: &AfterRun<'_>) {
        let has_changed = self.has_changed(run);
        let fits = |entry: &Entry| entry.source.config.is_same_place(&run.source.config);
        // Something that nobody has read cannot be old, and it is the human who decides when we connect.
        let Some(mut entry) = self.existing(run.source.id, fits) else {
            return;
        };
        if has_changed {
            entry.want(&CatalogScope::Schemas, Why::Changed);
            entry.want_contents(Why::Changed);
        }
        if let RunEnd::Failed(RunError::Database(error)) = run.end
            && does_not_exist(error)
        {
            entry.entry.not_found.push(NotFound {
                statement: run.run.text.slice(run.place).to_string(),
                at: error.position,
            });
            entry.want(&CatalogScope::Schemas, Why::Changed);
        }
    }

    /// Whether others can see now what somebody changed about the tables in this source.
    fn has_changed(&mut self, run: &AfterRun<'_>) -> bool {
        let happened = matches!(run.end, RunEnd::Succeeded(_));
        // The server may have done it, and our session is gone.
        let unknown = matches!(
            run.end,
            RunEnd::Abandoned(_) | RunEnd::Failed(RunError::ConnectionLost | RunError::Broken)
        );
        let transaction = self.transactions.get_mut(&run.run.tab);
        let open = transaction.filter(|open| open.source == run.source.id);
        let changed = match run.class {
            StatementClass::Transaction(TransactionStep::Begin) if happened => {
                let begun = Transaction {
                    source: run.source.id,
                    has_changed: false,
                };
                self.transactions.insert(run.run.tab, begun);
                return false;
            }
            StatementClass::Transaction(TransactionStep::Commit) => {
                open.is_some_and(|open| open.has_changed) && (happened || unknown)
            }
            StatementClass::Transaction(TransactionStep::RollBack) => false,
            StatementClass::Ddl => match open {
                Some(open) => {
                    open.has_changed |= happened;
                    false
                }
                None => happened || unknown,
            },
            _ => false,
        };
        let is_over = matches!(
            run.class,
            StatementClass::Transaction(TransactionStep::Commit | TransactionStep::RollBack)
        );
        if is_over || unknown {
            self.transactions.remove(&run.run.tab);
        }
        changed
    }

    /// A new one is empty. `None` if the source leads somewhere else by now.
    fn entry(&mut self, source: &Arc<Source>) -> Option<Open<'_>> {
        let now = self.leads_to.get(&source.id);
        let leads_there = |now: &Option<SourceConfig>| {
            let now = now.as_ref();
            now.is_some_and(|now| now.is_same_place(&source.config))
        };
        if now.is_some_and(|now| !leads_there(now)) {
            return None;
        }
        self.adopt(source);
        let entry = self.entries.entry(source.id).or_insert_with(|| {
            self.last_number += 1;
            Entry::new(self.last_number, source.clone())
        });
        Some(Open {
            entry,
            work: &self.work,
            changed: &mut self.changed,
            closed: self.closed,
        })
    }

    /// The one that a reader works for. `None` if it has gone since.
    fn of(&mut self, of: Of) -> Option<Open<'_>> {
        self.existing(of.source, |entry| entry.number == of.number)
    }

    fn existing(&mut self, of: SourceId, fits: impl Fn(&Entry) -> bool) -> Option<Open<'_>> {
        let entry = self.entries.get_mut(&of);
        Some(Open {
            entry: entry.filter(|entry| fits(entry))?,
            work: &self.work,
            changed: &mut self.changed,
            closed: self.closed,
        })
    }

    /// From here on a change is too late for this reading.
    pub fn start(&mut self, of: Of, scope: &CatalogScope) -> Option<Started> {
        let entry = self.of(of)?.entry;
        entry.jobs.get_mut(scope)?.at_work = true;
        let not_found = match scope {
            CatalogScope::Schemas => take(&mut entry.not_found),
            CatalogScope::Schema(_) | CatalogScope::Relation { .. } => Vec::new(),
        };
        Some(Started {
            before: entry.view.clone(),
            not_found,
        })
    }

    /// Worth showing only as long as nothing is known.
    pub fn arrived(&mut self, of: Of, schema: &str, so_far: Option<Arc<Schema>>) {
        if let Some(mut entry) = self.of(of) {
            let cached = entry
                .change()
                .contents
                .entry(schema.to_owned())
                .or_default();
            cached.reading = Reading::UnderWay { so_far };
        }
    }

    pub fn finish(
        &mut self,
        of: Of,
        scope: &CatalogScope,
        end: Result<Content, NotConnected>,
        at: Timestamp,
    ) {
        let Some(mut entry) = self.of(of) else {
            return;
        };
        let again = entry.entry.jobs.remove(scope).is_some_and(|job| job.again);
        match end {
            Ok(Content::Schemas { list, suspects }) => {
                entry.learn_schemas(list, at);
                for name in suspects {
                    entry.want(&CatalogScope::Schema(name), Why::Changed);
                }
            }
            Ok(Content::Schema(schema)) => entry.learn_schema(schema, at),
            Ok(Content::Relation(relation)) => entry.learn_relation(scope, relation, at),
            Err(NotConnected::Failed(error)) => entry.failed(scope, error),
            // Somebody did not want to connect, so nobody does it for a change that came meanwhile.
            Err(NotConnected::Ended(_)) => return entry.now(scope, Now::Idle),
        }
        if again {
            entry.want(scope, Why::Changed);
        }
    }
}

impl Entry {
    fn new(number: u64, source: Arc<Source>) -> Self {
        let (orders, waiting) = mpsc::unbounded_channel();
        Self {
            number,
            source,
            view: Arc::default(),
            jobs: HashMap::new(),
            not_found: Vec::new(),
            orders: Some(orders),
            waiting: Some(waiting),
        }
    }

    fn was_never_asked_for(&self, scope: &CatalogScope) -> bool {
        fn is_untouched<T>(cached: Option<&Cached<T>>) -> bool {
            cached.is_none_or(|cached| {
                cached.known.is_none() && matches!(cached.reading, Reading::Idle)
            })
        }
        match scope {
            CatalogScope::Schemas => is_untouched(Some(&self.view.schemas)),
            CatalogScope::Schema(name) => is_untouched(self.view.contents.get(name)),
            CatalogScope::Relation { schema, name } => {
                is_untouched(self.view.relation(schema, name))
            }
        }
    }
}

/// Whether somebody has opened this. After a change that is not what nobody could read before.
fn is_opened<T>(cached: &Cached<T>, why: Why) -> bool {
    cached.known.is_some()
        || why == Why::Asked
        || matches!(cached.reading, Reading::UnderWay { .. })
}

/// An entry while it changes, with what that takes.
struct Open<'a> {
    entry: &'a mut Entry,
    work: &'a UnboundedSender<Work>,
    changed: &'a mut BTreeSet<SourceId>,
    closed: bool,
}

impl Open<'_> {
    fn change(&mut self) -> &mut CatalogView {
        self.changed.insert(self.entry.source.id);
        Arc::make_mut(&mut self.entry.view)
    }

    /// Where a schema leaves out the columns, those that were read one by one are as old as it is. So they come after it.
    fn want(&mut self, scope: &CatalogScope, why: Why) {
        self.want_only(scope, why);
        let CatalogScope::Schema(schema) = scope else {
            return;
        };
        if why == Why::Opened {
            return;
        }
        let read = self.entry.view.relations.get(schema).into_iter().flatten();
        let opened = read.filter(|(_, one)| is_opened(one, why));
        let opened: Vec<_> = opened.map(|(name, _)| name.clone()).collect();
        for name in opened {
            let schema = schema.clone();
            self.want_only(&CatalogScope::Relation { schema, name }, why);
        }
    }

    fn want_only(&mut self, scope: &CatalogScope, why: Why) {
        if let Some(job) = self.entry.jobs.get_mut(scope) {
            job.again |= job.at_work && why == Why::Changed;
            return;
        }
        if self.closed || (why == Why::Opened && !self.entry.was_never_asked_for(scope)) {
            return;
        }
        let Some(to) = self.entry.orders.clone() else {
            return;
        };
        self.entry.jobs.insert(scope.clone(), Job::default());
        self.now(scope, Now::UnderWay);
        let (source, number) = (self.entry.source.id, self.entry.number);
        let waiting = self.entry.waiting.take();
        // Nobody listens only when the program ends.
        let _ = self.work.send(Work::Read(Wish {
            source: self.entry.source.clone(),
            scope: scope.clone(),
            to,
            reader: waiting.map(|waiting| (Of { source, number }, waiting)),
        }));
    }

    /// Everything that somebody has opened.
    ///
    /// The schemas of the server come last: they are large, and only another version of the server changes them.
    fn want_contents(&mut self, why: Why) {
        let contents = self.entry.view.contents.iter();
        let wanted = contents.filter(|(_, one)| is_opened(one, why));
        let mut names: Vec<_> = wanted.map(|(name, _)| name.clone()).collect();
        let known = self.entry.view.schemas.known.as_ref();
        let schemas = known.map_or(&[][..], |known| &known.content.schemas);
        names.sort_by_key(|name| schemas.iter().any(|one| one.is_system && one.name == *name));
        for name in names {
            self.want(&CatalogScope::Schema(name), why);
        }
    }

    fn learn_schemas(&mut self, list: SchemaList, at: Timestamp) {
        let names: BTreeSet<_> = list.schemas.iter().map(|one| one.name.as_str()).collect();
        let wanted = |name: &String| {
            let scope = CatalogScope::Schema(name.clone());
            self.entry.jobs.contains_key(&scope)
        };
        let contents = self.entry.view.contents.keys();
        let gone: Vec<_> = contents
            .filter(|name| !names.contains(name.as_str()) && !wanted(name))
            .cloned()
            .collect();
        let relations = self.entry.view.relations.keys();
        let without: Vec<_> = relations
            .filter(|schema| !names.contains(schema.as_str()))
            .cloned()
            .collect();
        for schema in without {
            self.keep_relations(&schema, |_| false);
        }
        let view = self.change();
        for name in gone {
            view.contents.remove(&name);
        }
        view.schemas.known = Some(Known {
            content: Arc::new(list),
            at,
        });
        view.schemas.reading = Reading::Idle;
    }

    fn learn_schema(&mut self, schema: Arc<Schema>, at: Timestamp) {
        self.keep_relations(&schema.name, |name| has_relation(&schema, name));
        let name = schema.name.clone();
        let cached = self.change().contents.entry(name).or_default();
        *cached = Cached {
            known: Some(Known {
                content: schema,
                at,
            }),
            reading: Reading::Idle,
        };
    }

    fn learn_relation(&mut self, scope: &CatalogScope, relation: Arc<Relation>, at: Timestamp) {
        if let CatalogScope::Relation { schema, name } = scope {
            *relation_of(self.change(), schema, name) = Cached {
                known: Some(Known {
                    content: relation,
                    at,
                }),
                reading: Reading::Idle,
            };
        }
    }

    /// Of those that were read one by one in this schema. One that is still to be read stays until that is over.
    fn keep_relations(&mut self, schema: &str, is_there: impl Fn(&str) -> bool) {
        let read = self.entry.view.relations.get(schema).into_iter().flatten();
        let names: Vec<_> = read.map(|(name, _)| name.clone()).collect();
        for name in names.into_iter().filter(|name| !is_there(name)) {
            let schema = schema.to_owned();
            let scope = CatalogScope::Relation { schema, name };
            if !self.entry.jobs.contains_key(&scope) {
                self.forget_relation(&scope);
            }
        }
    }

    fn forget_relation(&mut self, scope: &CatalogScope) {
        let CatalogScope::Relation { schema, name } = scope else {
            return;
        };
        let relations = &mut self.change().relations;
        if let Some(read) = relations.get_mut(schema) {
            read.remove(name);
            if read.is_empty() {
                relations.remove(schema);
            }
        }
    }

    /// What is known stays.
    fn now(&mut self, scope: &CatalogScope, now: Now) {
        let view = self.change();
        match scope {
            CatalogScope::Schemas => view.schemas.reading = now.into(),
            CatalogScope::Schema(name) => {
                view.contents.entry(name.clone()).or_default().reading = now.into();
            }
            CatalogScope::Relation { schema, name } => {
                relation_of(view, schema, name).reading = now.into();
            }
        }
    }

    fn failed(&mut self, scope: &CatalogScope, error: RunError) {
        let is_gone = matches!(&error, RunError::Database(error) if does_not_exist(error));
        let view = &self.entry.view;
        let is_listed = match scope {
            CatalogScope::Schemas => true,
            CatalogScope::Schema(name) => view.schemas.known.as_ref().is_none_or(|list| {
                let schemas = &list.content.schemas;
                schemas.binary_search_by(|one| one.name.cmp(name)).is_ok()
            }),
            CatalogScope::Relation { schema, name } => {
                let known = view.contents.get(schema).and_then(|one| one.known.as_ref());
                known.is_none_or(|known| has_relation(&known.content, name))
            }
        };
        match scope {
            CatalogScope::Schema(name) if is_gone && !is_listed => {
                self.change().contents.remove(name);
                return;
            }
            CatalogScope::Relation { .. } if is_gone && !is_listed => {
                return self.forget_relation(scope);
            }
            _ => self.now(scope, Now::Failed(error)),
        }
        if is_gone && matches!(scope, CatalogScope::Schema(_)) {
            // The list does not know yet. This reads no schema again, so it does not go round in a circle. For a table
            // it would: with its schema come the tables that were read one by one.
            self.want(&CatalogScope::Schemas, Why::Changed);
        }
    }
}

fn relation_of<'a>(
    view: &'a mut CatalogView,
    schema: &str,
    name: &str,
) -> &'a mut Cached<Relation> {
    let read = view.relations.entry(schema.to_owned()).or_default();
    read.entry(name.to_owned()).or_default()
}

fn has_relation(schema: &Schema, name: &str) -> bool {
    let relations = &schema.relations;
    relations
        .binary_search_by(|one| one.relation.name.as_str().cmp(name))
        .is_ok()
}

fn does_not_exist(error: &DatabaseError) -> bool {
    error.cause == Some(DatabaseCause::DoesNotExist)
}

#[cfg(test)]
mod tests {
    use tandem_core::{
        CancelReason, Environment, PasswordState, PostgresConfig, SourceConfig, TlsMode,
    };

    use super::*;

    fn source(host: &str) -> Arc<Source> {
        Arc::new(Source {
            id: SourceId::new(1),
            name: "shop".into(),
            environment: Environment::Local,
            config: SourceConfig::Postgres(PostgresConfig {
                host: host.into(),
                port: 5432,
                database: "test".into(),
                role: "tester".into(),
                schema: None,
                tls: TlsMode::Off,
                authority: None,
                instance: None,
            }),
            password: PasswordState::NotGiven,
            group: None,
        })
    }

    /// Its reader is told to stop, but on another thread it can be one step further already.
    #[test]
    fn a_reader_of_the_old_host_changes_nothing() {
        let (to_us, mut work) = mpsc::unbounded_channel();
        let mut state = State::new(to_us);
        let public = CatalogScope::Schema("public".into());
        let mut want = |state: &mut State, source: &Arc<Source>| {
            state.want(source, &public, Why::Opened);
            let Ok(Work::Read(wish)) = work.try_recv() else {
                panic!("nothing was ordered");
            };
            wish.reader.unwrap().0
        };
        let (old, new) = (source("localhost"), source("db.example.com"));
        let of_old = want(&mut state, &old);
        assert!(state.start(of_old, &public).is_some());
        let of_new = want(&mut state, &new);
        let before = state.view(&new);

        let read = || Arc::new(Schema::new("public"));
        state.arrived(of_old, "public", Some(read()));
        let end = Ok(Content::Schema(read()));
        state.finish(of_old, &public, end, Timestamp::from_micros(1));
        assert!(state.start(of_old, &public).is_none());
        assert_eq!(state.view(&new), before);
        assert_eq!(*state.view(&old), CatalogView::default());

        assert!(state.start(of_new, &public).is_some());
        let end = Ok(Content::Schema(read()));
        state.finish(of_new, &public, end, Timestamp::from_micros(2));
        assert!(state.view(&new).contents["public"].known.is_some());
    }

    /// A statement in another tab can change something while the human is asked for the password.
    #[test]
    fn nobody_is_asked_again_for_a_change_after_he_did_not_want_to_connect() {
        let (to_us, mut work) = mpsc::unbounded_channel();
        let mut state = State::new(to_us);
        let shop = source("localhost");
        for scope in [CatalogScope::Schemas, CatalogScope::Schema("public".into())] {
            state.want(&shop, &scope, Why::Opened);
            let Ok(Work::Read(wish)) = work.try_recv() else {
                panic!("nothing was ordered");
            };
            let of = Of {
                source: wish.source.id,
                number: 1,
            };
            assert!(state.start(of, &scope).is_some());
            let mut entry = state.entry(&shop).unwrap();
            entry.want(&scope, Why::Changed);
            let end = Err(NotConnected::Ended(CancelReason::NoPassword));
            state.finish(of, &scope, end, Timestamp::from_micros(1));
            assert!(work.try_recv().is_err(), "{scope:?}");
            assert!(state.entries[&shop.id].was_never_asked_for(&scope));
        }
    }
}
