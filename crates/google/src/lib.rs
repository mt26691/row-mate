//! Starts Google's own programs, and finds the databases of a project with them. Nobody else starts them.

mod call;
mod find;
mod lists;
mod machine;
mod refusal;

use std::path::{Path, PathBuf};
use std::time::Instant;

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use tandem_connector_api::{
    Cloud, CloudAccount, CloudPlace, CloudProgram, CloudProject, CloudRefusal, CloudService,
    FoundInstances, InstanceName, Presence,
};
use tokio::sync::{Mutex, Semaphore};

use call::{Environment, Failed};
pub use machine::Machine;
use refusal::No;

/// Each gcloud is a Python that works for a second or two. With more of them at once, all of them only get slower. †
const AT_ONCE: usize = 6;

/// Google, asked through the gcloud of the person.
pub struct Google {
    machine: Machine,
    /// Whoever looks for gcloud holds it, and everybody else waits for what comes of that.
    state: Mutex<State>,
    turns: Semaphore,
}

#[derive(Default)]
struct State {
    /// Remembered also if it does not work, so that nothing else is taken in its place.
    chosen: Option<PathBuf>,
    /// The outer `None` means that it was not asked yet, the inner one that it did not answer.
    shell: Option<Option<Environment>>,
    found: Option<Found>,
}

/// A gcloud that has answered, and what it needs around it.
#[derive(Clone)]
struct Found {
    program: CloudProgram,
    environment: Environment,
}

/// What gcloud printed, and what it said beside that.
struct Answer {
    output: Option<Vec<u8>>,
    words: String,
}

impl Answer {
    /// Why it cannot be read stays here: the reason would quote the answer.
    fn read<T: DeserializeOwned>(&self) -> Result<T, CloudRefusal> {
        let output = self.output.as_deref().unwrap_or_default();
        serde_json::from_slice(output).map_err(|_| {
            tracing::warn!("gcloud ended well, and its answer cannot be read");
            CloudRefusal::NotUnderstood
        })
    }
}

impl Google {
    pub fn new(machine: Machine) -> Self {
        Self {
            machine,
            state: Mutex::default(),
            turns: Semaphore::new(AT_ONCE),
        }
    }

    async fn look(&self, state: &mut State) -> Result<Found, CloudRefusal> {
        state.found = None;
        if state.shell.is_none() {
            state.shell = Some(self.machine.ask_shell().await);
        }
        let shells = state.shell.as_ref().and_then(Option::as_ref);
        let program = find::find(&self.machine, shells, state.chosen.as_deref()).await?;
        let environment = self.machine.for_google(shells);
        let found = Found {
            program,
            environment,
        };
        state.found = Some(found.clone());
        Ok(found)
    }

    async fn gcloud(&self) -> Result<Found, CloudRefusal> {
        let mut state = self.state.lock().await;
        match &state.found {
            Some(found) => Ok(found.clone()),
            None => self.look(&mut state).await,
        }
    }

    /// `more` begins with the name that the command is about, if it is about one. `command` is also for the log.
    async fn ask(
        &self,
        command: &'static str,
        account: Option<&str>,
        project: Option<&str>,
        more: &[String],
    ) -> Result<Answer, No> {
        let mut arguments: Vec<String> = command.split(' ').map(str::to_owned).collect();
        arguments.extend_from_slice(more);
        arguments.extend(project.map(|project| format!("--project={project}")));
        arguments.extend(account.map(|account| format!("--account={account}")));
        arguments.extend(["--format=json", "--quiet"].map(str::to_owned));

        let mut gcloud = self.gcloud().await?;
        // It is never closed, so nobody goes without a turn.
        let _turn = self.turns.acquire().await;
        let started = Instant::now();
        let mut answer = self.call(&gcloud, &arguments).await;
        if let Err(Failed::NotStarted(_)) = answer {
            // An update has put it elsewhere, or the disk with it is gone.
            self.state.lock().await.found = None;
            gcloud = self.gcloud().await?;
            answer = self.call(&gcloud, &arguments).await;
        }
        let answer = match answer {
            Ok(ended) if ended.code == Some(0) => Ok(Answer {
                output: ended.output,
                words: ended.words,
            }),
            Ok(ended) => Err(refusal::read(&ended.words)),
            Err(Failed::NotStarted(error)) => Err(refusal::other(&error.to_string()).into()),
            Err(Failed::Silent) => {
                let CloudProgram { path, found, .. } = &gcloud.program;
                let command = find::in_a_terminal(path, *found, &arguments).into();
                let after = self.machine.list_takes;
                Err(CloudRefusal::NoAnswer { after, command }.into())
            }
        };
        let took = started.elapsed();
        match &answer {
            Ok(_) => tracing::info!(command, ?took, "gcloud has answered"),
            Err(no) => tracing::warn!(command, ?took, %no, "gcloud has refused"),
        }
        answer
    }

    async fn call(&self, gcloud: &Found, arguments: &[String]) -> Result<call::Ended, Failed> {
        let takes = self.machine.list_takes;
        call::run(&gcloud.program.path, arguments, &gcloud.environment, takes).await
    }
}

#[async_trait]
impl Cloud for Google {
    async fn program(&self, chosen: Option<&Path>) -> Result<CloudProgram, CloudRefusal> {
        let mut state = self.state.lock().await;
        // The shell is asked once. Only if nothing was found it is asked again: the person may have changed something.
        if state.found.is_none() {
            state.shell = None;
        }
        state.chosen = chosen.map(Path::to_owned);
        Ok(self.look(&mut state).await?.program)
    }

    async fn accounts(&self) -> Result<Vec<CloudAccount>, CloudRefusal> {
        lists::accounts(self).await
    }

    async fn projects(&self, account: &str) -> Result<Vec<CloudProject>, CloudRefusal> {
        lists::projects(self, account).await
    }

    async fn instances(
        &self,
        of: &CloudPlace,
        service: CloudService,
    ) -> Result<FoundInstances, CloudRefusal> {
        lists::instances(self, of, service).await
    }

    async fn is_there(&self, account: &str, name: &InstanceName) -> Result<Presence, CloudRefusal> {
        lists::is_there(self, account, name).await
    }
}
