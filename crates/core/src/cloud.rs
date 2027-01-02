//! What Google says about the databases of a project, and what a source remembers of it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::Hidden;

/// Google's two products with PostgreSQL. They are asked one by one, and answer one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CloudService {
    AlloyDb,
    CloudSql,
}

/// What Google calls an instance. All parts together, because each one alone exists many times.
///
/// Two instances can have the same name one after the other: one is deleted, and another one is made in its place. Ask
/// [`InstanceLink::is_same_instance`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InstanceName {
    AlloyDb {
        project: Hidden<String>,
        region: Hidden<String>,
        cluster: Hidden<String>,
        instance: Hidden<String>,
    },
    CloudSql {
        project: Hidden<String>,
        region: Hidden<String>,
        instance: Hidden<String>,
    },
}

impl InstanceName {
    pub fn service(&self) -> CloudService {
        match self {
            Self::AlloyDb { .. } => CloudService::AlloyDb,
            Self::CloudSql { .. } => CloudService::CloudSql,
        }
    }

    pub fn project(&self) -> &str {
        match self {
            Self::AlloyDb { project, .. } | Self::CloudSql { project, .. } => project,
        }
    }
}

/// Which of Google's instances a source belongs to, and what Google said about the way there.
///
/// Whether it is a replica or gone is not in here. That is what somebody saw in a look, and not what the human chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceLink {
    pub name: InstanceName,
    /// Tells the instance from a later one with the same name: the `uid` of AlloyDB, and the time of creation in Cloud
    /// SQL. Without one it is never the same instance as another, so do not compare it with `==`.
    pub id: Option<Hidden<String>>,
    pub way: Way,
    /// `None` if Google gave none that proves this instance. Then the certificate is checked like that of any server.
    pub certificate: Option<GoogleCertificate>,
}

impl InstanceLink {
    /// Whether Google means this very instance by `name` and `id`. A password and the rules for agents hang on it.
    pub fn is_same_instance(&self, name: &InstanceName, id: Option<&Hidden<String>>) -> bool {
        self.id.is_some() && self.id.as_ref() == id && self.name == *name
    }
}

/// Who named the address in the source, and which of Google's addresses it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Way {
    /// Google, and it answers only inside its network.
    Private,
    /// Google.
    Public,
    /// The human, such as the port of a proxy that they run. Google's word counts for nothing here.
    ByHand,
}

/// How an instance proves itself, as Google's list has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoogleCertificate {
    /// No other instance has this authority. Whoever shows a certificate of it is the instance, at any address.
    Own { authority: Authority },
    /// Others have it too, also those of other customers. Only together with this name in the certificate it is a proof.
    Shared {
        authority: Authority,
        dns_name: Hidden<String>,
    },
}

impl GoogleCertificate {
    pub fn authority(&self) -> &Authority {
        match self {
            Self::Own { authority } | Self::Shared { authority, .. } => authority,
        }
    }
}

/// Who signs the certificate of an instance. Google replaces it from time to time, and the address stays. Then a source
/// that remembers the old one no longer trusts its server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Authority {
    /// In PEM.
    pub certificate: Hidden<String>,
    /// What Google shows people of it, a SHA-1 in hex. For the human to compare, and never to decide anything.
    pub fingerprint: Option<Hidden<String>>,
}

/// Only by the certificate. Google may name the fingerprint today and leave it out tomorrow.
impl PartialEq for Authority {
    fn eq(&self, other: &Self) -> bool {
        self.certificate == other.certificate
    }
}

impl Eq for Authority {}

/// One instance with PostgreSQL, as Google lists it. Nobody has contacted it yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundInstance {
    pub name: InstanceName,
    /// As in [`InstanceLink::id`].
    pub id: Option<Hidden<String>>,
    /// Such as `16` or `9.6`. AlloyDB says it in the list of the clusters, so an instance can be there without it.
    pub version: Option<String>,
    pub kind: InstanceKind,
    pub state: InstanceState,
    pub private_address: Option<Hidden<String>>,
    pub public_address: Option<Hidden<String>>,
    pub certificate: FoundCertificate,
    pub admits: Admission,
    /// The cluster's too. Where both have a label, it is the one of the instance.
    pub labels: Hidden<BTreeMap<String, String>>,
}

