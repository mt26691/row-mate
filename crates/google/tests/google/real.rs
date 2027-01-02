use std::path::PathBuf;
use std::time::Duration;

use tandem_connector_api::{Cloud, CloudPlace, CloudRefusal, CloudService};
use tandem_google::{Google, Machine};
use tandem_testkit::{FakeGoogle, GoogleCase};
use tokio::task::JoinSet;

use crate::lists::{LINH, alloy, place, sql};
use crate::machine;

type Setup = fn(&FakeGoogle);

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
    for project in ["shop-prod", "shop-staging", "shop-archive-7f3a", "nowhere"] {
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
        sql("shop-prod", region, "billing-db"),
        sql("shop-prod", region, "gone"),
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

    let cases: [(&str, Setup); 14] = [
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
                answers.push(everything(&asked).await);
                assert!(google.switched_on().is_empty());
            }
            (name, answers)
        });
    }
    let (mut count, mut different) = (0, Vec::new());
    while let Some(done) = running.join_next().await {
        let (name, answers) = done.unwrap();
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
