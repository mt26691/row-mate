use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use serde_json::{Value, json};
use tandem_core::CloudService;
use tandem_testkit::{FakeGoogle, GoogleCase};

use crate::{LINH, LOCKS, Said, ask, bare, gcloud, with_input};

/// No real gcloud here, so that nothing could leave this machine even if the check did not work.
#[test]
fn the_real_gcloud_does_not_start_if_an_endpoint_is_elsewhere() {
    let google = FakeGoogle::with_real_gcloud(Path::new("/bin/echo"));
    let path = google.program();
    let path = path.parent().unwrap().parent().unwrap().join("real.json");
    let right: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        ask(&google, "auth list")
            .output
            .starts_with("auth list --format")
    );
    let started = |real: &Value| {
        fs::write(&path, real.to_string()).unwrap();
        // The caller cannot bring an endpoint either.
        let mut call = gcloud(&google, "auth list");
        call.env(
            "CLOUDSDK_API_ENDPOINT_OVERRIDES_SQL",
            "https://sqladmin.googleapis.com/",
        );
        Said::from(call.output().unwrap())
    };
    assert_eq!(started(&right).code, Some(0));
    let names = right["endpoints"].as_object().unwrap().keys();
    assert_eq!(names.len(), 6);
    for name in names {
        for elsewhere in [
            json!("https://sqladmin.googleapis.com/"),
            json!("http://127.0.0.1.example.com:80/"),
            json!("http://127.0.0.1@example.com/"),
            json!("http://127.0.0.1:80@example.com/"),
            json!("http://localhost.example.com/"),
            json!("//127.0.0.1/"),
            json!(""),
            Value::Null,
        ] {
            let mut wrong = right.clone();
            match &elsewhere {
                Value::Null => {
                    wrong["endpoints"].as_object_mut().unwrap().remove(name);
                }
                _ => wrong["endpoints"][name] = elsewhere.clone(),
            }
            let said = started(&wrong);
            assert_eq!(said.code, Some(70), "{name} is {elsewhere}: {said:?}");
            assert!(
                said.output.is_empty() && said.error.contains(name.as_str()),
                "{said:?}"
            );
        }
    }
    let mut more = right.clone();
    more["endpoints"]["CLOUDSDK_API_ENDPOINT_OVERRIDES_STORAGE"] = "https://example.com/".into();
    assert_eq!(started(&more).code, Some(70));
}

fn real_gcloud() -> PathBuf {
    let folders = std::env::var_os("PATH").unwrap();
    let mut programs = std::env::split_paths(&folders).map(|folder| folder.join("gcloud"));
    let found = programs.find(|program| program.is_file());
    found.expect("this test needs the real gcloud in PATH")
}

/// What differs because one of them asked this machine and the other one never asked.
fn compared(said: Said) -> Said {
    let mut error = said.error.replace("http://", "https://");
    error = error.replace("HTTPConnection", "HTTPSConnection");
    for (from, to) in [
        ("://", "/"),
        ("host='", "'"),
        ("/tandem-google-", "/login"),
        ("port=", ")"),
        ("response: <{", "'status'"),
        ("(read timeout=", ")"),
        ("[Errno ", "]"),
    ] {
        error = without(&error, from, to);
    }
    Said { error, ..said }
}

fn without(text: &str, from: &str, to: &str) -> String {
    let mut parts = text.split(from);
    let mut left = parts.next().unwrap().to_owned();
    for part in parts {
        left += from;
        left += part.find(to).map_or(part, |at| &part[at..]);
    }
    left
}

type Setup = Box<dyn Fn(&FakeGoogle) + Send + Sync>;
type Ask = Box<dyn Fn(&FakeGoogle) -> Said + Send + Sync>;

