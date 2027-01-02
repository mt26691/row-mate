use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tandem_connector_api::{
    CatalogPart, CatalogScope, CatalogSink, Connector, Relation, Schema, SchemaList, Timestamp,
};
use tandem_core::RunError;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, sleep, timeout};

use super::state::{Content, Of, Started};
use super::{Catalogs, names};
use crate::Pending;
use crate::guard::{Broke, guard};
use crate::passwords::{NotConnected, Ticket};
use crate::run::cancel_patience;
use crate::runtime::no_answer;
use crate::sessions::Link;

/// Nobody waits longer than this for the next piece. Connectors ask in a way that waits for no lock, so this is a server
/// that has gone, or one that can do nothing at all.
const PATIENCE: Duration = Duration::from_secs(60);

/// A session that nobody used for this long is closed (ADR 6).
const IDLE: Duration = Duration::from_secs(600);

pub(crate) enum Order {
    Read {
        ticket: Ticket,
        scope: CatalogScope,
    },
    /// The connection that is open now is not wanted any more.
    HangUp,
}

/// Reads for one source, one thing after the other, in a session of its own.
pub(crate) struct Reader {
    pub of: Of,
    pub catalogs: Catalogs,
    pub connector: Arc<dyn Connector>,
}

impl Reader {
    /// Ends when nobody can order anything any more, also in the middle of something: then the source is gone, or it is
    /// another one now.
    pub async fn work(self, mut orders: UnboundedReceiver<Order>) {
        let (mut waiting, mut link) = (VecDeque::new(), None);
        loop {
            while let Ok(order) = orders.try_recv() {
                keep(order, &mut waiting);
            }
            let order = match waiting.pop_front() {
                Some(order) => order,
                None => match timeout(IDLE, orders.recv()).await {
                    Ok(Some(order)) => order,
                    Ok(None) => return,
                    Err(_) => {
                        link = None;
                        continue;
                    }
                },
            };
            let Order::Read { ticket, scope } = order else {
                link = None;
                continue;
            };
            tokio::select! {
                biased;
                // First, so that nothing is sent to a server that the human has just left.
                () = until_the_end(&mut orders, &mut waiting) => return,
                () = self.read(&ticket, &scope, &mut link) => {}
            }
        }
    }

    async fn read(&self, ticket: &Ticket, scope: &CatalogScope, link: &mut Option<Link>) {
        let Some(started) = self.catalogs.look(|state| state.start(self.of, scope)) else {
            return;
        };
        let clock = Instant::now();
        let (read, at) = self.ask_twice(ticket, scope, &started, link).await;
        let source = self.of.source;
        match &read {
            Ok(read) => {
                let (things, took) = (read.count(), clock.elapsed());
                tracing::info!(%source, things, ?took, "read a part of the catalog");
            }
            Err(NotConnected::Failed(error)) => {
                tracing::warn!(%source, ?error, "could not read the catalog");
            }
            Err(NotConnected::Ended(reason)) => {
                tracing::info!(%source, ?reason, "did not connect for the catalog");
            }
        }
        let end = read.map(|read| read.compare(&started));
        self.catalogs
            .change(|state| state.finish(self.of, scope, end, at));
        self.catalogs.let_go(Some(started.before));
    }

    /// A session can have died long ago, and nobody would know before the next question.
    async fn ask_twice(
        &self,
        ticket: &Ticket,
        scope: &CatalogScope,
        started: &Started,
        link: &mut Option<Link>,
    ) -> (Result<Read, NotConnected>, Timestamp) {
        loop {
            let is_new = link.is_none();
            let open = match link.take() {
                Some(open) => Ok(open),
                None => Link::open(ticket, &self.connector).await,
            };
            // What it shows is from this moment or later.
            let at = SystemTime::now().into();
            let open = match open {
                Ok(open) => open,
                Err(why) => return (Err(why), at),
            };
            let end = self.ask(&open, scope, started).await;
            match &end {
                Ok(_) | Err(RunError::Database(_)) => *link = Some(open),
                Err(RunError::ConnectionLost) if !is_new => {
                    drop(open);
                    self.show(scope, started, || None);
                    continue;
                }
                // Only this session is in a state that nobody knows.
                Err(_) => {}
            }
            return (end.map_err(NotConnected::Failed), at);
        }
    }

