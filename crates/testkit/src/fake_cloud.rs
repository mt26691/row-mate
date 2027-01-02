use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::pending;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use tandem_connector_api::{
    Admission, Authority, Cloud, CloudAccount, CloudPlace, CloudProgram, CloudProject,
    CloudRefusal, CloudService, FoundCertificate, FoundInstance, FoundInstances, GoogleCertificate,
    Hidden, InstanceKind, InstanceName, InstanceState, NotPostgres, Presence, ProgramFound,
    SilentRegions,
};
use tokio::time::sleep;

use crate::Script;
use crate::script::Step;

/// Google without Google and without any program. The test says what exists and what goes wrong:
///
/// ```
/// # use tandem_connector_api::{CloudRefusal, CloudService};
/// # use tandem_testkit::{CloudQuestion, FakeCloud, Gate, alloy_db, cloud_sql, found, script};
/// let fake = FakeCloud::new();
/// fake.set_instances("shop-prod", found(CloudService::CloudSql, vec![cloud_sql("shop-prod", "billing-db")]));
/// // One service refuses, and the other one waits for the test.
/// fake.refuse(CloudQuestion::Instances(CloudService::AlloyDb), CloudRefusal::ApiOff);
/// # let gate = Gate::new();
/// fake.on(CloudQuestion::Instances(CloudService::CloudSql), script().hold(&gate));
/// ```
///
/// Clones are the same Google. Everything can be changed between two calls, and counts for what starts afterwards.
/// An account that the test did not name has no login. A project has to be listed or have instances, or Google does not
/// know it. Waiting is as in [`FakeConnector`](crate::FakeConnector).
#[derive(Clone)]
pub struct FakeCloud(Arc<Mutex<Google>>);

struct Google {
    program: CloudProgram,
    accounts: Vec<CloudAccount>,
    projects: Vec<CloudProject>,
    instances: HashMap<(String, CloudService), FoundInstances>,
    unlisted: HashSet<InstanceName>,
    before: HashMap<CloudQuestion, Script>,
    refusals: HashMap<CloudQuestion, CloudRefusal>,
    calls: Vec<CloudCall>,
    running: usize,
}

/// What one of the calls of [`Cloud`] is about, whoever is named in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloudQuestion {
    Program,
    Accounts,
    Projects,
    Instances(CloudService),
    IsThere,
}

/// One call, with everything that was named in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudCall {
    Program {
        chosen: Option<PathBuf>,
    },
    Accounts,
    Projects {
        account: String,
    },
    Instances {
        account: String,
        project: String,
        service: CloudService,
    },
    IsThere {
        account: String,
        name: InstanceName,
    },
}

impl CloudCall {
    fn question(&self) -> CloudQuestion {
        match self {
            Self::Program { .. } => CloudQuestion::Program,
            Self::Accounts => CloudQuestion::Accounts,
            Self::Projects { .. } => CloudQuestion::Projects,
            Self::Instances { service, .. } => CloudQuestion::Instances(*service),
            Self::IsThere { .. } => CloudQuestion::IsThere,
        }
    }
}

