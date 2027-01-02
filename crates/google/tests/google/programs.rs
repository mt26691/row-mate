use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tandem_connector_api::{Cloud, CloudRefusal, ProgramFound, Searched};
use tandem_google::{Google, Machine};
use tandem_testkit::{FakeGoogle, GoogleCase, GoogleInput};

use crate::{Folder, SOON, bin, machine, path, runs, shell, until};

const MARKER: &str = "zq-marker";

fn nowhere(google: &FakeGoogle) -> Machine {
    Machine {
        folders: Vec::new(),
        ..machine(google)
    }
}

/// Only looked at. Asking it would run the files of whoever tests this, and their gcloud.
#[test]
fn this_computer_has_a_shell_and_usual_folders() {
    let machine = Machine::this();
    assert!(machine.shell.is_absolute() && machine.shell.is_file());
    assert_eq!(machine.shell_takes, Duration::from_secs(3));
    assert_eq!(machine.list_takes, Duration::from_secs(60));
    assert!(machine.folders.iter().all(|folder| folder.is_absolute()));
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    assert!(machine.folders.contains(&home.join("google-cloud-sdk/bin")));
}

/// From the Dock: our own `PATH` has neither gcloud nor its Python. Only the shell knows both.
#[tokio::test]
async fn the_login_shell_knows_where_gcloud_and_its_python_are() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let bin = bin(&google).display().to_string();
    // A greeting, a question, and a line that looks like an answer.
    let before = format!(
        "echo 'Welcome back, Linh!'; echo PATH=/nowhere; printf 'Update now? [Y/n] '; read -r answer\n\
         [ -z \"$answer\" ] || exit 1\nexport PATH='relative:{bin}:{}' CLOUDSDK_CONFIG='/Users/linh/other config'\n\
         export CLOUDSDK_AUTH_ACCESS_TOKEN={MARKER} https_proxy=http://proxy.example.com:3128 SECRET={MARKER}",
        path(&google)
    );
    let found = Google::new(Machine {
        environment: [("PATH".into(), "/nonexistent".into())].into(),
        shell: shell(&folder, &before),
        ..nowhere(&google)
    });
    let program = found.program(None).await.unwrap();
    assert_eq!(program.found, ProgramFound::LoginShell);
    assert_eq!(*program.path, google.program());
    assert_eq!(program.version, "594.0.0");
    let call = &google.calls()[0];
    assert_eq!(
        call.environment["CLOUDSDK_CONFIG"],
        "/Users/linh/other config"
    );
    assert_eq!(
        call.environment["https_proxy"],
        "http://proxy.example.com:3128"
    );
    // Neither a token nor what is not for gcloud.
    assert!(!call.environment.values().any(|value| value == MARKER));
}

/// A value with several lines looks like several variables to whoever reads lines.
#[tokio::test]
async fn a_value_of_the_shell_sets_no_other_variable() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let before = "NOTE='first\nCLOUDSDK_CONFIG=/elsewhere\n'\nCLOUDSDK_X='one\ntwo=\n'\nexport NOTE CLOUDSDK_X";
    let asked = Google::new(Machine {
        shell: shell(&folder, before),
        ..machine(&google)
    });
    asked.program(None).await.unwrap();
    let environment = &google.calls()[0].environment;
    assert_eq!(environment.get("CLOUDSDK_CONFIG"), None);
    assert_eq!(environment["CLOUDSDK_X"], "one\ntwo=\n");
}

/// What Tandem was started with is nearer to this call than a file that the shell reads each time.
#[tokio::test]
async fn our_own_variables_win_over_those_of_the_shell() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let before = "export CLOUDSDK_CONFIG=/theirs HTTPS_PROXY=http://theirs.example.com CLOUDSDK_PYTHON=/theirs";
    let mut with = Machine {
        shell: shell(&folder, before),
        ..machine(&google)
    };
    for (name, value) in [
        ("CLOUDSDK_CONFIG", "/ours"),
        ("HTTPS_PROXY", "http://ours.example.com"),
    ] {
        with.environment.insert(name.into(), value.into());
    }
    Google::new(with).program(None).await.unwrap();
    let environment = &google.calls()[0].environment;
    assert_eq!(environment["CLOUDSDK_CONFIG"], "/ours");
    assert_eq!(environment["HTTPS_PROXY"], "http://ours.example.com");
    assert_eq!(environment["CLOUDSDK_PYTHON"], "/theirs");
}