    async fn ask(
        &self,
        link: &Link,
        scope: &CatalogScope,
        started: &Started,
    ) -> Result<Read, RunError> {
        let (to_us, mut parts) = mpsc::unbounded_channel();
        let work = {
            let (link, scope) = (link.clone(), scope.clone());
            async move { link.catalog(&scope, &mut Parts(to_us)).await }
        };
        // In a task of its own, for a connector that keeps its thread.
        let mut work = Pending::start(&Handle::current(), || Err(Broke), guard(work));
        let mut building = Building::new(scope);
        let end = loop {
            tokio::select! {
                biased;
                Some(part) = parts.recv() => {
                    building.add(part);
                    while let Ok(part) = parts.try_recv() {
                        building.add(part);
                    }
                    self.show(scope, started, || building.so_far());
                }
                end = &mut work => break end,
                () = sleep(PATIENCE) => {
                    tracing::warn!(source = %self.of.source, "a server did not answer a question about its catalog");
                    // So that it does not go on with something that nobody waits for.
                    let patience = cancel_patience(&*self.connector);
                    let _ = timeout(patience, guard(link.cancel())).await;
                    return Err(no_answer("No answer within a minute.").into());
                }
            }
        };
        while let Ok(part) = parts.try_recv() {
            building.add(part);
        }
        match end {
            Ok(Ok(())) => building.finish().ok_or(RunError::Broken),
            Ok(Err(error @ (RunError::Database(_) | RunError::ConnectionLost))) => Err(error),
            // A session may return nothing else.
            Ok(Err(_)) | Err(Broke) => Err(RunError::Broken),
        }
    }

    fn show(
        &self,
        scope: &CatalogScope,
        started: &Started,
        so_far: impl FnOnce() -> Option<Arc<Schema>>,
    ) {
        if let CatalogScope::Schema(name) = scope
            && started.known(name).is_none()
        {
            let so_far = so_far();
            self.catalogs
                .change(|state| state.arrived(self.of, name, so_far));
        }
    }
}

/// Keeps what is ordered in the meantime.
async fn until_the_end(orders: &mut UnboundedReceiver<Order>, waiting: &mut VecDeque<Order>) {
    while let Some(order) = orders.recv().await {
        keep(order, waiting);
    }
}

/// To hang up comes first, so that everything that still waits gets a new connection.
fn keep(order: Order, waiting: &mut VecDeque<Order>) {
    match order {
        Order::Read { .. } => waiting.push_back(order),
        Order::HangUp => waiting.push_front(order),
    }
}

impl Started {
    fn known(&self, schema: &str) -> Option<&Arc<Schema>> {
        let cached = self.before.contents.get(schema)?;
        cached.known.as_ref().map(|known| &known.content)
    }
}

struct Parts(UnboundedSender<CatalogPart>);

impl CatalogSink for Parts {
    fn take(&mut self, part: CatalogPart) {
        // Nobody listens once the reading was given up.
        let _ = self.0.send(part);
    }
}

enum Read {
    Schemas(SchemaList),
    Schema(Schema),
    Relation(Box<Relation>),
}

impl Read {
    fn count(&self) -> usize {
        match self {
            Self::Schemas(list) => list.schemas.len(),
            Self::Schema(schema) => {
                let functions = schema.functions.as_ref().map_or(0, Vec::len);
                schema.relations.len() + functions + schema.types.as_ref().map_or(0, Vec::len)
            }
            Self::Relation(relation) => relation.known_columns().len(),
        }
    }

    /// Takes time for thousands of tables, so nobody may wait for it.
    fn compare(self, started: &Started) -> Content {
        match self {
            Self::Schemas(list) => {
                let suspects = started.not_found.iter();
                let suspects =
                    suspects.flat_map(|one| names::schemas_of(&one.statement, one.at, &list));
                Content::Schemas {
                    suspects: suspects.collect(),
                    list,
                }
            }
            Self::Schema(schema) => Content::Schema(match started.known(&schema.name) {
                Some(before) => share(before, schema),
                None => Arc::new(schema),
            }),
            Self::Relation(relation) => {
                let schema = relation.relation.schema.as_deref().unwrap_or_default();
                let before = started.before.relation(schema, &relation.relation.name);
                let before = before.and_then(|cached| cached.known.as_ref());
                let same = before.filter(|known| *known.content == *relation);
                Content::Relation(match same {
                    Some(same) => same.content.clone(),
                    None => Arc::from(relation),
                })
            }
        }
    }
}

