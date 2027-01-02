//! What a person's Google has in it does not get into the log of Tandem.
//!
//! Alone in its program. `tracing` remembers for each line whether somebody listens, and a test beside this one that
//! comes first and does not listen would silence that line.
#![cfg(test)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tandem_connector_api::{Cloud, CloudPlace, CloudRefusal, CloudService, InstanceName, Presence};
use tandem_google::{Google, Machine};
use tandem_testkit::{FakeGoogle, GoogleCase};
use tracing_subscriber::fmt::MakeWriter;

const MARKER: &str = "zq-marker";

/// Everything that is logged, whatever its level.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<u8>>>);

impl Write for Seen {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Seen {
    type Writer = Self;

    fn make_writer(&self) -> Self {
        self.clone()
    }
}

fn script(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn nothing_that_gcloud_gets_or_says_is_in_the_log() {
    let seen = Seen::default();
    let subscriber = tracing_subscriber::fmt().with_writer(seen.clone());
    let subscriber = subscriber.with_max_level(tracing::Level::TRACE).finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let google = FakeGoogle::new();
    google.change(|world| {
        let text = world.to_string();
        // Every project, cluster, instance, region and account.
        let text = text
            .replace("shop-prod", MARKER)
            .replace("checkout", MARKER);
        let text = text
            .replace("asia-southeast", MARKER)
            .replace("billing-db", MARKER);
        *world = serde_json::from_str(&text.replace("linh@example.com", MARKER)).unwrap();
    });
    let own = google.program().parent().unwrap().with_file_name("own");
    // It fails in as many words as it likes, in a folder that says who the person is.
    let broken = own.join(MARKER).join("gcloud");
    script(
        &broken,
        &format!("#!/bin/sh\necho {MARKER}; echo {MARKER} >&2; exit 1\n"),
    );
    let shell = own.join("shell");
    let before = format!("echo {MARKER}; export CLOUDSDK_X={MARKER}");
    script(
        &shell,
        &format!("#!/bin/sh\n{before}\nexec /bin/sh -c \"$4\"\n"),
    );
    let path = std::env::var_os("PATH").unwrap();
    let asked = Google::new(Machine {
        environment: [
            ("PATH".into(), path),
            ("CLOUDSDK_CONFIG".into(), own.join(MARKER).into()),
        ]
        .into(),
        in_terminal: false,
        shell,
        folders: Vec::new(),
        shell_takes: Duration::from_secs(20),
        version_takes: Duration::from_secs(20),
        list_takes: Duration::from_secs(5),
    });
    asked.program(Some(&broken)).await.unwrap_err();
    asked.program(Some(&google.program())).await.unwrap();

    let of = CloudPlace {
        account: MARKER.into(),
        project: MARKER.into(),
    };
    let instance = InstanceName::CloudSql {
        project: MARKER.into(),
        region: format!("{MARKER}1").into(),
        instance: MARKER.into(),
    };
    assert_eq!(asked.accounts().await.unwrap().len(), 2);
    assert_eq!(asked.projects(MARKER).await.unwrap().len(), 3);
    assert_eq!(asked.is_there(MARKER, &instance).await, Ok(Presence::There));
    google.silence(CloudService::AlloyDb, &format!("{MARKER}1"));
    for service in [CloudService::AlloyDb, CloudService::CloudSql] {
        asked.instances(&of, service).await.unwrap();
    }
    let mut refusals = Vec::new();
    for case in [
        GoogleCase::NoPermission,
        GoogleCase::NoNetwork,
        GoogleCase::BrokenJson,
        GoogleCase::NeverAnswers,
    ] {
        google.play("", case);
        refusals.push(
            asked
                .instances(&of, CloudService::CloudSql)
                .await
                .unwrap_err(),
        );
        google.works_again();
    }
    // The app gets the words, and they are full of names.
    let CloudRefusal::NoPermission { said } = &refusals[0] else {
        panic!("{refusals:?}");
    };
    assert!(said.contains(MARKER));
    assert!(matches!(refusals[3], CloudRefusal::NoAnswer { .. }));

    let seen = String::from_utf8(seen.0.lock().unwrap().clone()).unwrap();
    for line in [
        "no gcloud",
        "gcloud is there",
        "command=\"auth list\"",
        "command=\"alloydb clusters list\"",
        "no=the permission is missing",
        "no=Google cannot be reached",
        "its answer cannot be read",
        "no=no answer in 5 s",
    ] {
        assert!(seen.contains(line), "{line} is not in\n{seen}");
    }
    assert!(!seen.contains(MARKER), "{seen}");
}