/// Such a folder is another one for each program, and somebody else may have put a gcloud there.
#[tokio::test]
async fn folders_that_depend_on_where_somebody_stands_are_left_out() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let mut with = machine(&google);
    let tools = path(&google);
    with.environment
        .insert("PATH".into(), format!(".:tools::{tools}:../x").into());
    with.shell = shell(&folder, "export PATH=\"bin:$PATH:\"");
    Google::new(with).program(None).await.unwrap();
    let call = &google.calls()[0];
    let folders: Vec<_> = std::env::split_paths(&call.environment["PATH"]).collect();
    assert_eq!(folders, [PathBuf::from(tools), bin(&google)]);
}

/// The real ones, as far as this computer has them, each with a file that asks and greets.
#[tokio::test]
async fn shells_that_people_use_answer_in_their_own_way() {
    let google = FakeGoogle::new();
    let bin = bin(&google).display().to_string();
    let export = format!(
        "echo hello; read -r x; export PATH='{bin}:{}'\n",
        path(&google)
    );
    for (shell, file, text) in [
        ("/bin/bash", ".bash_profile", export.clone()),
        ("/bin/zsh", ".zshrc", export),
        (
            "/bin/tcsh",
            ".cshrc",
            format!("echo hello; setenv PATH '{bin}:{}'\n", path(&google)),
        ),
    ] {
        if !PathBuf::from(shell).exists() {
            println!("{shell} is not here");
            continue;
        }
        // In a terminal, a shell that starts behind another one is stopped until somebody brings it to the front.
        if std::fs::File::open("/dev/tty").is_ok() {
            println!("not tried in a terminal");
            continue;
        }
        let home = Folder::new();
        home.script(file, &text);
        let environment = [
            ("HOME", home.0.to_str().unwrap()),
            ("PATH", "/usr/bin:/bin"),
        ];
        let asked = Google::new(Machine {
            environment: environment
                .map(|(name, value)| (name.into(), value.into()))
                .into(),
            shell: shell.into(),
            shell_takes: SOON,
            ..nowhere(&google)
        });
        let program = asked.program(None).await;
        assert_eq!(program.unwrap().found, ProgramFound::LoginShell, "{shell}");
    }
}

/// It is not on every computer, so the test above may not have tried it.
#[tokio::test]
async fn the_c_shell_is_not_asked_to_be_a_login_shell() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let bin = bin(&google).display().to_string();
    let text = format!(
        "#!/bin/sh\n[ \"$1 $2\" = '-i -c' ] || exit 1\nexport PATH='{bin}:{}'\nexec /bin/sh -c \"$3\"\n",
        path(&google)
    );
    for name in ["tcsh", "csh"] {
        let asked = Google::new(Machine {
            shell: folder.script(name, &text),
            ..nowhere(&google)
        });
        let program = asked.program(None).await.unwrap();
        assert_eq!(program.found, ProgramFound::LoginShell);
    }
}

#[tokio::test]
async fn a_login_shell_that_hangs_costs_three_seconds() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let at = folder.0.display();
    let machine = Machine {
        shell: shell(
            &folder,
            &format!("echo $$ > '{at}/id'; sleep 600 & echo $! > '{at}/child'; wait"),
        ),
        ..machine(&google)
    };
    let asked = Google::new(machine);
    let start = Instant::now();
    let program = asked.program(None).await.unwrap();
    let took = start.elapsed();
    assert_eq!(program.found, ProgramFound::Folder);
    // And the time that the fake needs for its version, which on a busy machine is the longer part. The shell would take ten
    // minutes.
    assert!(took >= Duration::from_secs(3), "{took:?}");
    assert!(took < SOON, "{took:?}");
    until("the shell is gone", || !runs(folder.read("id").trim()));
    until("so is its child", || !runs(folder.read("child").trim()));

    // It is not asked again.
    let start = Instant::now();
    asked.program(None).await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(3));
}