/// Whoever draws or searches the new one can see at once what is the same.
fn share(before: &Arc<Schema>, mut now: Schema) -> Arc<Schema> {
    for one in &mut now.relations {
        if let Ok(at) = before
            .relations
            .binary_search_by(|old| old.relation.name.cmp(&one.relation.name))
            && before.relations[at] == *one
        {
            *one = before.relations[at].clone();
        }
    }
    if **before == now {
        before.clone()
    } else {
        Arc::new(now)
    }
}

/// Puts the parts together, and does not believe a connector that sends something else than it was asked for.
enum Building {
    Schemas(Option<SchemaList>),
    Schema {
        schema: Schema,
        has_functions: bool,
        has_types: bool,
    },
    /// The schema and the name of the one that is wanted.
    Relation([String; 2], Option<Box<Relation>>),
    Nonsense,
}

impl Building {
    fn new(scope: &CatalogScope) -> Self {
        match scope {
            CatalogScope::Schemas => Self::Schemas(None),
            CatalogScope::Schema(name) => Self::Schema {
                schema: Schema::new(name.as_str()),
                has_functions: false,
                has_types: false,
            },
            CatalogScope::Relation { schema, name } => {
                Self::Relation([schema.clone(), name.clone()], None)
            }
        }
    }

    fn add(&mut self, part: CatalogPart) {
        match (&mut *self, part) {
            (Self::Schemas(list @ None), CatalogPart::Schemas(all)) => *list = Some(all),
            (Self::Schema { schema, .. }, CatalogPart::Relations(more)) => {
                schema.relations.extend(more.into_iter().map(Arc::new));
            }
            (
                Self::Schema {
                    schema,
                    has_functions: has @ false,
                    ..
                },
                CatalogPart::Functions(all),
            ) => (schema.functions, *has) = (all, true),
            (
                Self::Schema {
                    schema,
                    has_types: has @ false,
                    ..
                },
                CatalogPart::Types(all),
            ) => (schema.types, *has) = (all, true),
            (Self::Relation([schema, name], found @ None), CatalogPart::Relations(all)) => {
                let mut all = all.into_iter();
                match (all.next(), all.next()) {
                    (Some(one), None)
                        if one.relation.schema.as_ref() == Some(schema)
                            && one.relation.name == *name
                            && one.columns.is_some() =>
                    {
                        *found = Some(Box::new(one));
                    }
                    _ => *self = Self::Nonsense,
                }
            }
            _ => *self = Self::Nonsense,
        }
    }

    fn so_far(&self) -> Option<Arc<Schema>> {
        match self {
            Self::Schema { schema, .. } => Some(Arc::new(schema.clone())),
            Self::Schemas(_) | Self::Relation(..) | Self::Nonsense => None,
        }
    }

    /// `None` if something never came.
    fn finish(self) -> Option<Read> {
        match self {
            Self::Schemas(list) => list.map(Read::Schemas),
            Self::Schema {
                schema,
                has_functions: true,
                has_types: true,
            } => Some(Read::Schema(schema)),
            Self::Relation(_, found) => found.map(Read::Relation),
            Self::Schema { .. } | Self::Nonsense => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use tandem_testkit::schema_list;

    use super::*;

    #[test]
    fn a_part_that_comes_twice_or_never_is_not_believed() {
        let functions = || CatalogPart::Functions(Ok(Vec::new()));
        let types = || CatalogPart::Types(Ok(Vec::new()));
        let list = || CatalogPart::Schemas(schema_list(&[]));
        let public = CatalogScope::Schema("public".into());
        for (scope, parts, is_whole) in [
            (&public, vec![functions(), types()], true),
            (&public, vec![types(), functions()], true),
            (&public, vec![functions(), functions(), types()], false),
            (&public, vec![functions(), types(), types()], false),
            (&public, vec![functions()], false),
            (&public, vec![types()], false),
            (&public, vec![functions(), types(), list()], false),
            (&CatalogScope::Schemas, vec![list()], true),
            (&CatalogScope::Schemas, vec![list(), list()], false),
            (&CatalogScope::Schemas, vec![list(), types()], false),
            (&CatalogScope::Schemas, vec![], false),
        ] {
            let sent = format!("{parts:?}");
            let mut building = Building::new(scope);
            for part in parts {
                building.add(part);
            }
            assert_eq!(building.finish().is_some(), is_whole, "{sent}");
        }
    }
}
