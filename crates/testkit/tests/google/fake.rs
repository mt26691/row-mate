use std::fs::File;
use std::os::unix::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::json;
use tandem_core::CloudService;
use tandem_testkit::{FakeGoogle, GoogleCase, GoogleInput};

use crate::{LINH, LOCKS, Said, ask, bare, gcloud, with_input};

const CLUSTERS: &str = "alloydb clusters list --project=shop-prod";
const INSTANCES: &str = "alloydb instances list --cluster=- --region=- --project=shop-prod";
const SQL: &str = "sql instances list --project=shop-prod";
/// Long enough for a busy machine, and far below the time that a program of the fake stays by itself.
const SOON: Duration = Duration::from_secs(20);

fn names(said: &Said) -> Vec<String> {
    let rows = said.rows();
    let names = rows.iter().map(|row| row["name"].as_str().unwrap());
    names
        .map(|name| name.rsplit('/').next().unwrap().to_owned())
        .collect()
}

#[test]
fn it_lists_what_there_is_in_all_regions() {
    let google = FakeGoogle::new();
    let accounts = ask(&google, "auth list").rows();
    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[1]["status"], "ACTIVE");
    assert_eq!(ask(&google, "projects list").rows().len(), 3);
    assert_eq!(names(&ask(&google, CLUSTERS)).len(), 2);
    let found = names(&ask(&google, INSTANCES));
    assert_eq!(found.len(), 3, "{found:?}");
    let sql = ask(&google, SQL);
    assert_eq!(names(&sql).len(), 6);
    let states = sql.rows().into_iter();
    let stopped = states.filter(|row| row["state"] == "STOPPED");
    assert_eq!(
        stopped.count(),
        1,
        "gcloud says it for an instance that Google calls RUNNABLE"
    );
}

/// The words of `knowledge/facts/gcp-databases.md`, section 2.
#[test]
fn every_refusal_has_the_words_of_google() {
    use GoogleCase::*;
    for (case, for_alloydb, for_sql) in [
        (
            ApiOff,
            "PERMISSION_DENIED: AlloyDB API has not been used in project shop-prod before or it is disabled.",
            "does not have permission to access projects instance [shop-prod] (or it may not exist): Cloud SQL Admin API has",
        ),
        (
            ApiOff,
            "reason: SERVICE_DISABLED",
            "(or it may not exist): Cloud SQL Admin API has not been used in project shop-prod before",
        ),
        (
            NoPermission,
            "PERMISSION_DENIED: Permission 'alloydb.instances.list' denied",
            "[linh@example.com] does not have permission to access projects instance [shop-prod] (or it may not exist): The client is not",
        ),
        (
            UnknownProject,
            "NOT_FOUND: Project shop-prod not found.",
            "Projects instance [shop-prod] not found: Project shop-prod not found.",
        ),
        (
            LoginExpired,
            "refreshing your current auth tokens: ('invalid_grant: Bad Request', {'error': 'invalid_grant'",
            "('invalid_grant: Bad Request', {'error': 'invalid_grant'",
        ),
        (
            LoginAgain,
            "Reauthentication failed. cannot prompt during non-interactive execution.",
            "Reauthentication failed. cannot prompt during non-interactive execution.",
        ),
        (LoginRefused, "UNAUTHENTICATED: ", "HTTPError 401: "),
        (
            Page,
            "HTTPError 404: <!DOCTYPE html>",
            "Projects instance [shop-prod] not found: <!DOCTYPE html>",
        ),
        (TooManyRequests, "'status': 429}", "'status': 429}"),
        (Unavailable, "'status': 503}", "'status': 503}"),
        (
            NoNetwork,
            "ERROR: gcloud crashed (ConnectionError): ",
            "ERROR: gcloud crashed (ConnectionError): ",
        ),
        (
            NoNetworkForLogin,
            "refreshing your current auth tokens: HTTPSConnectionPool(",
            "refreshing your current auth tokens: HTTPSConnectionPool(",
        ),
        (
            SilentServer,
            "ERROR: gcloud crashed (ReadTimeout): ",
            "ERROR: gcloud crashed (ReadTimeout): ",
        ),
    ] {
        let google = FakeGoogle::new();
        google.play("", case);
        for (command, words) in [(INSTANCES, for_alloydb), (SQL, for_sql)] {
            let said = ask(&google, command);
            assert_eq!(said.code, Some(1), "{case:?}");
            assert!(
                ["", "[]\n"].contains(&&*said.output),
                "{case:?}: {}",
                said.output
            );
            assert!(said.error.contains(words), "{case:?}: {}", said.error);
        }
        google.works_again();
        assert_eq!(ask(&google, SQL).code, Some(0));
    }
}