/// Some shells say that they stay when their terminal closes.
#[tokio::test]
async fn a_hanging_shell_that_ignores_the_end_of_its_terminal_ends_too() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let at = folder.0.display();
    let before = format!("trap '' HUP TERM INT\necho $$ > '{at}/id'\nread -r x < '{at}/pipe'");
    let made = Command::new("mkfifo").arg(folder.0.join("pipe")).status();
    assert!(made.unwrap().success());
    let asked = Google::new(Machine {
        shell: shell(&folder, &before),
        shell_takes: Duration::from_millis(500),
        ..machine(&google)
    });
    asked.program(None).await.unwrap();
    assert!(!folder.read("id").is_empty(), "it had no time to start");
    until("the shell is gone", || !runs(folder.read("id").trim()));
}

#[tokio::test]
async fn the_shell_does_not_go_on_when_nobody_waits_any_more() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let at = folder.0.display();
    let asked = Google::new(Machine {
        shell: shell(&folder, &format!("echo $$ > '{at}/id'; exec sleep 600")),
        shell_takes: 10 * SOON,
        ..machine(&google)
    });
    let waiting = tokio::spawn(async move { asked.program(None).await });
    while folder.read("id").is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    waiting.abort();
    assert!(waiting.await.unwrap_err().is_cancelled());
    until("the shell is gone", || !runs(folder.read("id").trim()));
}

/// A second shell behind the first one would be stopped by the system. And there is nothing that it could add.
#[tokio::test]
async fn in_a_terminal_our_own_surroundings_are_those_of_the_shell() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let at = folder.0.display();
    let bin = bin(&google).display().to_string();
    let both = format!("{bin}:{}", path(&google));
    let asked = Google::new(Machine {
        environment: [("PATH".into(), both.into())].into(),
        in_terminal: true,
        shell: shell(&folder, &format!("touch '{at}/asked'")),
        ..nowhere(&google)
    });
    let program = asked.program(None).await.unwrap();
    assert_eq!(program.found, ProgramFound::LoginShell);
    assert!(!folder.0.join("asked").exists());
}

/// Files of a shell start agents and servers. They are the person's, also if they stand in a group of ours.
#[tokio::test]
async fn what_the_files_of_the_shell_have_started_goes_on() {
    // A shell that ends by itself leaves everything running. If it hangs, it is ended as if its terminal was closed, and
    // then only what is meant to outlive that goes on.
    for (theirs, end) in [("sleep 600", ""), ("nohup sleep 600", "sleep 600")] {
        let (google, folder) = (FakeGoogle::new(), Folder::new());
        let at = folder.0.display();
        let before = format!("{theirs} > /dev/null 2>&1 &\necho $! > '{at}/theirs'\n{end}");
        let asked = Google::new(Machine {
            shell: shell(&folder, &before),
            shell_takes: Duration::from_secs(1),
            ..machine(&google)
        });
        asked.program(None).await.unwrap();
        let id = folder.read("theirs");
        assert!(runs(id.trim()), "{theirs:?} after {end:?}");
        let ended = Command::new("kill").arg(id.trim()).status();
        assert!(ended.unwrap().success());
    }
}

#[tokio::test]
async fn spaces_and_links_are_no_hindrance() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let tools = folder.0.join("My Tools");
    std::fs::create_dir(&tools).unwrap();
    symlink(google.program(), tools.join("gcloud")).unwrap();
    let asked = Google::new(Machine {
        folders: vec![tools.clone()],
        ..machine(&google)
    });
    let program = asked.program(None).await.unwrap();
    assert_eq!(*program.path, tools.join("gcloud"));
}

