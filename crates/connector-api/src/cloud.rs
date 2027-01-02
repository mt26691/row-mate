use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;

use crate::{CloudRefusal, CloudService, FoundInstances, Hidden, InstanceName, Presence};

/// Asks Google what exists, through its own program. There is one of these in the app.
///
/// It only reads. It never changes the settings of that program, and never switches anything on.
///
/// Every call can take seconds. Dropping one ends the program behind it. Calls may run side by side.
#[async_trait]
pub trait Cloud: Send + Sync {
    /// Looks for gcloud and tries it. With a file that the human chose, only that one counts. Later calls use the
    /// one that was found last; a call before any of these looks by itself, as without a chosen file.
    async fn program(&self, chosen: Option<&Path>) -> Result<CloudProgram, CloudRefusal>;

    /// Never an empty list: that is [`CloudRefusal::NoAccount`].
    async fn accounts(&self) -> Result<Vec<CloudAccount>, CloudRefusal>;

    /// Those in which the account has a role. None at all is an answer.
    async fn projects(&self, account: &str) -> Result<Vec<CloudProject>, CloudRefusal>;

    /// What one service has in all regions of a project.
    async fn instances(
        &self,
        of: &CloudPlace,
        service: CloudService,
    ) -> Result<FoundInstances, CloudRefusal>;

    /// Asks for one instance by its name, because a list can be short without saying so.
    async fn is_there(&self, account: &str, name: &InstanceName) -> Result<Presence, CloudRefusal>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudProgram {
    pub path: Hidden<PathBuf>,
    /// Such as `594.0.0`.
    pub version: String,
    pub found: ProgramFound,
}

/// Which place led to the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramFound {
    /// The human's choice.
    Chosen,
    /// The `PATH` of the login shell.
    LoginShell,
    /// One of the usual folders.
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudAccount {
    pub name: Hidden<String>,
    /// The one that gcloud uses by itself. At most one is, and it can be none.
    pub is_active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudProject {
    pub id: Hidden<String>,
    /// For people. Often the same as the id.
    pub name: Hidden<String>,
    pub labels: Hidden<BTreeMap<String, String>>,
}

/// Where to look, and as whom. Both are named in every call, whatever gcloud has as its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CloudPlace {
    pub account: Hidden<String>,
    pub project: Hidden<String>,
}