/// Nobody here has seen an error of the real Cloud SQL. Public reports show what gcloud writes when it has no status.
#[test]
fn cloud_sql_refuses_in_two_forms() {
    let google = FakeGoogle::new();
    let one = "sql instances describe nope --project=shop-prod";
    let in_both = |words: &str, without: &str, with: &str| {
        for (has_a_status, expected) in [(false, without), (true, with)] {
            google.change(|world| world["sql_errors_have_a_status"] = has_a_status.into());
            let said = ask(&google, words).error;
            assert!(said.contains(expected), "{has_a_status}: {said}");
            assert_eq!(said.contains("\n  reason: "), has_a_status, "{said}");
        }
    };
    let gone = "The Cloud SQL instance does not exist. This command is";
    in_both(
        one,
        &format!("ERROR: (gcloud.sql.instances.describe) HTTPError 404: {gone}"),
        &format!("ERROR: (gcloud.sql.instances.describe) NOT_FOUND: {gone}"),
    );
    google.play("sql", GoogleCase::Unavailable);
    let busy = "The service is currently unavailable.";
    in_both(
        one,
        &format!("(gcloud.sql.instances.describe) HTTPError 503: {busy}"),
        &format!("(gcloud.sql.instances.describe) UNAVAILABLE: {busy}"),
    );
    google.play("sql", GoogleCase::NoPermission);
    in_both(
        SQL,
        "(or it may not exist): The client is not authorized to make this request. This",
        "(or it may not exist): Permission 'cloudsql.instances.list' denied",
    );
    // The other APIs have one.
    let said = ask(
        &google,
        "alloydb instances describe x --cluster=x --region=r --project=shop-prod",
    );
    assert!(
        said.error.contains(
            ") NOT_FOUND: Resource 'projects/shop-prod/locations/r/clusters/x' was not found"
        ),
        "{said:?}"
    );
}

/// The trap in asking for a name: without the permission, gcloud says almost the same as for an instance that is gone.
#[test]
fn a_missing_permission_reads_like_a_missing_instance() {
    let google = FakeGoogle::new();
    google.play("sql", GoogleCase::NoPermission);
    let words = "sql instances describe billing-db --project=shop-prod";
    let said = ask(&google, words);
    assert!(
        said.error.ends_with(
            "There was no instance found at projects/shop-prod/instances/billing-db or you are not authorized to access it.\n"
        ),
        "{said:?}"
    );
}

#[test]
fn a_case_is_for_one_command_or_for_one_project() {
    let google = FakeGoogle::new();
    google.play_in("shop-prod", "sql", GoogleCase::NoPermission);
    assert_eq!(ask(&google, SQL).code, Some(1));
    assert_eq!(ask(&google, CLUSTERS).code, Some(0));
    let other = ask(&google, "sql instances list --project=shop-staging");
    assert_eq!(other.code, Some(0));
}

#[test]
fn without_an_account_it_says_so() {
    let google = FakeGoogle::new();
    google.change(|world| world["accounts"] = json!({}));
    assert!(ask(&google, "auth list").rows().is_empty());
    let said = ask(&google, SQL);
    assert!(
        said.error.contains("does not have any valid credentials"),
        "{said:?}"
    );
}