#[tokio::test]
async fn without_gcloud_every_place_is_named() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let missing = folder.0.join("missing");
    let asked = Google::new(Machine {
        shell: shell(&folder, "export PATH=/usr/share:/usr/lib"),
        folders: vec![folder.0.clone(), missing.clone()],
        ..machine(&google)
    });
    let refusal = asked.program(None).await.unwrap_err();
    let folder_at = |path: &PathBuf, exists| Searched::Folder {
        path: path.clone().into(),
        exists,
    };
    let searched = vec![
        Searched::LoginShell { folders: 2 },
        folder_at(&folder.0, true),
        folder_at(&missing, false),
    ];
    assert_eq!(refusal, CloudRefusal::NoProgram { searched });

    // Somebody installs it now. The next look finds it, also if it is the shell that knows the place.
    let bin = bin(&google).display().to_string();
    shell(&folder, &format!("export PATH='{bin}:{}'", path(&google)));
    let program = asked.program(None).await.unwrap();
    assert_eq!(program.found, ProgramFound::LoginShell);

    let silent = Google::new(nowhere(&google));
    let searched = vec![Searched::SilentLoginShell];
    assert_eq!(
        silent.program(None).await.unwrap_err(),
        CloudRefusal::NoProgram { searched }
    );
}

#[tokio::test]
async fn a_chosen_file_is_taken_or_named_and_no_other_one_is() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let asked = Google::new(machine(&google));
    let program = asked.program(Some(&google.program())).await.unwrap();
    assert_eq!(program.found, ProgramFound::Chosen);
    let calls = google.calls().len();

    let quiet = "It ended without a word.";
    let whole = "A whole path is needed";
    for (path, exists, said) in [
        // It would be found from here. Where Tandem stands, nobody knows.
        ("Cargo.toml".into(), false, whole),
        ("gcloud".into(), false, whole),
        (folder.0.join("missing"), false, "No such file"),
        (folder.0.clone(), true, "Permission denied"),
        (
            folder.script("echo", "#!/bin/sh\necho hello\n"),
            true,
            quiet,
        ),
        (
            folder.script(
                "fails",
                "#!/bin/sh\necho '{}'; echo no Python >&2; exit 1\n",
            ),
            true,
            "no Python",
        ),
        (
            folder.script("odd", "#!/nonexistent\n"),
            true,
            "No such file",
        ),
        (folder.script("json", "#!/bin/sh\necho '{}'\n"), true, quiet),
    ] {
        let refusal = asked.program(Some(&path)).await.unwrap_err();
        let CloudRefusal::ChosenProgram {
            path: named,
            exists: is_there,
            said: words,
        } = refusal
        else {
            panic!("{refusal:?}");
        };
        assert_eq!((&*named, is_there), (&path, exists));
        assert!(words.starts_with(said), "{path:?}: {}", *words);
    }
    assert_eq!(
        google.calls().len(),
        calls,
        "the one that works was not asked"
    );
}

/// Such as the stand-in of a version manager, which has no version for this folder.
#[tokio::test]
async fn one_that_does_not_work_makes_way_or_says_why() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let text = "#!/bin/sh\necho 'To use the Google Cloud CLI, you must have Python installed' >&2; exit 1\n";
    let broken = folder.script("first/gcloud", text);
    let mut folders = vec![broken.parent().unwrap().to_owned()];
    folders.extend(machine(&google).folders);
    let asked = Google::new(Machine {
        folders: folders.clone(),
        ..machine(&google)
    });
    let program = asked.program(None).await.unwrap();
    assert_eq!(*program.path, google.program());

    folders.truncate(1);
    let alone = Google::new(Machine {
        folders,
        ..machine(&google)
    });
    let searched = vec![
        Searched::SilentLoginShell,
        Searched::Folder {
            path: broken.parent().unwrap().to_owned().into(),
            exists: true,
        },
        Searched::Broken {
            path: broken.into(),
            said: "To use the Google Cloud CLI, you must have Python installed".into(),
        },
    ];
    let refusal = alone.program(None).await.unwrap_err();
    assert_eq!(refusal, CloudRefusal::NoProgram { searched });
}

