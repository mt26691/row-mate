use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, ConnectError, Connector, FoundSources, Language, Secret, Session,
    SourceConfig, SourceDraft, SourceReport,
};
use tandem_testkit::FakeConnector;

/// A fake connector that remembers who came to which server, and with which password. Each server wants what the test
/// says, and one that the test does not name wants nothing.
#[derive(Clone, Default)]
pub struct Door {
    pub fake: FakeConnector,
    came: Arc<Mutex<Vec<Came>>>,
    wanted: Arc<Mutex<BTreeMap<String, String>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Came {
    pub host: String,
    pub role: String,
    pub password: Option<String>,
}

impl Door {
    pub fn demand(&self, host: &str, password: &str) {
        let (host, password) = (host.to_owned(), password.to_owned());
        self.wanted.lock().unwrap().insert(host, password);
    }

    /// In the order in which they came, also those that were refused.
    pub fn came(&self) -> Vec<Came> {
        self.came.lock().unwrap().clone()
    }

    /// The passwords that arrived at this host.
    pub fn passwords(&self, host: &str) -> Vec<Option<String>> {
        let came = self.came().into_iter().filter(|came| came.host == host);
        came.map(|came| came.password).collect()
    }

    /// Notes it, and then the fake behaves as this server would.
    fn open(&self, to: &SourceConfig, password: Option<&Secret>) -> Option<Secret> {
        let SourceConfig::Postgres(to) = to else {
            panic!("not PostgreSQL")
        };
        let password = password.map(|password| password.expose().to_owned());
        self.came.lock().unwrap().push(Came {
            host: to.host.clone(),
            role: to.role.clone(),
            password: password.clone(),
        });
        let wanted = self.wanted.lock().unwrap().get(&to.host).cloned();
        let fits = wanted.is_none() || wanted == password;
        // The fake knows one password for all servers.
        fits.then(|| Secret::new("yes"))
    }
}

#[async_trait]
impl Connector for Door {
    fn capabilities(&self) -> Capabilities {
        self.fake.capabilities()
    }

    fn language(&self) -> Arc<dyn Language> {
        self.fake.language()
    }

    fn read_address(&self, address: &str) -> Result<SourceDraft, AddressError> {
        self.fake.read_address(address)
    }

    async fn find_sources(&self) -> FoundSources {
        self.fake.find_sources().await
    }

    async fn test(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        self.fake.demand_password("yes");
        let password = self.open(to, password);
        self.fake.test(to, password.as_ref()).await
    }

    async fn connect(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        self.fake.demand_password("yes");
        let password = self.open(to, password);
        self.fake.connect(to, password.as_ref()).await
    }
}