/// As the real one does it: an empty account is none, and not the active one.
#[test]
fn what_a_person_can_type_is_refused_in_the_words_of_gcloud() {
    let google = FakeGoogle::new();
    for (words, project, expected) in [
        (
            "sql instances list",
            "Shop Prod",
            "ERROR: (gcloud) The project property must be set to a valid project ID, not the project name [Shop Prod]\n\
             To set your project, run:\n\n  $ gcloud config set project PROJECT_ID\n",
        ),
        (
            "sql instances list",
            "123456",
            "ERROR: (gcloud.sql.instances.list) Projects instance [123456] not found: Project 123456 not found. This",
        ),
        (
            "alloydb clusters list",
            "123456",
            "ERROR: (gcloud.alloydb.clusters.list) The value of ``--project'' flag was set to Project number.To use",
        ),
        (
            "alloydb clusters list",
            "",
            "ERROR: (gcloud.alloydb.clusters.list) The project property is set to the empty string, which is invalid.\n",
        ),
        (
            "sql instances list",
            "",
            "ERROR: (gcloud.sql.instances.list) The project property is set to the empty string, which is invalid.\n\
             To set your project, run:\n",
        ),
        // Cloud SQL's commands look first who asks.
        (
            "sql instances list --account=",
            "",
            "ERROR: (gcloud.sql.instances.list) You do not currently have an active account selected.\n",
        ),
        (
            "sql instances list --account=",
            "shop-prod",
            "ERROR: (gcloud.sql.instances.list) You do not currently have an active account selected.\n",
        ),
    ] {
        let mut call = gcloud(&google, words);
        let said = call.arg(format!("--project={project}")).output().unwrap();
        let said = Said::from(said);
        assert_eq!(said.code, Some(1), "{project:?}");
        assert!(
            said.error.starts_with(expected),
            "{project:?}: {}",
            said.error
        );
    }
}

/// A test can see who was let in, and not only that somebody was.
#[test]
fn others_win_over_the_account_as_in_the_real_one() {
    let (other, robot) = (
        "somebody@example.net",
        "robot@shop-prod.iam.gserviceaccount.com",
    );
    for (name, whole) in [
        ("access_token_file", false),
        ("credential_file_override", true),
    ] {
        let google = FakeGoogle::new();
        let file = google.login_of(other, whole).display().to_string();
        let mut call = gcloud(&google, SQL);
        call.env(format!("CLOUDSDK_AUTH_{}", name.to_uppercase()), &file);
        assert!(call.output().unwrap().status.success());
        google.change(|world| world["settings"][format!("auth/{name}")] = file.into());
        ask(&google, SQL);
        let mut call = gcloud(&google, SQL);
        call.env(format!("CLOUDSDK_AUTH_{}", name.to_uppercase()), "");
        assert!(call.output().unwrap().status.success());
        assert_eq!(google.askers(), [other, other, LINH], "{name}");
    }
    let google = FakeGoogle::new();
    google.change(|world| world["settings"]["auth/impersonate_service_account"] = robot.into());
    let said = ask(&google, SQL);
    assert!(
        said.error
            .starts_with("WARNING: This command is using service account impersonation.")
    );
    assert_eq!(google.askers(), [robot]);
    let said = ask(&google, "config get auth/impersonate_service_account");
    assert_eq!(said.output, format!("\"{robot}\"\n"));
}

/// What a person sets while they look for a fault, and forgets.
#[test]
fn it_can_be_told_to_say_far_too_much() {
    let google = FakeGoogle::new();
    google.play("sql", GoogleCase::NoPermission);
    let says = |settings: serde_json::Value| {
        google.change(|world| world["settings"] = settings);
        ask(&google, SQL).error
    };
    let token = format!("Bearer invented-for-{LINH}");
    let said = says(json!({ "log_http": "true" }));
    assert!(said.contains("b'Bearer --- Token Redacted ---'"), "{said}");
    let all = json!({ "log_http": "true", "log_http_redact_token": "false", "show_structured_logs": "always" });
    let said = says(all);
    assert!(said.contains(&token), "{said}");
    assert!(!said.contains("ERROR: "), "{said}");
    assert!(said.contains("\"verbosity\": \"ERROR\""), "{said}");
    let said = says(json!({ "console_log_format": "detailed" }));
    assert!(said.contains(",000 ERROR: (gcloud.sql"), "{said}");
}

#[test]
fn only_alloydb_says_that_a_region_is_silent() {
    let google = FakeGoogle::new();
    google.silence(CloudService::AlloyDb, "asia-southeast2");
    google.silence(CloudService::CloudSql, "asia-southeast1");

    let alloydb = ask(&google, INSTANCES);
    assert_eq!(alloydb.code, Some(0));
    assert_eq!(names(&alloydb), ["checkout-main", "checkout-read"]);
    assert_eq!(
        alloydb.error,
        "WARNING: The following locations were unreachable: projects/shop-prod/locations/asia-southeast2\n"
    );
    let sql = ask(&google, SQL);
    assert_eq!((sql.code, &*sql.output, &*sql.error), (Some(0), "[]\n", ""));

    // Somebody who has set gcloud to show errors only never hears of it.
    google.change(|world| world["settings"]["verbosity"] = "error".into());
    assert_eq!(ask(&google, INSTANCES).error, "");
    let mut loud = gcloud(&google, INSTANCES);
    loud.env("CLOUDSDK_CORE_VERBOSITY", "warning");
    let loud = Said::from(loud.output().unwrap());
    assert!(loud.error.starts_with("WARNING: "), "{loud:?}");

    // Whoever asks for a name can still tell "gone" from "cannot be checked".
    let silent = ask(
        &google,
        "sql instances describe billing-db --project=shop-prod",
    );
    assert!(
        !silent.error.contains("NOT_FOUND") && silent.code == Some(1),
        "{silent:?}"
    );
    let gone = ask(&google, "sql instances describe nope --project=shop-prod");
    assert!(
        gone.error
            .contains("HTTPError 404: The Cloud SQL instance does not exist."),
        "{gone:?}"
    );
}