/// Not even what this test was started with, which a program gets by itself if nobody says otherwise.
#[tokio::test]
async fn a_program_gets_nothing_that_was_not_meant_for_it() {
    let ours = "CARGO_PKG_NAME";
    assert!(std::env::var_os(ours).is_some());
    let google = FakeGoogle::new();
    Google::new(machine(&google)).program(None).await.unwrap();
    let environment = &google.calls()[0].environment;
    let strange = environment.keys().filter(|name| {
        // Python may choose the last one itself.
        !name.starts_with("CLOUDSDK_") && !["PATH", "LC_CTYPE", "PWD"].contains(&name.as_str())
    });
    assert_eq!(strange.collect::<Vec<_>>(), [""; 0]);
}

#[tokio::test]
async fn the_call_gets_our_surroundings_without_a_token_and_with_every_lock() {
    let google = FakeGoogle::new();
    let mut with = machine(&google);
    for (name, value) in [
        ("CLOUDSDK_AUTH_IMPERSONATE_SERVICE_ACCOUNT", MARKER),
        ("CLOUDSDK_AUTH_AUTHORITY_SELECTOR", MARKER),
        ("CLOUDSDK_AUTH_AUTHORIZATION_TOKEN_FILE", MARKER),
        ("CLOUDSDK_CORE_API_KEY", MARKER),
        ("CLOUDSDK_CORE_LOG_HTTP_REDACT_TOKEN", "false"),
        ("CLOUDSDK_CORE_DRY_RUN", "1"),
        ("CLOUDSDK_AUTH_ACCESS_TOKEN", MARKER),
        ("CLOUDSDK_AUTH_ACCESS_TOKEN_FILE", MARKER),
        ("CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE", MARKER),
        ("CLOUDSDK_CONFIG", "/Users/linh/config"),
        ("CLOUDSDK_PYTHON", "/opt/python3"),
        ("HTTPS_PROXY", "http://proxy.example.com:3128"),
        ("no_proxy", "localhost"),
        // Somebody lets gcloud ask and talk as it likes. For us it does not.
        ("CLOUDSDK_CORE_DISABLE_PROMPTS", "0"),
        ("CLOUDSDK_CORE_VERBOSITY", "none"),
    ] {
        with.environment.insert(name.into(), value.into());
    }
    Google::new(with).program(None).await.unwrap();
    let calls = google.calls();
    let call = &calls[0];
    assert_eq!(call.arguments, ["version", "--format=json", "--quiet"]);
    assert_eq!(call.input, GoogleInput::Nothing);
    assert!(!call.environment.values().any(|value| value == MARKER));
    for (name, value) in [
        ("CLOUDSDK_CONFIG", "/Users/linh/config"),
        ("CLOUDSDK_PYTHON", "/opt/python3"),
        ("HTTPS_PROXY", "http://proxy.example.com:3128"),
        ("no_proxy", "localhost"),
        ("CLOUDSDK_CORE_DISABLE_PROMPTS", "1"),
        ("CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API", "0"),
        ("CLOUDSDK_CORE_DISABLE_FILE_LOGGING", "1"),
        ("CLOUDSDK_CORE_DISABLE_USAGE_REPORTING", "1"),
        ("CLOUDSDK_COMPONENT_MANAGER_DISABLE_UPDATE_CHECK", "1"),
        ("CLOUDSDK_CORE_VERBOSITY", "warning"),
        ("CLOUDSDK_CORE_USER_OUTPUT_ENABLED", "true"),
        ("CLOUDSDK_CORE_CONSOLE_LOG_FORMAT", "standard"),
        ("CLOUDSDK_CORE_SHOW_STRUCTURED_LOGS", "never"),
        ("CLOUDSDK_CORE_LOG_HTTP", "false"),
        ("CLOUDSDK_CORE_LOG_HTTP_REDACT_TOKEN", "true"),
        ("CLOUDSDK_CORE_LOG_HTTP_SHOW_REQUEST_BODY", "false"),
        ("CLOUDSDK_CORE_LOG_HTTP_STREAMING_BODY", "false"),
        ("CLOUDSDK_CORE_PRINT_HANDLED_TRACEBACKS", "false"),
        ("CLOUDSDK_CORE_PRINT_UNHANDLED_TRACEBACKS", "false"),
        ("CLOUDSDK_CORE_PARSE_ERROR_DETAILS", "true"),
        ("CLOUDSDK_CORE_LINT", "none"),
        ("CLOUDSDK_CORE_DRY_RUN", "0"),
        // Empty and not left out, because the configuration of the person could have them too.
        ("CLOUDSDK_AUTH_ACCESS_TOKEN", ""),
        ("CLOUDSDK_AUTH_ACCESS_TOKEN_FILE", ""),
        ("CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE", ""),
        ("CLOUDSDK_AUTH_IMPERSONATE_SERVICE_ACCOUNT", ""),
        ("CLOUDSDK_AUTH_AUTHORITY_SELECTOR", ""),
        ("CLOUDSDK_AUTH_AUTHORIZATION_TOKEN_FILE", ""),
        ("CLOUDSDK_CORE_API_KEY", ""),
        ("CLOUDSDK_AUTH_DISABLE_CREDENTIALS", "false"),
    ] {
        assert_eq!(call.environment[name], value, "{name}");
    }
}