impl FakeCloud {
    /// Found at once through the login shell. Knows the account `linh@example.com` and the project `shop-prod`, which
    /// is empty.
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Google {
            program: CloudProgram {
                path: PathBuf::from("/opt/homebrew/bin/gcloud").into(),
                version: "594.0.0".into(),
                found: ProgramFound::LoginShell,
            },
            accounts: vec![CloudAccount {
                name: "linh@example.com".into(),
                is_active: true,
            }],
            projects: vec![project("shop-prod", "Shop production")],
            instances: HashMap::new(),
            unlisted: HashSet::new(),
            before: HashMap::new(),
            refusals: HashMap::new(),
            calls: Vec::new(),
            running: 0,
        })))
    }

    /// Without any, the list of them is [`CloudRefusal::NoAccount`], and each one that somebody names has no login.
    pub fn set_accounts(&self, accounts: Vec<CloudAccount>) {
        self.google().accounts = accounts;
    }

    pub fn set_projects(&self, projects: Vec<CloudProject>) {
        self.google().projects = projects;
    }

    /// What one service has in a project. All of it must be of one service, and [`found`] sees to that.
    pub fn set_instances(&self, project: &str, found: FoundInstances) {
        let service = match &found.silent {
            SilentRegions::Named(_) => CloudService::AlloyDb,
            SilentRegions::NeverSaid => CloudService::CloudSql,
        };
        for instance in &found.instances {
            assert_eq!(
                (instance.name.service(), instance.name.project()),
                (service, project),
                "an instance of another service or project"
            );
        }
        let mut google = self.google();
        google
            .instances
            .insert((project.to_owned(), service), found);
    }

    /// It exists, and no list has it, as if its region was silent. Only who asks for its name learns that it is there.
    pub fn set_unlisted(&self, name: InstanceName) {
        self.google().unlisted.insert(name);
    }

    /// What happens before the answer to this question, from now on. It can wait, hold, hang or panic.
    pub fn on(&self, question: CloudQuestion, script: Script) {
        for step in &script.steps {
            assert!(
                matches!(
                    step,
                    Step::Wait(_) | Step::Hold(_) | Step::Hang | Step::Panic
                ),
                "Google can wait, hang or panic. For a refusal, use `FakeCloud::refuse`"
            );
        }
        self.google().before.insert(question, script);
    }

    /// From now on this is the answer to this question, until [`Self::accept`].
    pub fn refuse(&self, question: CloudQuestion, refusal: CloudRefusal) {
        self.google().refusals.insert(question, refusal);
    }

    pub fn accept(&self, question: CloudQuestion) {
        self.google().refusals.remove(&question);
    }

    /// Every call so far, in the order of their starts.
    pub fn calls(&self) -> Vec<CloudCall> {
        self.google().calls.clone()
    }

    /// Calls that have no answer yet and that somebody still waits for.
    pub fn running(&self) -> usize {
        self.google().running
    }

    fn google(&self) -> MutexGuard<'_, Google> {
        // A panic in a test must not become a second one here.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn ask<T>(
        &self,
        call: CloudCall,
        answer: impl FnOnce(&Google) -> Result<T, CloudRefusal>,
    ) -> Result<T, CloudRefusal> {
        let question = call.question();
        let before = {
            let mut google = self.google();
            google.calls.push(call);
            google.running += 1;
            google.before.get(&question).cloned()
        };
        let _running = Running(self);
        for step in before.into_iter().flat_map(|script| script.steps) {
            match step {
                Step::Wait(time) => sleep(time).await,
                Step::Hold(gate) => gate.pass().await,
                Step::Hang => pending().await,
                _ => panic!("the fake Google panics, as the test asked"),
            }
        }
        let google = self.google();
        match google.refusals.get(&question) {
            Some(refusal) => Err(refusal.clone()),
            None => answer(&google),
        }
    }
}

impl Default for FakeCloud {
    fn default() -> Self {
        Self::new()
    }
}

struct Running<'a>(&'a FakeCloud);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.google().running -= 1;
    }
}

impl Google {
    fn login(&self, account: &str) -> Result<(), CloudRefusal> {
        // Nobody is meant, and not the one who is active. Whoever is named and not there has no login.
        if account.is_empty() {
            return Err(CloudRefusal::NoAccount);
        }
        let known = self.accounts.iter().any(|one| *one.name == account);
        known.then_some(()).ok_or(CloudRefusal::LoginExpired)
    }

    fn knows(&self, project: &str) -> Result<(), CloudRefusal> {
        let listed = self.projects.iter().any(|one| *one.id == project);
        let known = listed || self.instances.keys().any(|(id, _)| id == project);
        known.then_some(()).ok_or(CloudRefusal::UnknownProject)
    }
}

#[async_trait]
impl Cloud for FakeCloud {
    async fn program(&self, chosen: Option<&Path>) -> Result<CloudProgram, CloudRefusal> {
        let chosen = chosen.map(Path::to_owned);
        let call = CloudCall::Program {
            chosen: chosen.clone(),
        };
        self.ask(call, |google| {
            let program = google.program.clone();
            Ok(match chosen {
                Some(path) => CloudProgram {
                    path: path.into(),
                    found: ProgramFound::Chosen,
                    ..program
                },
                None => program,
            })
        })
        .await
    }