#[test]
fn two_looks_differ_by_what_the_test_has_changed() {
    let google = FakeGoogle::new();
    let before = names(&ask(&google, SQL));
    google.change(|world| {
        let instances = world["sql"]["shop-prod"].as_object_mut().unwrap();
        let mut moved = instances.remove("billing-db").unwrap();
        moved["ipAddresses"][2]["ipAddress"] = "10.30.0.4".into();
        instances.insert("billing-new".into(), moved);
    });
    let after = ask(&google, SQL);
    assert!(before.contains(&"billing-db".into()));
    let rows = after.rows();
    let new = rows.iter().find(|row| row["name"] == "billing-new");
    assert_eq!(new.unwrap()["ipAddresses"][2]["ipAddress"], "10.30.0.4");
    assert!(!names(&after).contains(&"billing-db".into()));
}

#[test]
fn two_thousand_projects_come_in_one_answer() {
    let google = FakeGoogle::new();
    google.add_projects(2_000);
    assert_eq!(ask(&google, "projects list").rows().len(), 2_003);
}

#[test]
fn an_answer_can_be_cut_off_without_a_word() {
    let google = FakeGoogle::new();
    google.play("projects list", GoogleCase::BrokenJson);
    let said = ask(&google, "projects list");
    assert_eq!((said.code, &*said.error), (Some(0), ""));
    assert!(serde_json::from_str::<serde_json::Value>(&said.output).is_err());
}

#[test]
fn it_switches_on_an_api_for_whoever_lets_it() {
    let google = FakeGoogle::new();
    google.play("sql", GoogleCase::ApiOff);

    let nothing = Said::from(bare(&google, SQL).output().unwrap());
    assert!(
        nothing
            .error
            .starts_with("API [sqladmin.googleapis.com] not enabled")
    );
    assert_eq!(nothing.code, Some(1));
    assert_eq!(with_input(bare(&google, SQL), "no\n").code, Some(1));
    for (name, value) in LOCKS {
        let mut locked = bare(&google, SQL);
        locked.env(name, value);
        let said = with_input(locked, "y\n");
        assert!(said.error.starts_with("ERROR:"), "{name}: {said:?}");
    }
    let mut quiet = bare(&google, SQL);
    quiet.arg("--quiet");
    assert!(with_input(quiet, "y\n").error.starts_with("ERROR:"));
    assert_eq!(google.switched_on(), [""; 0]);

    let careless = with_input(bare(&google, SQL), "y\n");
    assert_eq!(names(&careless).len(), 6);
    assert_eq!(google.switched_on(), ["shop-prod sqladmin.googleapis.com"]);
    assert_eq!(google.calls().last().unwrap().read, "y\n");
}

#[test]
fn every_call_is_on_record() {
    let google = FakeGoogle::new();
    ask(&google, SQL);
    let mut call = bare(&google, "auth list");
    call.env("CLOUDSDK_AUTH_ACCESS_TOKEN", "invented");
    with_input(call, "");
    let mut call = bare(&google, "projects list");
    let file = File::open(google.program()).unwrap();
    call.stdin(file).output().unwrap();
    // Without any input at all, as a launcher may start it.
    let mut shell = Command::new("sh");
    let words = "exec \"$0\" auth list --format=json <&-";
    shell.args(["-c", words]).arg(google.program());
    assert!(shell.output().unwrap().status.success());

    let calls = google.calls();
    let commands: Vec<_> = calls.iter().map(|call| call.command()).collect();
    assert_eq!(
        commands,
        [
            "sql instances list",
            "auth list",
            "projects list",
            "auth list"
        ]
    );
    let inputs: Vec<_> = calls.iter().map(|call| call.input).collect();
    let [nothing, pipe] = [GoogleInput::Nothing, GoogleInput::Pipe];
    assert_eq!(
        inputs,
        [nothing, pipe, GoogleInput::File, GoogleInput::Closed]
    );
    assert_eq!(calls[0].option("project"), Some("shop-prod"));
    assert_eq!(calls[0].option("region"), None);
    assert_eq!(calls[0].environment["CLOUDSDK_CORE_DISABLE_PROMPTS"], "1");
    assert_eq!(
        calls[1].environment["CLOUDSDK_AUTH_ACCESS_TOKEN"],
        "invented"
    );
    assert!(!format!("{:?}", calls[1]).contains("invented"));
    for call in &calls {
        assert_eq!(call.exit_code, Some(0));
        assert!(call.started <= call.ended.unwrap());
    }
    assert!(calls[0].ended.unwrap() <= calls[1].started);
}

