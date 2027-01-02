use std::path::PathBuf;
use std::time::Duration;

use tandem_connector_api::{Cloud, CloudPlace, CloudRefusal, CloudService};
use tandem_google::{Google, Machine};
use tandem_testkit::{FakeGoogle, GoogleCase};
use tokio::task::JoinSet;

use crate::lists::{LINH, ROBOT, SOMEBODY, alloy, place, sql};
use crate::machine;

type Setup = fn(&FakeGoogle);

/// In the configuration of the person.
fn set(google: &FakeGoogle, name: &str, value: String) {
    google.change(|world| world["settings"][name] = value.into());
}

/// Everything that can be asked, as text. Names are compared too, which `Debug` would hide.
async fn everything(google: &Google) -> Vec<(String, Result<String, CloudRefusal>)> {
    let region = "asia-southeast1";
    let mut answers = vec![
        (
            "accounts".to_owned(),
            google.accounts().await.map(|accounts| {
                let names = accounts
                    .iter()
                    .map(|one| format!("{} {}", *one.name, one.is_active));
                names.collect::<Vec<_>>().join("\n")
            }),
        ),
        (
            "projects".to_owned(),
            google.projects(LINH).await.map(|projects| {
                let names = projects
                    .iter()
                    .map(|one| format!("{} {} {:?}", *one.id, *one.name, *one.labels));
                names.collect::<Vec<_>>().join("\n")
            }),
        ),
    ];
    for account in ["", "nobody@example.com"] {
        let refusal = google.projects(account).await.map(|_| String::new());
        answers.push((format!("projects of {account:?}"), refusal));
    }
    for project in [
        "shop-prod",
        "shop-staging",
        "shop-archive-7f3a",
        "nowhere",
        "Shop Prod",
        "123456",
        "example.com:shop",
        "",
    ] {
        let of: CloudPlace = place(project);
        for service in [CloudService::AlloyDb, CloudService::CloudSql] {
            let found = google.instances(&of, service).await.map(|found| {
                let instances = found.instances.iter().map(|one| {
                    let hidden = serde_json::json!([
                        one.name,
                        one.id,
                        one.kind,
                        one.private_address,
                        one.public_address,
                        one.labels,
                    ]);
                    format!("{hidden} {one:?}")
                });
                let instances = instances.collect::<Vec<_>>().join("\n");
                format!("{instances}\n{:?} {:?}", found.silent, found.not_postgres)
            });
            answers.push((format!("{service:?} in {project}"), found));
        }
    }
    for name in [
        alloy("shop-prod", region, "checkout", "checkout-main"),
        alloy("shop-prod", region, "checkout", "gone"),
        alloy("shop-prod", region, "gone", "checkout-main"),
        alloy("nowhere", region, "checkout", "checkout-main"),
        sql("shop-prod", region, "billing-db"),
        sql("shop-prod", "europe-west1", "billing-db"),
        sql("shop-prod", region, "gone"),
        sql("nowhere", region, "billing-db"),
    ] {
        let there = google.is_there(LINH, &name).await;
        let name = serde_json::to_string(&name).unwrap();
        answers.push((name, there.map(|presence| format!("{presence:?}"))));
    }
    answers
}