/// With a child that nobody would end with its parent alone.
#[tokio::test]
async fn at_the_time_limit_the_whole_group_is_gone() {
    let google = FakeGoogle::new();
    google.play("version", GoogleCase::LeavesAChild);
    let limit = Duration::from_secs(3);
    let asked = Google::new(Machine {
        version_takes: limit,
        ..machine(&google)
    });
    let running = tokio::spawn(async move { asked.program(None).await });
    google.until_running(2, SOON).await.unwrap();
    let CloudRefusal::NoProgram { searched } = running.await.unwrap().unwrap_err() else {
        panic!("it was silent");
    };
    google
        .until_running(0, Duration::from_secs(1))
        .await
        .unwrap();
    let silent = Searched::Broken {
        path: google.program().into(),
        said: "No answer in 3 s.".into(),
    };
    assert_eq!(searched.last(), Some(&silent));
}

#[tokio::test]
async fn nothing_goes_on_when_nobody_waits_any_more() {
    let google = FakeGoogle::new();
    google.play("version", GoogleCase::LeavesAChild);
    let asked = Arc::new(Google::new(machine(&google)));
    let waiting = Arc::clone(&asked);
    let running = tokio::spawn(async move { waiting.program(None).await });
    google.until_running(2, SOON).await.unwrap();
    running.abort();
    google
        .until_running(0, Duration::from_secs(1))
        .await
        .unwrap();

    // And nobody is kept waiting by it.
    google.works_again();
    asked.program(None).await.unwrap();
}

#[test]
fn nothing_goes_on_when_the_runtime_ends() {
    let google = FakeGoogle::new();
    google.play("version", GoogleCase::LeavesAChild);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let asked = Google::new(machine(&google));
    runtime.spawn(async move { asked.program(None).await });
    until("it runs", || google.running() == 2);
    let start = Instant::now();
    drop(runtime);
    until("nothing runs", || google.running() == 0);
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// It ended, and something of it did not. Its answer counts, and nobody waits for the rest.
#[tokio::test]
async fn a_child_that_stays_behind_does_not_hold_the_answer_back() {
    let (google, folder) = (FakeGoogle::new(), Folder::new());
    let at = folder.0.display();
    let text = format!(
        "#!/bin/sh\nsleep 600 & echo $! > '{at}/child'\necho '{{\"Google Cloud SDK\": \"1.2.3\"}}'\n"
    );
    let program = folder.script("gcloud", &text);
    let asked = Google::new(machine(&google));
    let start = Instant::now();
    let found = asked.program(Some(&program)).await.unwrap();
    assert!(start.elapsed() < SOON / 2);
    assert_eq!(found.version, "1.2.3");
    until("the child is gone", || !runs(folder.read("child").trim()));
}