/// It takes three minutes, because gcloud tries again and again when a server is busy or not there.
#[test]
#[ignore = "needs the real gcloud, which here never reaches Google"]
fn the_real_gcloud_says_the_same() {
    use GoogleCase::*;
    let program = real_gcloud();
    let commands = [
        "projects list",
        "alloydb clusters list --project=shop-prod",
        "alloydb instances list --cluster=- --region=- --project=shop-prod",
        "alloydb instances describe checkout-main --cluster=checkout --region=asia-southeast1 --project=shop-prod",
        "sql instances list --project=shop-prod",
        "sql instances describe loyalty-old --project=shop-prod",
    ];
    let mut questions: Vec<(String, Setup, Ask)> = Vec::new();
    let nothing = || -> Setup { Box::new(|_| {}) };
    let asks = |words: &str| -> Ask {
        let words = words.to_owned();
        Box::new(move |google| ask(google, &words))
    };
    for words in commands {
        questions.push((words.into(), nothing(), asks(words)));
        for case in [
            ApiOff,
            NoPermission,
            UnknownProject,
            LoginExpired,
            LoginAgain,
            LoginRefused,
            TooManyRequests,
            Unavailable,
            NoNetwork,
            NoNetworkForLogin,
            SilentServer,
            Page,
        ] {
            let play: Setup = Box::new(move |google| google.play("", case));
            questions.push((format!("{words}: {case:?}"), play, asks(words)));
            if words.starts_with("sql") {
                let play: Setup = Box::new(move |google| {
                    google.change(|world| world["sql_errors_have_a_status"] = true.into());
                    google.play("", case);
                });
                questions.push((
                    format!("{words}: {case:?} with a status"),
                    play,
                    asks(words),
                ));
            }
        }
        for payer in ["shop-staging", "shop-prod", "CURRENT_PROJECT", "LEGACY", ""] {
            let pays: Setup = Box::new(move |google| {
                google.change(|world| world["settings"]["billing/quota_project"] = payer.into());
                google.play_in("shop-staging", "", ApiOff);
            });
            questions.push((format!("{words}: {payer:?} pays"), pays, asks(words)));
        }
        let off = || -> Setup { Box::new(|google| google.play("", ApiOff)) };
        let yes: Ask = Box::new(|google| with_input(bare(google, words), "y\n"));
        questions.push((format!("{words}: yes, switch it on"), off(), yes));
        let silent: Ask = Box::new(|google| bare(google, words).output().unwrap().into());
        questions.push((format!("{words}: nobody answers"), off(), silent));
        for (lock, value) in [("--quiet", ""), LOCKS[0], LOCKS[1]] {
            let locked: Ask = Box::new(move |google| {
                let mut call = bare(google, words);
                match value {
                    "" => call.arg(lock),
                    _ => call.env(lock, value),
                };
                with_input(call, "y\n")
            });
            questions.push((format!("{words}: only {lock}"), off(), locked));
        }
    }
    for words in [
        "alloydb clusters list --project=shop-staging",
        "alloydb instances list --cluster=- --region=- --project=shop-staging",
        "alloydb instances describe nope --cluster=checkout --region=asia-southeast1 --project=shop-prod",
        "alloydb instances describe checkout-main --cluster=nope --region=asia-southeast1 --project=shop-prod",
        "sql instances describe billing-db --project=nowhere",
        "sql instances list --project=shop-staging",
        "sql instances list --project=shop-archive-7f3a",
        "sql instances list --project=nowhere",
        "sql instances list --project=shop-prod --account=nobody@example.com",
        "sql instances describe billing-db --project=shop-prod",
        "sql instances describe nope --project=shop-prod",
        "sql instances list",
        "auth list",
        "config get auth/impersonate_service_account",
        "projects list --account=",
        "projects list --account=Linh --quiet",
        "sql instances list --project=shop-prod --account=",
    ] {
        questions.push((words.into(), nothing(), asks(words)));
    }
    // What a person types for a project.
    for project in [
        "Shop Prod",
        "123456",
        "1shop",
        "shop_prod",
        "-shop",
        "shop-prod ",
        "example.com:shop",
        "",
    ] {
        for (command, account) in [
            ("sql instances list", LINH),
            ("sql instances list", "nobody@example.com"),
            ("sql instances list", ""),
            ("alloydb clusters list", LINH),
            ("alloydb instances list --cluster=- --region=-", ""),
        ] {
            let typed: Ask = Box::new(move |google| {
                let mut call = bare(google, &format!("{command} --account={account}"));
                call.arg(format!("--project={project}")).arg("--quiet");
                call.output().unwrap().into()
            });
            questions.push((format!("{command} in {project:?}"), nothing(), typed));
        }
    }
    // Who else gcloud can be told to be.
    let other = "somebody@example.net";
    let robot = "robot@shop-prod.iam.gserviceaccount.com";
    let somebody = move |google: &FakeGoogle, name: &str| match name {
        "access_token_file" => google.login_of(other, false).display().to_string(),
        "credential_file_override" => google.login_of(other, true).display().to_string(),
        "access_token" => format!("invented-for-{other}"),
        "disable_credentials" => "true".into(),
        _ => robot.into(),
    };
    for name in [
        "access_token",
        "access_token_file",
        "credential_file_override",
        "impersonate_service_account",
        "disable_credentials",
    ] {
        for (words, case) in [
            ("projects list", None),
            (commands[2], None),
            (commands[2], Some(NoPermission)),
            (commands[4], Some(NoPermission)),
            (commands[5], Some(NoPermission)),
        ] {
            let play = move |google: &FakeGoogle| {
                if let Some(case) = case {
                    google.play("", case);
                }
            };
            let variable = format!("CLOUDSDK_AUTH_{}", name.to_uppercase());
            let (in_it, empty) = (variable.clone(), variable);
            let set: Ask = Box::new(move |google| {
                let mut call = gcloud(google, words);
                call.env(&in_it, somebody(google, name));
                call.output().unwrap().into()
            });
            let from = format!("{words}: {name} in the environment, {case:?}");
            questions.push((from, Box::new(play), set));
            if name == "access_token" {
                // There is no such setting in a file.
                continue;
            }
            let in_file = move || -> Setup {
                Box::new(move |google| {
                    play(google);
                    let value = somebody(google, name);
                    google.change(|world| {
                        world["settings"][format!("auth/{name}")] = value.into();
                    });
                })
            };
            let from = format!("{words}: {name} in the file, {case:?}");
            questions.push((from, in_file(), asks(words)));
            let none: Ask = Box::new(move |google| {
                let mut call = gcloud(google, words);
                // A switch is off, and everything else is nothing.
                let off = ["", "false"][usize::from(name == "disable_credentials")];
                call.env(&empty, off).output().unwrap().into()
            });
            let from =
                format!("{words}: {name} in the file and empty in the environment, {case:?}");
            questions.push((from, in_file(), none));
        }
    }
    let silent = || -> Setup {
        Box::new(|google| {
            google.silence(CloudService::AlloyDb, "asia-southeast1");
            google.silence(CloudService::AlloyDb, "europe-west9");
            google.silence(CloudService::CloudSql, "asia-southeast1");
        })
    };
    for words in commands {
        questions.push((
            format!("{words}: regions are silent"),
            silent(),
            asks(words),
        ));
    }
    for (setting, value) in [("verbosity", "error"), ("user_output_enabled", "false")] {
        for words in [commands[1], commands[4]] {
            let quiet: Setup = Box::new(move |google| {
                google.silence(CloudService::AlloyDb, "asia-southeast1");
                google.change(|world| world["settings"][setting] = value.into());
            });
            questions.push((format!("{words}: {setting} = {value}"), quiet, asks(words)));
        }
    }
    let many: Setup = Box::new(|google| google.add_projects(2_000));
    questions.push(("projects list: 2,000".into(), many, asks("projects list")));
    for words in ["auth list", "sql instances list --project=shop-prod"] {
        let none =
            || -> Setup { Box::new(|google| google.change(|world| world["accounts"] = json!({}))) };
        questions.push((format!("{words}: no account"), none(), asks(words)));
        let unnamed: Ask = Box::new(|google| {
            let mut call = Command::new(google.program());
            call.args(words.split(' '))
                .args(["--format=json", "--quiet"])
                .env_remove("CLOUDSDK_AUTH_ACCESS_TOKEN");
            with_input(call, "")
        });
        questions.push((format!("{words}: none named"), none(), unnamed));
    }

    // The numbers are those of the machine, so only where the version stands can be compared.
    let version: Ask = Box::new(|google| {
        let said = ask(google, "version");
        let parts: Value = serde_json::from_str(&said.output).unwrap();
        let is_text = parts["Google Cloud SDK"].is_string();
        Said {
            output: format!("a version: {is_text}"),
            ..said
        }
    });
    questions.push(("version".into(), nothing(), version));

    let count = questions.len();
    let questions = Mutex::new(questions.into_iter());
    let different = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        // Most of the time they wait.
        for _ in 0..6 {
            scope.spawn(|| {
                loop {
                    let next = questions.lock().unwrap().next();
                    let Some((name, setup, ask)) = next else {
                        break;
                    };
                    let (fake, real) = (FakeGoogle::new(), FakeGoogle::with_real_gcloud(&program));
                    setup(&fake);
                    setup(&real);
                    let (expected, said) = (compared(ask(&real)), compared(ask(&fake)));
                    // The real one tries again where the fake does not.
                    let askers = |google: &FakeGoogle| {
                        let mut askers = google.askers();
                        askers.dedup();
                        (askers, google.switched_on())
                    };
                    let (by_fake, by_real) = (askers(&fake), askers(&real));
                    if said != expected || by_fake != by_real {
                        different.lock().unwrap().push(format!(
                            "{name}\nthe real one: {expected:#?} {by_real:?}\nthe fake: {said:#?} {by_fake:?}",
                        ));
                    }
                }
            });
        }
    });
    let different = different.into_inner().unwrap();
    println!(
        "{count} questions, {} answered differently",
        different.len()
    );
    assert!(different.is_empty(), "\n{}", different.join("\n\n"));
}