/// A quarter of an hour: gcloud tries again and again when a server is busy or not there.
#[tokio::test]
#[ignore = "needs the real gcloud, which here never reaches Google"]
async fn the_real_gcloud_leads_to_the_same_answers() {
    use GoogleCase::*;
    let folders = std::env::var_os("PATH").unwrap();
    let mut programs = std::env::split_paths(&folders).map(|folder| folder.join("gcloud"));
    let program: PathBuf = programs.find(|program| program.is_file()).expect("gcloud");

    let cases: [(&str, Setup); 23] = [
        ("an access token in the configuration", |google| {
            let file = google.login_of(SOMEBODY, false).display().to_string();
            set(google, "auth/access_token_file", file);
        }),
        ("a login in the configuration", |google| {
            let file = google.login_of(SOMEBODY, true).display().to_string();
            set(google, "auth/credential_file_override", file);
        }),
        ("another account in the configuration", |google| {
            set(google, "auth/impersonate_service_account", ROBOT.into());
        }),
        ("another account, and it was needed", |google| {
            set(google, "auth/impersonate_service_account", ROBOT.into());
            google.play("", NoPermission);
        }),
        ("somebody has looked for a fault", |google| {
            for (name, value) in [
                ("console_log_format", "detailed"),
                ("show_structured_logs", "always"),
                ("log_http", "true"),
                ("log_http_redact_token", "false"),
                ("log_http_show_request_body", "true"),
                ("log_http_streaming_body", "true"),
                ("print_handled_tracebacks", "true"),
                ("print_unhandled_tracebacks", "true"),
                ("parse_error_details", "false"),
                ("lint", "AddCacheUpdater"),
                ("disable_command_lazy_loading", "true"),
                ("color_theme", "testing"),
                ("interactive_ux_style", "TESTING"),
                ("display_hints", "true"),
                ("format", "text"),
                ("auth/disable_credentials", "true"),
            ] {
                set(google, name, value.into());
            }
            google.silence(CloudService::AlloyDb, "asia-southeast2");
            google.play("sql", NoPermission);
        }),
        ("all is well", |_| {}),
        (
            "regions are silent, and nobody wants to hear it",
            |google| {
                google.silence(CloudService::AlloyDb, "asia-southeast1");
                google.silence(CloudService::CloudSql, "asia-southeast1");
                google.change(|world| world["settings"]["verbosity"] = "none".into());
            },
        ),
        ("no output is wanted", |google| {
            google.change(|world| world["settings"]["user_output_enabled"] = "false".into());
        }),
        ("no account", |google| {
            google.change(|world| world["accounts"] = serde_json::json!({}));
        }),
        ("ApiOff", |google| google.play("", ApiOff)),
        ("NoPermission", |google| google.play("", NoPermission)),
        ("LoginExpired", |google| google.play("", LoginExpired)),
        ("LoginAgain", |google| google.play("", LoginAgain)),
        ("LoginRefused", |google| google.play("", LoginRefused)),
        ("TooManyRequests", |google| google.play("", TooManyRequests)),
        ("Unavailable", |google| google.play("", Unavailable)),
        ("NoNetwork", |google| google.play("", NoNetwork)),
        ("NoNetworkForLogin", |google| {
            google.play("", NoNetworkForLogin)
        }),
        ("SilentServer", |google| google.play("", SilentServer)),
        ("Page", |google| google.play("", Page)),
        ("another project pays, and has its API off", |google| {
            set(google, "billing/quota_project", "shop-staging".into());
            google.play_in("shop-staging", "", ApiOff);
        }),
        ("errors of Cloud SQL with a status", |google| {
            google.change(|world| world["sql_errors_have_a_status"] = true.into());
        }),
        ("Unavailable, with a status", |google| {
            google.change(|world| world["sql_errors_have_a_status"] = true.into());
            google.play("sql", Unavailable);
        }),
    ];
    let mut running = JoinSet::new();
    for (name, setup) in cases {
        let program = program.clone();
        running.spawn(async move {
            let mut answers = Vec::new();
            for google in [FakeGoogle::new(), FakeGoogle::with_real_gcloud(&program)] {
                setup(&google);
                // The real one needs more of this computer than the fake does.
                let ours = ["PATH", "HOME"].map(|name| (name, std::env::var_os(name).unwrap()));
                // Without it gcloud waits for a silent server for 25 minutes, in each call.
                let short = ("CLOUDSDK_CORE_HTTP_TIMEOUT", "5".into());
                let environment = ours.into_iter().chain([short]);
                let asked = Google::new(Machine {
                    environment: environment
                        .map(|(name, value)| (name.into(), value))
                        .collect(),
                    version_takes: Duration::from_secs(120),
                    list_takes: Duration::from_secs(300),
                    ..machine(&google)
                });
                // Never one of this computer.
                asked.program(Some(&google.program())).await.unwrap();
                let mut all = everything(&asked).await;
                // Nobody else, whatever the configuration says. The real one tries again where the fake does not.
                let mut askers = google.askers();
                askers.dedup();
                all.push(("who asked".to_owned(), Ok(askers.join(", "))));
                answers.push(all);
                assert!(google.switched_on().is_empty());
            }
            (name, answers)
        });
    }
    let (mut count, mut different) = (0, Vec::new());
    while let Some(done) = running.join_next().await {
        let (name, answers) = done.unwrap();
        let who = &answers[1].last().unwrap().1;
        assert!(matches!(who.as_deref(), Ok("" | LINH)), "{name}: {who:?}");
        for (fake, real) in answers[0].iter().zip(&answers[1]) {
            count += 1;
            if fake != real {
                different.push(format!(
                    "{name}\nthe fake: {fake:?}\nthe real one: {real:?}"
                ));
            }
        }
    }
    println!("{count} answers, {} different", different.len());
    assert!(different.is_empty(), "\n{}", different.join("\n\n"));
}
