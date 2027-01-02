use std::sync::Arc;

use tandem_connector_api::{Connector, PostgresConfig, Secret, SourceConfig, TlsMode};
use tandem_core::{
    Environment, PasswordState, Source, SourceId, SourceStore, StoreError, StoredSources, TabId,
};
use tandem_testkit::FakeConnector;
use tokio::runtime::Handle;
use tokio::sync::mpsc::unbounded_channel;

use super::{InUse, Seat};
use crate::Ids;
use crate::answers::channel;
use crate::catalog::Catalogs;
use crate::disk::Disk;
use crate::news::News;
use crate::passwords::{Passwords, Ticket};

struct NoStore;

impl SourceStore for NoStore {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        Err(StoreError::NotBuilt)
    }
    fn save_source(&self, _: &Source) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
    fn save_sources(&self, _: &StoredSources) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
    fn save_password(&self, _: SourceId, _: &SourceConfig, _: &Secret) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
    fn password(&self, _: SourceId, _: &SourceConfig) -> Result<Option<Secret>, StoreError> {
        Err(StoreError::NotBuilt)
    }
    fn remove_password(&self, _: SourceId) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
    fn remove_source(&self, _: SourceId) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
}

fn source() -> Source {
    Source {
        id: SourceId::new(1),
        name: "a server".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "localhost".into(),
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
    }
}

async fn connect(seat: &Arc<Seat>, ticket: &Ticket, fake: &FakeConnector) -> InUse {
    let connector: Arc<dyn Connector> = Arc::new(fake.clone());
    let taken = seat.take().await;
    let connected = taken.connect(seat.since(), ticket, &connector).await;
    connected.unwrap_or_else(|why| panic!("{why:?}"))
}

/// Otherwise it would go on with the old password, or as the old role. Nothing says which of two tasks comes first, and
/// no test from outside can make this one the first.
#[tokio::test]
async fn a_run_that_is_faster_than_whoever_closes_takes_no_old_connection() {
    let (reply, mut answers) = channel(Ids::unsaved());
    tokio::spawn(async move { while answers.next().await.is_some() {} });
    let (news, _) = News::new(reply.clone());
    let store = Arc::new(NoStore);
    let (disk, _) = Disk::new(store.clone(), reply);
    let catalogs = Catalogs::new(&Handle::current(), unbounded_channel().0);
    let mut passwords = Passwords::new(store, disk, news.clone(), catalogs);
    let ticket = passwords.ticket(Arc::new(source()), None);
    let fake = FakeConnector::new();

    let seat = Arc::new(Seat::new(TabId::new(1), news));
    connect(&seat, &ticket, &fake).await.leave();
    let close = seat.end();
    connect(&seat, &ticket, &fake).await.leave();
    assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
    close.await;
    assert_eq!(fake.open_sessions(), 1, "and that one stays");
    connect(&seat, &ticket, &fake).await.leave();
    assert_eq!(fake.connections(), 2);
}