impl FoundInstance {
    /// Why there is no direct way, also if it has addresses. `None` means that at least one of them can be tried.
    pub fn needs_proxy(&self) -> Option<WhyProxy> {
        match self.admits {
            Admission::OnlyConnectors => Some(WhyProxy::OnlyConnectors),
            Admission::OnlyClientCertificates => Some(WhyProxy::OnlyClientCertificates),
            Admission::Everyone => (self.private_address.is_none()
                && self.public_address.is_none())
            .then_some(WhyProxy::NoAddress),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstanceKind {
    /// The only one that takes writes.
    Primary,
    ReadPool {
        nodes: Option<u32>,
    },
    /// Cloud SQL's. `of` is the name of its primary, without the project.
    Replica {
        of: Option<Hidden<String>>,
    },
    /// The first instance of an AlloyDB cluster that follows a cluster in another region. Only reads.
    Secondary,
    /// In Google's own word. Whether it takes writes is not known, so never say either.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstanceState {
    Running,
    /// By its owner. Cloud SQL itself calls such an instance running, and only its settings tell.
    Stopped,
    /// In Google's own word, such as `MAINTENANCE` or `CREATING`. It may answer or not.
    Other(String),
}

/// What Google's list has to check the server with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoundCertificate {
    /// For [`InstanceLink::certificate`], as it is.
    Given(GoogleCertificate),
    /// The list says nothing. That is always so for AlloyDB, and the human has to choose.
    NotGiven,
    /// The list has an authority that other customers have too, and no DNS name. With it alone another customer's
    /// instance would pass, so it is not handed on. Not the same as [`Self::NotGiven`]: here the list falls short.
    SharedWithoutName,
}

/// Whom the instance lets in, before it asks for a password.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    Everyone,
    /// Google's proxies and libraries.
    OnlyConnectors,
    /// Tandem has none to show.
    OnlyClientCertificates,
}

/// Why an instance can only be reached through a proxy, see [`FoundInstance::needs_proxy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyProxy {
    OnlyConnectors,
    OnlyClientCertificates,
    /// Google lists neither a private nor a public one.
    NoAddress,
}

/// The answer of one service about one project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundInstances {
    pub instances: Vec<FoundInstance>,
    pub silent: SilentRegions,
    pub not_postgres: NotPostgres,
}

/// Whether instances can be missing in an answer. So a list never says that an instance is gone, whichever of these it
/// has: that takes [`Presence::NotFound`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SilentRegions {
    /// The service names them. If there are none, every region has answered.
    Named(Vec<Hidden<String>>),
    /// The service leaves silent regions out without a word. Nobody knows whether there were any. This is Cloud SQL.
    NeverSaid,
}

/// How many instances Tandem cannot open. Only Cloud SQL has such.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotPostgres {
    pub my_sql: u32,
    pub sql_server: u32,
    /// Something that this version does not know.
    pub unknown: u32,
}

/// What came of asking for one instance by its name. Every other answer is a [`CloudRefusal`], and then nobody knows:
/// the instance could not be checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    There,
    /// Google says so itself. Only this means that an instance is gone.
    NotFound,
}

/// Why there is no answer from Google. One case for each text and next step that the human gets.
///
/// Neither `Debug` nor `Display` shows what Google said.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CloudRefusal {
    /// In the order in which Tandem looked. With a [`Searched::Broken`] among them there is one, and it does not work.
    #[error("no gcloud that works was found")]
    NoProgram { searched: Vec<Searched> },
    /// The file that the human chose does not work as gcloud. No other one is taken in its place.
    #[error("the chosen file does not work as gcloud")]
    ChosenProgram {
        path: Hidden<PathBuf>,
        exists: bool,
        /// Its own words, or those of this computer if it could not be started.
        said: Hidden<String>,
    },
    #[error("gcloud knows no account")]
    NoAccount,
    /// Also if Google no longer takes the login, or gcloud has none for this account. Signing in again helps.
    #[error("the login has expired")]
    LoginExpired,
    /// `said` is Google's own text, which can name what is missing.
    #[error("the permission is missing")]
    NoPermission { said: Hidden<String> },
    /// So there is most likely nothing to list. Tandem never switches it on.
    #[error("the API is switched off")]
    ApiOff,
    /// Or the account has no role in it. Google does not say which.
    #[error("Google does not know the project")]
    UnknownProject,
    #[error("too many requests")]
    TooManyRequests,
    /// Google answers, and says that the service is down.
    #[error("the service is not available")]
    Unavailable,
    /// Nobody answers on the line, such as without a network.
    #[error("Google cannot be reached")]
    OutOfReach,
    /// Tandem ended the program. `command` is for the human to run in a terminal, and contains no secret.
    #[error("no answer in {} s", after.as_secs())]
    NoAnswer {
        after: Duration,
        command: Hidden<String>,
    },
    /// gcloud ended well, and what it printed is not what it should be. Never an empty list.
    #[error("the answer cannot be read")]
    NotUnderstood,
    /// None of these. Only the text tells.
    #[error("gcloud failed")]
    Other { said: Hidden<String> },
}

/// A place without a gcloud that could be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Searched {
    /// The folders in the `PATH` of the login shell.
    LoginShell { folders: usize },
    /// The login shell did not say its `PATH`, or not in time.
    SilentLoginShell,
    /// One of the usual folders.
    Folder { path: Hidden<PathBuf>, exists: bool },
    /// It is in the place before this one, and it does not work. `said` is as in [`CloudRefusal::ChosenProgram`].
    Broken {
        path: Hidden<PathBuf>,
        said: Hidden<String>,
    },
}
