//! Which gcloud, and with what around it.

use std::path::Path;
use std::time::Instant;

use tandem_connector_api::{CloudProgram, CloudRefusal, ProgramFound, Searched};

use crate::call::{Environment, Failed, run};
use crate::machine::{Machine, is_program, path_of};
use crate::refusal::in_short;

const NAME: &str = "gcloud";

/// Takes the chosen one or none. Without a choice, the first one that works.
pub(crate) async fn find(
    machine: &Machine,
    shells: Option<&Environment>,
    chosen: Option<&Path>,
) -> Result<CloudProgram, CloudRefusal> {
    let started = Instant::now();
    let found = search(machine, shells, chosen).await;
    // Neither the path nor the version: the first can name the person, and the second is what a program wrote.
    match &found {
        Ok(found) => {
            tracing::info!(how = ?found.found, took = ?started.elapsed(), "gcloud is there")
        }
        Err(refusal) => tracing::warn!(%refusal, took = ?started.elapsed(), "no gcloud"),
    }
    found
}

async fn search(
    machine: &Machine,
    shells: Option<&Environment>,
    chosen: Option<&Path>,
) -> Result<CloudProgram, CloudRefusal> {
    let environment = machine.for_google(shells);
    if let Some(path) = chosen {
        if !path.is_absolute() {
            // Each place where somebody stands has another one, so nobody knows which one was meant.
            return Err(CloudRefusal::ChosenProgram {
                path: path.to_owned().into(),
                exists: false,
                said: "A whole path is needed, one that begins with /.".into(),
            });
        }
        let works = works(machine, &environment, path, ProgramFound::Chosen).await;
        return works.map_err(|said| CloudRefusal::ChosenProgram {
            path: path.to_owned().into(),
            exists: path.exists(),
            said: said.into(),
        });
    }

    let of_shell = shells.map(path_of);
    let shell = match &of_shell {
        Some(folders) => Searched::LoginShell {
            folders: folders.len(),
        },
        None => Searched::SilentLoginShell,
    };
    let of_shell = of_shell.unwrap_or_default();
    let mut places = vec![(shell, of_shell, ProgramFound::LoginShell)];
    places.extend(machine.folders.iter().map(|folder| {
        let searched = Searched::Folder {
            exists: folder.is_dir(),
            path: folder.clone().into(),
        };
        (searched, vec![folder.clone()], ProgramFound::Folder)
    }));

    let mut all = Vec::new();
    let mut tried = Vec::new();
    for (searched, folders, how) in places {
        all.push(searched);
        for path in folders.iter().map(|folder| folder.join(NAME)) {
            if !is_program(&path) || tried.contains(&path) {
                continue;
            }
            // One that does not work can be a stand-in of a version manager, and the real one comes after it.
            match works(machine, &environment, &path, how).await {
                Ok(found) => return Ok(found),
                Err(said) => all.push(Searched::Broken {
                    path: path.clone().into(),
                    said: said.into(),
                }),
            }
            tried.push(path);
        }
    }
    Err(CloudRefusal::NoProgram { searched: all })
}

/// Asks it for its version, which needs no network and no account. The error is what it said instead.
async fn works(
    machine: &Machine,
    environment: &Environment,
    path: &Path,
    found: ProgramFound,
) -> Result<CloudProgram, String> {
    let arguments = ["version", "--format=json", "--quiet"].map(str::to_owned);
    let after = machine.version_takes;
    match run(path, &arguments, environment, after).await {
        Ok(ended) => {
            let version = ended.output.filter(|_| ended.code == Some(0));
            let version = version.as_deref().and_then(version_in);
            let program = version.map(|version| CloudProgram {
                path: path.to_owned().into(),
                version,
                found,
            });
            program.ok_or_else(|| in_short(&ended.words))
        }
        Err(Failed::NotStarted(error)) => Err(error.to_string()),
        Err(Failed::Silent) => Err(format!("No answer in {} s.", after.as_secs())),
    }
}

/// Not every program that is called gcloud is one.
fn version_in(output: &[u8]) -> Option<String> {
    let parts: serde_json::Value = serde_json::from_slice(output).ok()?;
    Some(parts.get("Google Cloud SDK")?.as_str()?.to_owned())
}

/// What the person can paste to see for themselves.
pub(crate) fn in_a_terminal(path: &Path, found: ProgramFound, arguments: &[String]) -> String {
    let program = match found {
        ProgramFound::LoginShell => NAME.to_owned(),
        ProgramFound::Chosen | ProgramFound::Folder => path.display().to_string(),
    };
    let words = std::iter::once(&program).chain(arguments);
    words.map(|word| quoted(word)).collect::<Vec<_>>().join(" ")
}

fn quoted(word: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_=./:@,+".contains(c);
    if !word.is_empty() && word.chars().all(is_plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}