#[test]
fn two_at_once_do_not_see_each_other() {
    let (one, other) = (FakeGoogle::new(), FakeGoogle::new());
    one.play("sql", GoogleCase::ApiOff);
    other.change(|world| world["sql"] = json!({ "shop-prod": {} }));
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| assert_eq!(ask(&one, SQL).code, Some(1)));
            scope.spawn(|| assert!(ask(&other, SQL).rows().is_empty()));
        }
    });
    assert_eq!((one.calls().len(), other.calls().len()), (3, 3));
}

/// In a group of its own, as Tandem starts its programs.
fn start(mut command: Command) -> Child {
    let quiet = command.stdout(Stdio::null()).stderr(Stdio::null());
    quiet.process_group(0).spawn().unwrap()
}

#[tokio::test]
async fn it_can_stay_silent_until_somebody_ends_it() {
    let google = FakeGoogle::new();
    google.play("version", GoogleCase::NeverAnswers);
    let mut child = start(gcloud(&google, "version"));
    google.until_running(1, SOON).await.unwrap();
    let call = &google.calls()[0];
    assert_eq!((call.exit_code, call.ended), (None, None));
    let left = google.until_running(0, Duration::from_millis(300)).await;
    assert!(left.is_err(), "it ended by itself");
    child.kill().unwrap();
    child.wait().unwrap();
    google.until_running(0, SOON).await.unwrap();
    assert_eq!(google.calls()[0].exit_code, None, "somebody ended it");
}

#[tokio::test]
async fn its_child_goes_on_when_only_the_parent_is_ended() {
    let google = FakeGoogle::new();
    google.play("sql", GoogleCase::LeavesAChild);
    let mut child = start(gcloud(&google, SQL));
    google.until_running(2, SOON).await.unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    google.until_running(1, SOON).await.unwrap();
    let left = google.until_running(0, Duration::from_millis(300)).await;
    assert!(left.is_err(), "the child should go on");

    let group = format!("-{}", child.id());
    let ended = Command::new("kill").args(["-KILL", "--", &group]).status();
    assert!(ended.unwrap().success());
    google.until_running(0, SOON).await.unwrap();
}

#[test]
fn what_a_test_leaves_behind_ends_with_it() {
    let google = FakeGoogle::new();
    google.play("sql", GoogleCase::LeavesAChild);
    let mut child = start(gcloud(&google, SQL));
    let start = Instant::now();
    while google.running() < 2 {
        assert!(start.elapsed() < SOON);
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(google);
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < 2 * SOON, "it is still there");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn what_it_does_not_know_fails_the_test() {
    for words in [
        "sql instances delete billing-db --project=shop-prod",
        "sql instances list --project=shop-prod --filter=x",
        "sql instances describe --project=shop-prod",
        "alloydb instances list --cluster=checkout --region=- --project=shop-prod",
    ] {
        let google = FakeGoogle::new();
        assert_eq!(ask(&google, words).code, Some(70), "{words}");
        let calls = catch_unwind(AssertUnwindSafe(|| google.calls()));
        assert!(calls.is_err(), "{words}");
    }
    let google = FakeGoogle::new();
    for command in ["sqll", "compute"] {
        let played = catch_unwind(AssertUnwindSafe(|| {
            google.play(command, GoogleCase::ApiOff)
        }));
        assert!(played.is_err(), "{command}");
    }
    let played = catch_unwind(AssertUnwindSafe(|| {
        google.play("auth list", GoogleCase::NoNetwork)
    }));
    assert!(played.is_err());
}
