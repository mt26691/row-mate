//! What is asked about Google, and by whom, stays out of the log.
#![cfg(test)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use tandem_connector_api::*;

const MARKER: &str = "zq-marker";

#[test]
fn no_account_project_or_path_shows() {
    let program = CloudProgram {
        path: PathBuf::from(MARKER).into(),
        version: "594.0.0".into(),
        found: ProgramFound::LoginShell,
    };
    let account = CloudAccount {
        name: MARKER.into(),
        is_active: true,
    };
    let project = CloudProject {
        id: MARKER.into(),
        name: MARKER.into(),
        labels: BTreeMap::from([(MARKER.to_owned(), MARKER.to_owned())]).into(),
    };
    let place = CloudPlace {
        account: MARKER.into(),
        project: MARKER.into(),
    };
    let shown = format!("{program:?} {account:?} {project:?} {place:?}");
    assert!(!shown.contains(MARKER), "{shown}");
    assert!(shown.contains("594.0.0"), "{shown}");
}