    async fn accounts(&self) -> Result<Vec<CloudAccount>, CloudRefusal> {
        self.ask(CloudCall::Accounts, |google| {
            let accounts = google.accounts.clone();
            (!accounts.is_empty())
                .then_some(accounts)
                .ok_or(CloudRefusal::NoAccount)
        })
        .await
    }

    async fn projects(&self, account: &str) -> Result<Vec<CloudProject>, CloudRefusal> {
        let call = CloudCall::Projects {
            account: account.to_owned(),
        };
        self.ask(call, |google| {
            google.login(account)?;
            Ok(google.projects.clone())
        })
        .await
    }

    async fn instances(
        &self,
        of: &CloudPlace,
        service: CloudService,
    ) -> Result<FoundInstances, CloudRefusal> {
        let call = CloudCall::Instances {
            account: of.account.to_string(),
            project: of.project.to_string(),
            service,
        };
        self.ask(call, |google| {
            google.login(&of.account)?;
            google.knows(&of.project)?;
            let here = google.instances.get(&(of.project.to_string(), service));
            Ok(here.cloned().unwrap_or_else(|| found(service, Vec::new())))
        })
        .await
    }

    async fn is_there(&self, account: &str, name: &InstanceName) -> Result<Presence, CloudRefusal> {
        let call = CloudCall::IsThere {
            account: account.to_owned(),
            name: name.clone(),
        };
        self.ask(call, |google| {
            google.login(account)?;
            google.knows(name.project())?;
            let listed = google
                .instances
                .values()
                .flat_map(|found| &found.instances)
                .any(|instance| instance.name == *name);
            Ok(if listed || google.unlisted.contains(name) {
                Presence::There
            } else {
                Presence::NotFound
            })
        })
        .await
    }
}

/// Without labels.
pub fn project(id: &str, name: &str) -> CloudProject {
    CloudProject {
        id: id.into(),
        name: name.into(),
        labels: BTreeMap::new().into(),
    }
}

/// An answer in which every region of AlloyDB took part. Cloud SQL never says whether that was so.
pub fn found(service: CloudService, instances: Vec<FoundInstance>) -> FoundInstances {
    FoundInstances {
        instances,
        silent: match service {
            CloudService::AlloyDb => SilentRegions::Named(Vec::new()),
            CloudService::CloudSql => SilentRegions::NeverSaid,
        },
        not_postgres: NotPostgres::default(),
    }
}

/// A running primary with PostgreSQL 16 and a private address. A test changes what it is about:
///
/// ```
/// # use tandem_connector_api::{FoundInstance, InstanceKind};
/// # use tandem_testkit::alloy_db;
/// FoundInstance {
///     kind: InstanceKind::ReadPool { nodes: Some(2) },
///     private_address: Some("10.20.0.6".into()),
///     ..alloy_db("shop-prod", "checkout", "checkout-read")
/// };
/// ```
pub fn alloy_db(project: &str, cluster: &str, instance: &str) -> FoundInstance {
    FoundInstance {
        name: InstanceName::AlloyDb {
            project: project.into(),
            region: "asia-southeast1".into(),
            cluster: cluster.into(),
            instance: instance.into(),
        },
        id: Some(Hidden::from(format!("uid of {cluster}/{instance}"))),
        version: Some("16".into()),
        kind: InstanceKind::Primary,
        state: InstanceState::Running,
        private_address: Some("10.20.0.5".into()),
        public_address: None,
        certificate: FoundCertificate::NotGiven,
        admits: Admission::Everyone,
        labels: BTreeMap::new().into(),
    }
}

/// A running primary with PostgreSQL 16, two addresses and an authority of its own, which is no real certificate.
pub fn cloud_sql(project: &str, instance: &str) -> FoundInstance {
    FoundInstance {
        name: InstanceName::CloudSql {
            project: project.into(),
            region: "asia-southeast1".into(),
            instance: instance.into(),
        },
        id: Some("2026-01-01T00:00:00.000Z".into()),
        private_address: Some("10.30.0.3".into()),
        public_address: Some("203.0.113.20".into()),
        certificate: FoundCertificate::Given(GoogleCertificate::Own {
            authority: Authority {
                certificate: "invented".into(),
                fingerprint: Some("0a1b2c".into()),
            },
        }),
        ..alloy_db(project, "", instance)
    }
}
