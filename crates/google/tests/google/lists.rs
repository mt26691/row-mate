use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tandem_connector_api::{
    Admission, Authority, Cloud, CloudAccount, CloudPlace, CloudProject, CloudRefusal,
    CloudService, FoundCertificate, FoundInstance, FoundInstances, GoogleCertificate, Hidden,
    InstanceKind, InstanceName, InstanceState, NotPostgres, Presence, SilentRegions, WhyProxy,
};
use tandem_google::{Google, Machine};
use tandem_testkit::{FakeGoogle, GoogleCase, GoogleInput};

use crate::{Folder, SOON, gcloud_that, machine, shell};

pub(crate) const LINH: &str = "linh@example.com";
pub(crate) const SOMEBODY: &str = "somebody@example.net";
pub(crate) const ROBOT: &str = "robot@shop-prod.iam.gserviceaccount.com";

/// What each call has to have, so that gcloud asks nothing and switches nothing on.
const LOCKS: [(&str, &str); 2] = [
    ("CLOUDSDK_CORE_DISABLE_PROMPTS", "1"),
    ("CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API", "0"),
];

fn asked(google: &FakeGoogle) -> Google {
    Google::new(machine(google))
}

pub(crate) fn place(project: &str) -> CloudPlace {
    CloudPlace {
        account: LINH.into(),
        project: project.into(),
    }
}

async fn list(
    google: &Google,
    project: &str,
    service: CloudService,
) -> Result<FoundInstances, CloudRefusal> {
    google.instances(&place(project), service).await
}

pub(crate) fn alloy(project: &str, region: &str, cluster: &str, instance: &str) -> InstanceName {
    InstanceName::AlloyDb {
        project: project.into(),
        region: region.into(),
        cluster: cluster.into(),
        instance: instance.into(),
    }
}

pub(crate) fn sql(project: &str, region: &str, instance: &str) -> InstanceName {
    InstanceName::CloudSql {
        project: project.into(),
        region: region.into(),
        instance: instance.into(),
    }
}

fn authority(number: u32) -> Authority {
    Authority {
        certificate: format!(
            "-----BEGIN CERTIFICATE-----\ninvented {number}\n-----END CERTIFICATE-----"
        )
        .into(),
        fingerprint: Some(format!("{:02x}", 0xa0 + number).repeat(20).into()),
    }
}

fn labels(pairs: &[(&str, &str)]) -> Hidden<std::collections::BTreeMap<String, String>> {
    let pairs = pairs
        .iter()
        .map(|(name, value)| ((*name).into(), (*value).into()));
    pairs.collect::<std::collections::BTreeMap<_, _>>().into()
}

fn named<'a>(found: &'a FoundInstances, name: &str) -> &'a FoundInstance {
    let mut instances = found.instances.iter();
    let instance = instances.find(|found| match &found.name {
        InstanceName::AlloyDb { instance, .. } | InstanceName::CloudSql { instance, .. } => {
            **instance == *name
        }
    });
    instance.expect(name)
}

#[tokio::test]
async fn accounts_and_projects_are_those_of_gcloud() {
    let google = FakeGoogle::new();
    let asked = asked(&google);
    let account = |name: &str, is_active| CloudAccount {
        name: name.into(),
        is_active,
    };
    assert_eq!(
        asked.accounts().await.unwrap(),
        [account("linh.work@example.net", false), account(LINH, true)]
    );
    let projects = asked.projects(LINH).await.unwrap();
    assert_eq!(
        projects[0],
        CloudProject {
            id: "shop-prod".into(),
            name: "Shop production".into(),
            labels: labels(&[("team", "shop")]),
        }
    );
    assert_eq!(*projects[2].name, "Kho lưu trữ 2019");

    google.add_projects(2_000);
    assert_eq!(asked.projects(LINH).await.unwrap().len(), 2_003);
    google.change(|world| world["projects"] = json!({}));
    assert_eq!(asked.projects(LINH).await.unwrap(), []);
    google.change(|world| world["accounts"] = json!({}));
    assert_eq!(asked.accounts().await, Err(CloudRefusal::NoAccount));
}

#[tokio::test]
async fn alloydb_says_what_there_is_in_every_region() {
    let google = FakeGoogle::new();
    let asked = asked(&google);
    let found = list(&asked, "shop-prod", CloudService::AlloyDb)
        .await
        .unwrap();
    assert_eq!(found.instances.len(), 3);
    assert_eq!(found.silent, SilentRegions::Named(vec![]));
    assert_eq!(found.not_postgres, NotPostgres::default());
    assert_eq!(
        *named(&found, "checkout-read"),
        FoundInstance {
            name: alloy("shop-prod", "asia-southeast1", "checkout", "checkout-read"),
            id: Some("a1000000-0000-4000-8000-000000000002".into()),
            version: Some("16".into()),
            kind: InstanceKind::ReadPool { nodes: Some(2) },
            state: InstanceState::Running,
            private_address: Some("10.20.0.6".into()),
            public_address: None,
            certificate: FoundCertificate::NotGiven,
            admits: Admission::Everyone,
            labels: labels(&[("env", "prod")]),
        }
    );
    let catalog = named(&found, "catalog-main");
    assert_eq!(catalog.kind, InstanceKind::Primary);
    assert_eq!(catalog.public_address, Some("203.0.113.9".into()));

    let found = list(&asked, "shop-staging", CloudService::AlloyDb)
        .await
        .unwrap();
    let copy = named(&found, "copy-main");
    assert_eq!(copy.kind, InstanceKind::Secondary);
    assert_eq!(copy.needs_proxy(), Some(WhyProxy::OnlyConnectors));
    assert_eq!(named(&found, "copy-asleep").state, InstanceState::Stopped);
    let other = named(&found, "copy-psc");
    assert_eq!(other.state, InstanceState::Other("MAINTENANCE".into()));
    assert_eq!(other.needs_proxy(), Some(WhyProxy::NoAddress));
}

/// So it may write it, and then the same instance would be another one than it was in the last look.
#[tokio::test]
async fn the_project_is_called_as_we_asked_for_it() {
    let folder = Folder::new();
    let row = r#"[{"name":"projects/1000/locations/r1/clusters/c1/instances/i1","instanceType":"PRIMARY"}]"#;
    let asked = Google::new(gcloud_that(&folder, &format!("echo '{row}'")));
    let found = list(&asked, "shop-prod", CloudService::AlloyDb).await;
    let found = found.unwrap();
    assert_eq!(
        found.instances[0].name,
        alloy("shop-prod", "r1", "c1", "i1")
    );
}

#[tokio::test]
async fn the_label_of_an_instance_wins_over_that_of_its_cluster() {
    let google = FakeGoogle::new();
    google.change(|world| {
        let checkout = &mut world["alloydb"]["shop-prod"]["checkout"];
        checkout["labels"] = json!({ "env": "prod", "team": "shop" });
        checkout["instances"]["checkout-read"]["labels"] = json!({ "env": "reports" });
    });
    let found = list(&asked(&google), "shop-prod", CloudService::AlloyDb).await;
    let found = found.unwrap();
    let expected = labels(&[("env", "reports"), ("team", "shop")]);
    assert_eq!(named(&found, "checkout-read").labels, expected);
}

/// It is there, and only its version is not known.
#[tokio::test]
async fn an_instance_does_not_need_the_list_of_the_clusters() {
    for case in [GoogleCase::NoPermission, GoogleCase::BrokenJson] {
        let google = FakeGoogle::new();
        google.play("alloydb clusters list", case);
        let found = list(&asked(&google), "shop-prod", CloudService::AlloyDb).await;
        let found = found.unwrap();
        assert_eq!(found.instances.len(), 3, "{case:?}");
        assert_eq!(named(&found, "checkout-main").version, None);
    }
}

/// Otherwise the human would wait a minute for a permission that is missing at once.
#[tokio::test]
async fn nobody_waits_for_the_clusters_if_the_instances_are_refused() {
    let google = FakeGoogle::new();
    google.play("alloydb clusters list", GoogleCase::LeavesAChild);
    google.play("alloydb instances list", GoogleCase::ApiOff);
    let found = list(&asked(&google), "shop-prod", CloudService::AlloyDb).await;
    assert_eq!(found, Err(CloudRefusal::ApiOff));
    google
        .until_running(0, Duration::from_secs(1))
        .await
        .unwrap();
}

#[tokio::test]
async fn cloud_sql_says_what_there_is() {
    let google = FakeGoogle::new();
    let asked = asked(&google);
    let found = list(&asked, "shop-prod", CloudService::CloudSql)
        .await
        .unwrap();
    assert_eq!(found.instances.len(), 3);
    assert_eq!(found.silent, SilentRegions::NeverSaid);
    let others = NotPostgres {
        my_sql: 2,
        sql_server: 1,
        unknown: 0,
    };
    assert_eq!(found.not_postgres, others);
    assert_eq!(
        *named(&found, "billing-db"),
        FoundInstance {
            name: sql("shop-prod", "asia-southeast1", "billing-db"),
            id: Some("2026-03-01T08:00:00.000Z".into()),
            version: Some("16".into()),
            kind: InstanceKind::Primary,
            state: InstanceState::Running,
            // PRIMARY is the public one, and OUTGOING takes no connections.
            private_address: Some("10.30.0.3".into()),
            public_address: Some("203.0.113.20".into()),
            certificate: FoundCertificate::Given(GoogleCertificate::Own {
                authority: authority(1),
            }),
            admits: Admission::Everyone,
            labels: labels(&[("env", "prod")]),
        }
    );
    let FoundCertificate::Given(shown) = &named(&found, "billing-db").certificate else {
        panic!("it has one");
    };
    // `==` does not look at it, and the human does.
    let fingerprint = &shown.authority().fingerprint;
    assert_eq!(*fingerprint, authority(1).fingerprint);
    let of = Some("reports".into());
    assert_eq!(
        named(&found, "reports-copy").kind,
        InstanceKind::Replica { of }
    );
    // Google itself says RUNNABLE.
    assert_eq!(named(&found, "loyalty-old").state, InstanceState::Stopped);
}

#[tokio::test]
async fn cloud_sql_says_how_each_one_can_be_reached_and_checked() {
    let google = FakeGoogle::new();
    google.change(|world| {
        let staging = world["sql"]["shop-staging"].as_object_mut().unwrap();
        let mut more = |from: &str, name: &str, change: &dyn Fn(&mut serde_json::Value)| {
            let mut instance = staging[from].clone();
            change(&mut instance);
            staging.insert(name.into(), instance);
        };
        more("shared-name", "new-kind", &|instance| {
            instance["settings"]["ipConfiguration"]["serverCaMode"] = "SOMETHING_NEW".into();
            instance["dnsName"] = json!(null);
        });
        more("shared-name", "many-names", &|instance| {
            instance["dnsName"] = json!(null);
            instance["dnsNames"] = json!([
                { "name": "all.example.com.", "dnsScope": "CLUSTER" },
                { "name": "one.example.com.", "dnsScope": "INSTANCE" },
            ]);
        });
        more("shared-name", "no-kind", &|instance| {
            instance["settings"]["ipConfiguration"] = json!({ "requireSsl": true });
        });
        more("shared-name", "both-settings", &|instance| {
            instance["settings"]["ipConfiguration"]["requireSsl"] = true.into();
        });
        more("shared-name", "odd", &|instance| {
            instance["instanceType"] = "ON_PREMISES_INSTANCE".into();
            instance["state"] = "FAILED".into();
        });
        more("shared-name", "unknown", &|instance| {
            instance["databaseVersion"] = "ORACLE_26".into();
        });
    });
    let found = list(&asked(&google), "shop-staging", CloudService::CloudSql)
        .await
        .unwrap();
    assert_eq!(found.not_postgres.unknown, 1);

    let shared = |dns_name: &str| {
        FoundCertificate::Given(GoogleCertificate::Shared {
            authority: authority(4),
            dns_name: dns_name.into(),
        })
    };
    let own = FoundCertificate::Given(GoogleCertificate::Own {
        authority: authority(4),
    });
    for (name, certificate) in [
        ("shared-name", shared("a1b2.c3d4.us-west1.sql.example.com")),
        ("many-names", shared("one.example.com")),
        ("shared-nameless", FoundCertificate::SharedWithoutName),
        ("new-kind", FoundCertificate::SharedWithoutName),
        ("no-kind", own),
        ("connectors-only", FoundCertificate::NotGiven),
    ] {
        assert_eq!(named(&found, name).certificate, certificate, "{name}");
    }
    for (name, why) in [
        ("shared-name", None),
        ("both-settings", None),
        ("connectors-only", Some(WhyProxy::OnlyConnectors)),
        ("client-certificate", Some(WhyProxy::OnlyClientCertificates)),
        ("no-kind", Some(WhyProxy::OnlyClientCertificates)),
        ("no-address", Some(WhyProxy::NoAddress)),
    ] {
        assert_eq!(named(&found, name).needs_proxy(), why, "{name}");
    }
    let old = named(&found, "shared-nameless");
    assert_eq!(old.version.as_deref(), Some("9.6"));
    let pool = &named(&found, "no-address").kind;
    assert_eq!(*pool, InstanceKind::ReadPool { nodes: Some(3) });
    let odd = named(&found, "odd");
    let kind = InstanceKind::Other("ON_PREMISES_INSTANCE".into());
    assert_eq!(
        (&odd.kind, &odd.state),
        (&kind, &InstanceState::Other("FAILED".into()))
    );
}

/// Each line of the table in the facts, and the errors of Cloud SQL in both forms: nobody here has seen a real one.
#[tokio::test]
async fn each_reason_is_told_apart() {
    for has_a_status in [false, true] {
        let google = FakeGoogle::new();
        google.change(|world| world["sql_errors_have_a_status"] = has_a_status.into());
        each_reason(&google, has_a_status).await;
    }
}

async fn each_reason(google: &FakeGoogle, has_a_status: bool) {
    use GoogleCase::*;
    let asked = asked(google);
    let denied = |command: &str, host: &str| {
        let said = format!(
            "Permission '{command}' denied on resource '//{host}.googleapis.com/projects/shop-prod' (or it may not exist)."
        );
        said
    };
    for (case, expected) in [
        (ApiOff, CloudRefusal::ApiOff),
        (UnknownProject, CloudRefusal::UnknownProject),
        (LoginExpired, CloudRefusal::LoginExpired),
        (LoginAgain, CloudRefusal::LoginExpired),
        (LoginRefused, CloudRefusal::LoginExpired),
        (TooManyRequests, CloudRefusal::TooManyRequests),
        (Unavailable, CloudRefusal::Unavailable),
        (NoNetwork, CloudRefusal::OutOfReach),
        // Its words ask the person to sign in, and that would not help.
        (NoNetworkForLogin, CloudRefusal::OutOfReach),
        (SilentServer, CloudRefusal::OutOfReach),
        (BrokenJson, CloudRefusal::NotUnderstood),
    ] {
        google.play("", case);
        let of = place("shop-prod");
        let billing = sql("shop-prod", "asia-southeast1", "billing-db");
        let (projects, alloy, sql, one) = tokio::join!(
            asked.projects(LINH),
            asked.instances(&of, CloudService::AlloyDb),
            asked.instances(&of, CloudService::CloudSql),
            asked.is_there(LINH, &billing),
        );
        // The fake plays it for `version` too, but gcloud was found before.
        if case != UnknownProject {
            assert_eq!(projects, Err(expected.clone()), "{case:?}");
        }
        assert_eq!(alloy, Err(expected.clone()), "{case:?}");
        // For one instance gcloud hides what Google has said.
        if case != ApiOff {
            assert_eq!(one, Err(expected.clone()), "{case:?}");
        }
        assert_eq!(sql, Err(expected), "{case:?}");
        google.works_again();
    }

    google.play("", NoPermission);
    let refused = async |project, service| match list(&asked, project, service).await {
        Err(CloudRefusal::NoPermission { said }) => said.to_string(),
        other => panic!("{other:?}"),
    };
    let alloy = refused("shop-prod", CloudService::AlloyDb).await;
    let expected = denied("alloydb.instances.list", "alloydb");
    assert_eq!(alloy, format!("PERMISSION_DENIED: {expected}"));
    let words = refused("shop-prod", CloudService::CloudSql).await;
    assert!(words.contains("does not have permission to access projects instance [shop-prod]"));
    let expected = match has_a_status {
        true => denied("cloudsql.instances.list", "sqladmin"),
        false => "The client is not authorized to make this request.".to_owned(),
    };
    assert!(words.ends_with(&expected), "{words}");

    google.play("", Page);
    let main = alloy_main();
    let of = place("shop-prod");
    for refusal in [
        asked
            .instances(&of, CloudService::AlloyDb)
            .await
            .map(|_| ()),
        asked
            .instances(&of, CloudService::CloudSql)
            .await
            .map(|_| ()),
        asked.is_there(LINH, &main).await.map(|_| ()),
        asked
            .is_there(LINH, &sql("shop-prod", "asia-southeast1", "billing-db"))
            .await
            .map(|_| ()),
    ] {
        let Err(CloudRefusal::Other { said }) = refusal else {
            panic!("{refusal:?}");
        };
        assert!(
            said.ends_with("<p>Project shop-prod not found.</p>\n</body></html>"),
            "{}",
            *said
        );
    }
    google.works_again();

    // Somebody else's login, and a project that is typed wrong.
    let mut of = place("shop-prod");
    of.account = "nobody@example.com".into();
    let nobody = asked.instances(&of, CloudService::CloudSql).await;
    assert_eq!(nobody, Err(CloudRefusal::LoginExpired));
    for service in [CloudService::AlloyDb, CloudService::CloudSql] {
        let nowhere = list(&asked, "nowhere", service).await;
        assert_eq!(nowhere, Err(CloudRefusal::UnknownProject));
    }
    assert!(google.switched_on().is_empty());
}

fn alloy_main() -> InstanceName {
    alloy("shop-prod", "asia-southeast1", "checkout", "checkout-main")
}

/// Somebody lets another project pay for what gcloud asks. Then Google looks there whether the API is on.
#[tokio::test]
async fn an_api_that_is_off_is_that_of_the_project_that_we_name() {
    let google = FakeGoogle::new();
    google.change(|world| world["settings"]["billing/quota_project"] = "shop-staging".into());
    google.play_in("shop-staging", "", GoogleCase::ApiOff);
    let asked = asked(&google);
    for service in [CloudService::AlloyDb, CloudService::CloudSql] {
        list(&asked, "shop-prod", service).await.unwrap();
        let off = list(&asked, "shop-staging", service).await;
        assert_eq!(off, Err(CloudRefusal::ApiOff));
    }
}

#[tokio::test]
async fn silence_ends_at_the_limit_with_a_command_to_try() {
    let google = FakeGoogle::new();
    let limit = Duration::from_secs(2);
    let asked = Arc::new(Google::new(Machine {
        list_takes: limit,
        ..machine(&google)
    }));
    asked.program(None).await.unwrap();
    google.play("sql instances list", GoogleCase::LeavesAChild);
    let waiting = Arc::clone(&asked);
    let found = tokio::spawn(async move {
        let of = place("shop-prod");
        waiting.instances(&of, CloudService::CloudSql).await
    });
    google.until_running(2, SOON).await.unwrap();
    let CloudRefusal::NoAnswer { after, command } = found.await.unwrap().unwrap_err() else {
        panic!("it was silent");
    };
    google
        .until_running(0, Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(after, limit);
    let expected = format!(
        "{} sql instances list --project=shop-prod --account={LINH} --format=json --quiet",
        google.program().display()
    );
    assert_eq!(*command, expected);
}

#[tokio::test]
async fn a_silent_region_is_named_by_alloydb_alone() {
    let google = FakeGoogle::new();
    for region in ["asia-southeast1", "europe-west9"] {
        google.silence(CloudService::AlloyDb, region);
        google.silence(CloudService::CloudSql, region);
    }
    // Somebody does not want to see any warnings in their terminal.
    google.change(|world| world["settings"]["verbosity"] = "error".into());
    let asked = asked(&google);
    let of = place("shop-prod");
    let alloy = asked.instances(&of, CloudService::AlloyDb).await.unwrap();
    assert_eq!(alloy.instances.len(), 1);
    let regions = vec!["asia-southeast1".into(), "europe-west9".into()];
    assert_eq!(alloy.silent, SilentRegions::Named(regions));
    let sql = asked.instances(&of, CloudService::CloudSql).await.unwrap();
    assert!(sql.instances.is_empty());
    assert_eq!(sql.silent, SilentRegions::NeverSaid);
}

/// "Every region has answered" is a promise. It takes that we have read everything, and understood it.
#[tokio::test]
async fn a_warning_that_nobody_can_read_leaves_the_regions_open() {
    let named = "WARNING: The following locations were unreachable: projects/p/locations/r9";
    let much = "i=0; while [ $i -lt 3000 ]; do echo 'WARNING: one hundred characters that say nothing about a region, \
        and there are many of them, so that is that.'; i=$((i+1)); done >&2";
    for (says, expected) in [
        (
            "echo 'WARNING: Something else.' >&2".to_owned(),
            SilentRegions::Named(vec![]),
        ),
        (
            format!("echo '{named}' >&2"),
            SilentRegions::Named(vec!["r9".into()]),
        ),
        (
            "echo 'WARNING: 2 locations are unreachable at the moment.' >&2".to_owned(),
            SilentRegions::NeverSaid,
        ),
        (
            format!("{much}; echo '{named}' >&2"),
            SilentRegions::NeverSaid,
        ),
    ] {
        let folder = Folder::new();
        let asked = Google::new(gcloud_that(&folder, &format!("{says}\necho '[]'")));
        let found = list(&asked, "shop-prod", CloudService::AlloyDb).await;
        assert_eq!(found.unwrap().silent, expected, "{says}");
    }
}

/// A computer that runs out of memory ends the largest program. What that had said may even look whole.
#[tokio::test]
async fn an_end_from_outside_is_no_answer() {
    let folder = Folder::new();
    let asked = Google::new(gcloud_that(&folder, "echo '[]'\nkill -KILL $$"));
    let refusal = list(&asked, "shop-prod", CloudService::CloudSql)
        .await
        .unwrap_err();
    let CloudRefusal::Other { said } = refusal else {
        panic!("{refusal:?}");
    };
    assert!(
        said.starts_with("Something on this computer ended gcloud. To see"),
        "{}",
        *said
    );
}

/// It may be anything, also what a wrapper of the company writes about its login.
#[tokio::test]
async fn what_is_no_error_of_gcloud_stays_out_of_sight() {
    let folder = Folder::new();
    let asked = Google::new(gcloud_that(
        &folder,
        "echo 'dyld: Symbol not found: _XML_x' >&2; exit 134",
    ));
    let program = folder.0.join("gcloud").display().to_string();
    let run = format!(
        "{program} sql instances list --project=shop-prod --account={LINH} --format=json --quiet"
    );
    let said = format!(
        "gcloud ended with code 134, and gave no error of its own. To see what it says, run: {run}"
    );
    let refusal = list(&asked, "shop-prod", CloudService::CloudSql).await;
    assert_eq!(refusal, Err(CloudRefusal::Other { said: said.into() }));
}

/// Each of them is a Python, and a computer has four to eight cores.
#[tokio::test]
async fn six_programs_run_at_once_and_the_others_wait() {
    let google = FakeGoogle::new();
    let asked = Arc::new(asked(&google));
    asked.program(None).await.unwrap();
    google.play("sql", GoogleCase::NeverAnswers);
    let mut waiting = tokio::task::JoinSet::new();
    for _ in 0..10 {
        let asked = Arc::clone(&asked);
        waiting.spawn(async move { list(&asked, "shop-prod", CloudService::CloudSql).await });
    }
    google.until_running(6, SOON).await.unwrap();
    let more = google.until_running(7, Duration::from_secs(1)).await;
    assert!(more.is_err());
    waiting.shutdown().await;
    google.until_running(0, SOON).await.unwrap();
}

/// What a person types for a project. Where gcloud then tells them to change their configuration, we do not.
#[tokio::test]
async fn a_project_that_is_none_is_refused_without_advice() {
    let google = FakeGoogle::new();
    let asked = asked(&google);
    let named =
        "The project property must be set to a valid project ID, not the project name [Shop Prod]";
    for (project, service, expected) in [
        ("Shop Prod", CloudService::AlloyDb, named),
        ("Shop Prod", CloudService::CloudSql, named),
        (
            "shop_prod",
            CloudService::CloudSql,
            "The project property must be set to a valid project ID, [shop_prod] is not a valid project ID.",
        ),
        (
            "",
            CloudService::CloudSql,
            "The project property is set to the empty string, which is invalid.",
        ),
        (
            "123456",
            CloudService::AlloyDb,
            "The value of ``--project'' flag was set to Project number.To use this command, set it to PROJECT ID instead.",
        ),
    ] {
        let said = Err(CloudRefusal::Other {
            said: expected.into(),
        });
        let refusal = list(&asked, project, service).await;
        assert_eq!(refusal, said, "{project:?} {refusal:?}");
    }
    let number = list(&asked, "123456", CloudService::CloudSql).await;
    assert_eq!(number, Err(CloudRefusal::UnknownProject));

    // Nobody is meant, and not the one who is active.
    assert_eq!(asked.projects("").await, Err(CloudRefusal::NoAccount));
    google.change(|world| world["accounts"] = json!({}));
    let nobody = list(&asked, "shop-prod", CloudService::CloudSql).await;
    assert_eq!(nobody, Err(CloudRefusal::LoginExpired));
}

/// Both win over the account that we name, wherever they stand, and their answer would be shown as that of the account.
#[tokio::test]
async fn the_account_that_we_name_answers_and_nobody_else() {
    for name in [
        "access_token",
        "access_token_file",
        "credential_file_override",
        "impersonate_service_account",
        "disable_credentials",
    ] {
        for place in ["environment", "shell", "file"] {
            let (google, folder) = (FakeGoogle::new(), Folder::new());
            let value = match name {
                "access_token" => format!("invented-for-{SOMEBODY}"),
                "access_token_file" => google.login_of(SOMEBODY, false).display().to_string(),
                "credential_file_override" => google.login_of(SOMEBODY, true).display().to_string(),
                "disable_credentials" => "true".to_owned(),
                _ => ROBOT.to_owned(),
            };
            let variable = format!("CLOUDSDK_AUTH_{}", name.to_uppercase());
            let mut with = machine(&google);
            match place {
                "environment" => {
                    with.environment.insert(variable.into(), value.into());
                }
                "shell" => with.shell = shell(&folder, &format!("export {variable}='{value}'")),
                _ => google.change(|world| {
                    world["settings"][format!("auth/{name}")] = value.into();
                }),
            }
            let asked = Google::new(with);
            asked.projects(LINH).await.unwrap();
            for service in [CloudService::AlloyDb, CloudService::CloudSql] {
                list(&asked, "shop-prod", service).await.unwrap();
            }
            assert_eq!(google.askers(), [LINH; 4], "{name} in the {place}");

            // And an account without a login does not borrow one.
            let refusal = asked.projects("nobody@example.com").await;
            assert_eq!(
                refusal,
                Err(CloudRefusal::LoginExpired),
                "{name} in the {place}"
            );
            assert_eq!(google.askers().len(), 4, "{name} in the {place}");
        }
    }
}

/// In their terminal the same command works, because gcloud acts as another account there.
#[tokio::test]
async fn whoever_lets_gcloud_act_as_another_account_hears_that_we_did_not() {
    let sentence =
        format!("gcloud is set to act as {ROBOT}. Tandem does not do that, and asked as {LINH}.");
    for place in ["environment", "shell", "file", "nowhere", "empty", "broken"] {
        let (google, folder) = (FakeGoogle::new(), Folder::new());
        google.play("sql", GoogleCase::NoPermission);
        let mut with = machine(&google);
        let chain = format!("first@shop-prod.iam.gserviceaccount.com, {ROBOT}");
        let variable = "CLOUDSDK_AUTH_IMPERSONATE_SERVICE_ACCOUNT";
        let in_file = || {
            google.change(|world| {
                world["settings"]["auth/impersonate_service_account"] = chain.clone().into();
            });
        };
        match place {
            "environment" => {
                with.environment.insert(variable.into(), ROBOT.into());
            }
            "shell" => with.shell = shell(&folder, &format!("export {variable}='{chain}'")),
            "file" => in_file(),
            // The person has it in the file, and has switched it off for this terminal.
            "empty" => {
                in_file();
                with.environment.insert(variable.into(), "".into());
            }
            "broken" => google.play("config", GoogleCase::BrokenJson),
            _ => {}
        }
        let asked = Google::new(with);
        let refusal = list(&asked, "shop-prod", CloudService::CloudSql).await;
        let Err(CloudRefusal::NoPermission { said }) = refusal else {
            panic!("{refusal:?}");
        };
        let unknown = list(&asked, "nowhere", CloudService::AlloyDb)
            .await
            .unwrap_err();
        let plain = "The client is not authorized to make this request.";
        match place {
            "nowhere" | "empty" => {
                assert!(said.ends_with(plain), "{place}: {}", *said);
                assert_eq!(unknown, CloudRefusal::UnknownProject);
                continue;
            }
            "broken" => {
                let not_known = "Whether gcloud is set to act as another account is not known. Tandem does not do that";
                assert!(said.contains(not_known), "{place}: {}", *said);
            }
            _ => {
                assert!(
                    said.ends_with(&format!("{plain} {sentence}")),
                    "{place}: {}",
                    *said
                );
                let said = format!(
                    "Google does not know the project nowhere, or {LINH} has no role in it. {sentence}"
                );
                assert_eq!(unknown, CloudRefusal::Other { said: said.into() });
            }
        }
    }
}

/// Somebody has looked for a fault, and has left everything switched on.
#[tokio::test]
async fn what_the_person_lets_gcloud_say_changes_nothing() {
    let google = FakeGoogle::new();
    google.silence(CloudService::AlloyDb, "asia-southeast2");
    google.play("sql", GoogleCase::NoPermission);
    let asked = asked(&google);
    let everything = async || {
        let alloy = list(&asked, "shop-prod", CloudService::AlloyDb).await;
        (
            alloy,
            list(&asked, "shop-prod", CloudService::CloudSql).await,
        )
    };
    let before = everything().await;
    let (Ok(found), Err(CloudRefusal::NoPermission { .. })) = &before else {
        panic!("{before:?}");
    };
    assert_eq!(
        found.silent,
        SilentRegions::Named(vec!["asia-southeast2".into()])
    );
    for settings in [
        json!({ "console_log_format": "detailed" }),
        json!({ "show_structured_logs": "always" }),
        json!({ "show_structured_logs": "always", "log_http": "true", "log_http_redact_token": "false" }),
        json!({ "verbosity": "none", "user_output_enabled": "false" }),
        // With this one the first answer alone would take two minutes.
        json!({ "disable_command_lazy_loading": "true" }),
    ] {
        google.change(|world| world["settings"] = settings.clone());
        assert_eq!(everything().await, before, "{settings}");
    }
}

#[tokio::test]
async fn only_not_found_says_that_an_instance_is_gone() {
    for has_a_status in [false, true] {
        let google = FakeGoogle::new();
        google.change(|world| world["sql_errors_have_a_status"] = has_a_status.into());
        only_not_found(&google).await;
    }
}

async fn only_not_found(google: &FakeGoogle) {
    use GoogleCase::*;
    let asked = asked(google);
    let names = |instance: &str| {
        let region = "asia-southeast1";
        [
            alloy("shop-prod", region, "checkout", instance),
            sql("shop-prod", region, instance),
        ]
    };
    for name in names("gone") {
        assert_eq!(asked.is_there(LINH, &name).await, Ok(Presence::NotFound));
    }
    let with_its_cluster = alloy("shop-prod", "asia-southeast1", "gone", "checkout-main");
    let answer = asked.is_there(LINH, &with_its_cluster).await;
    assert_eq!(answer, Ok(Presence::NotFound));
    let [main, billing] = [&names("checkout-main")[0], &names("billing-db")[1]];
    for name in [main, billing] {
        assert_eq!(asked.is_there(LINH, name).await, Ok(Presence::There));
        for case in [
            ApiOff,
            NoPermission,
            UnknownProject,
            LoginExpired,
            LoginRefused,
            TooManyRequests,
            Unavailable,
            Page,
            NoNetwork,
            NoNetworkForLogin,
            SilentServer,
            BrokenJson,
        ] {
            google.play("", case);
            let answer = asked.is_there(LINH, name).await;
            assert!(answer.is_err(), "{name:?} {case:?}: {answer:?}");
            google.works_again();
        }
    }
    google.silence(CloudService::AlloyDb, "asia-southeast1");
    google.silence(CloudService::CloudSql, "asia-southeast1");
    for name in [main, billing] {
        let answer = asked.is_there(LINH, name).await;
        assert_eq!(answer, Err(CloudRefusal::Unavailable));
    }
    // A project that is gone does not say so of its instances.
    let elsewhere = sql("nowhere", "asia-southeast1", "billing-db");
    let answer = asked.is_there(LINH, &elsewhere).await;
    assert_eq!(answer, Err(CloudRefusal::UnknownProject));
}

/// AlloyDB names what is missing. Cloud SQL has one sentence, and no name in it.
#[tokio::test]
async fn gone_is_only_what_google_calls_by_its_name() {
    let (main, billing) = (
        alloy("shop-prod", "r1", "c1", "i1"),
        sql("shop-prod", "r1", "billing-db"),
    );
    let path = "projects/shop-prod/locations/r1/clusters/c1/instances/i1";
    let of_alloy = |text: &str| format!("ERROR: (gcloud.alloydb.instances.describe) {text}");
    let of_sql = |text: &str| format!("ERROR: (gcloud.sql.instances.describe) {text}");
    let gone = "NOT_FOUND: The Cloud SQL instance does not exist.";
    let without_status = "HTTPError 404: The Cloud SQL instance does not exist.";
    let of_cluster = |of: &str| {
        format!("NOT_FOUND: Resource 'projects/shop-prod/locations/r1/clusters/{of}' was not found")
    };
    for (name, words, is_gone) in [
        (
            &main,
            of_alloy(&format!("NOT_FOUND: Resource '{path}' was not found")),
            true,
        ),
        (
            &main,
            of_alloy(&format!("NOT_FOUND: Resource '{path}-2' was not found")),
            false,
        ),
        (
            &main,
            of_alloy(&format!(
                "NOT_FOUND: Resource '{path}/users/u' was not found"
            )),
            false,
        ),
        (
            &main,
            of_alloy(&format!(
                "NOT_FOUND: Resource '{}' was not found",
                path.replace("r1", "r2")
            )),
            false,
        ),
        (
            &main,
            of_alloy(&format!(
                "NOT_FOUND: Resource '{}' was not found",
                path.replace("prod", "test")
            )),
            false,
        ),
        (&main, of_alloy(&of_cluster("c1")), true),
        (&main, of_alloy(&of_cluster("c1-2")), false),
        (&main, of_alloy(&of_cluster("c1/backups/b")), false),
        (&main, of_alloy(&of_cluster("c1/instances/i1-2")), false),
        // Only a page can look like this, as AlloyDB sends a status.
        (
            &main,
            of_alloy(&format!(
                "HTTPError 404: The requested URL /v1/{path} was not found on this server."
            )),
            false,
        ),
        (
            &main,
            of_alloy("NOT_FOUND: The instance i1 was not found"),
            false,
        ),
        (
            &main,
            of_alloy(&format!("Resource '{path}' was not found")),
            false,
        ),
        (&main, of_alloy(gone), false),
        (
            &main,
            format!("python3: not found: NOT_FOUND {path}"),
            false,
        ),
        (&billing, of_sql(gone), true),
        (&billing, of_sql(without_status), true),
        (
            &billing,
            of_sql(&format!(
                "{without_status} This command is authenticated as {LINH} which is the active"
            )),
            true,
        ),
        (
            &billing,
            of_sql("HTTPError 404: <html>The Cloud SQL instance does not exist.</html>"),
            false,
        ),
        (
            &billing,
            of_sql(&format!("{without_status}\nAnd something else.")),
            false,
        ),
        (
            &billing,
            of_sql("HTTPError 400: The Cloud SQL instance does not exist."),
            false,
        ),
        (
            &billing,
            format!("ERROR: (gcloud.sql.instances.list) {without_status}"),
            false,
        ),
        (
            &billing,
            of_sql(&format!(
                "{gone} This command is authenticated as {LINH} which is the active"
            )),
            true,
        ),
        (
            &billing,
            of_sql("The Cloud SQL instance does not exist."),
            false,
        ),
        (
            &billing,
            of_sql("NOT_FOUND: The Cloud SQL instance does not exist in this region."),
            false,
        ),
        (&billing, of_sql("NOT_FOUND: Something else."), false),
        (
            &billing,
            format!("ERROR: (gcloud.sql.instances.list) {gone}"),
            false,
        ),
        (&billing, format!("WARNING: {gone}"), false),
        (&billing, "Symbol not found: _XML_x".to_owned(), false),
    ] {
        let folder = Folder::new();
        let asked = Google::new(gcloud_that(
            &folder,
            &format!("echo \"{words}\" >&2; exit 1"),
        ));
        let answer = asked.is_there(LINH, name).await;
        match is_gone {
            true => assert_eq!(answer, Ok(Presence::NotFound), "{words}"),
            false => assert!(
                matches!(answer, Err(CloudRefusal::Other { .. })),
                "{words}: {answer:?}"
            ),
        }
    }
}

#[tokio::test]
async fn an_answer_about_another_instance_is_none() {
    let (main, billing) = (
        alloy("shop-prod", "r1", "c1", "i1"),
        sql("shop-prod", "r1", "billing-db"),
    );
    let row = |path: &str| json!({ "name": path, "region": "r1" });
    let not_understood = Err(CloudRefusal::NotUnderstood);
    let elsewhere = CloudRefusal::Other {
        said: "Google has this name in r2, and not in r1.".into(),
    };
    for (name, row, expected) in [
        (
            &main,
            row("projects/shop-prod/locations/r1/clusters/c1/instances/i1"),
            Ok(Presence::There),
        ),
        // The number of the project, which Google uses in other places.
        (
            &main,
            row("projects/1000/locations/r1/clusters/c1/instances/i1"),
            Ok(Presence::There),
        ),
        (
            &main,
            row("projects/shop-test/locations/r1/clusters/c1/instances/i1"),
            not_understood.clone(),
        ),
        (
            &main,
            row("projects/shop-prod/locations/r2/clusters/c1/instances/i1"),
            not_understood.clone(),
        ),
        (
            &main,
            row("projects/shop-prod/locations/r1/clusters/c2/instances/i1"),
            not_understood.clone(),
        ),
        (
            &main,
            row("projects/shop-prod/locations/r1/clusters/c1/instances/i2"),
            not_understood.clone(),
        ),
        (&main, row("i1"), not_understood.clone()),
        (&billing, row("billing-db"), Ok(Presence::There)),
        (&billing, row("billing-db-2"), not_understood.clone()),
        (
            &billing,
            row("projects/other/instances/billing-db"),
            not_understood.clone(),
        ),
        (&billing, json!({ "name": "billing-db" }), not_understood),
        (
            &billing,
            json!({ "name": "billing-db", "region": "r2" }),
            Err(elsewhere),
        ),
    ] {
        let folder = Folder::new();
        let asked = Google::new(gcloud_that(&folder, &format!("echo '{row}'")));
        assert_eq!(asked.is_there(LINH, name).await, expected, "{row}");
    }
}

/// It comes from a file that somebody else may have written.
#[tokio::test]
async fn a_name_is_never_an_option_or_a_path() {
    let google = FakeGoogle::new();
    let asked = asked(&google);
    asked.program(None).await.unwrap();
    let calls = google.calls().len();
    for name in [
        "--impersonate-service-account=somebody@example.com",
        "-q",
        "projects/other/instances/billing-db",
        "https://sqladmin.googleapis.com/v1/projects/other/instances/billing-db",
        "two words",
        "x/../../../../../shop-prod/locations/r/clusters/c",
        "..",
        // gcloud takes it for every one.
        "-",
        "billing-db-",
        "billing-DB",
        "billing_db",
        "billing-db\n",
        "1billing",
        "",
    ] {
        for name in [
            sql("shop-prod", "r", name),
            sql("shop-prod", name, "billing-db"),
            alloy("shop-prod", "r", "c", name),
            alloy("shop-prod", "r", name, "i"),
            alloy("shop-prod", name, "c", "i"),
        ] {
            let answer = asked.is_there(LINH, &name).await;
            assert!(
                matches!(answer, Err(CloudRefusal::Other { .. })),
                "{name:?}"
            );
        }
    }
    for project in [
        "--account=somebody@example.com",
        "shop prod",
        "shop-prod/locations/r/clusters/c/instances/i",
        "..",
        "-",
        "",
        "Shop",
        "example.com:",
        ":shop",
        "a/b:shop",
        "example..com:shop",
    ] {
        for name in [
            sql(project, "r", "billing-db"),
            alloy(project, "r", "c", "i"),
        ] {
            let answer = asked.is_there(LINH, &name).await;
            assert!(
                matches!(answer, Err(CloudRefusal::Other { .. })),
                "{project:?}"
            );
        }
    }
    assert_eq!(google.calls().len(), calls);

    // The old projects of a company have its domain before their name.
    for project in ["example.com:shop", "1shop", "123456"] {
        let name = sql(project, "r", "billing-db");
        let answer = asked.is_there(LINH, &name).await;
        assert_eq!(answer, Err(CloudRefusal::UnknownProject), "{project}");
    }
    assert!(google.calls().len() > calls);
}

#[tokio::test]
async fn only_known_calls_are_made_and_each_one_has_its_locks() {
    let google = FakeGoogle::new();
    google.play("sql", GoogleCase::ApiOff);
    google.play_in("shop-staging", "alloydb", GoogleCase::NoPermission);
    let asked = asked(&google);
    asked.accounts().await.unwrap();
    asked.projects(LINH).await.unwrap();
    let main = alloy("shop-prod", "asia-southeast1", "checkout", "checkout-main");
    asked.is_there(LINH, &main).await.unwrap();
    let billing = sql("shop-prod", "asia-southeast1", "billing-db");
    asked.is_there(LINH, &billing).await.unwrap_err();
    for project in ["shop-prod", "shop-staging"] {
        for service in [CloudService::AlloyDb, CloudService::CloudSql] {
            let _ = list(&asked, project, service).await;
        }
    }

    let mut commands = Vec::new();
    for call in google.calls() {
        let command = call.command();
        let about = command.split(' ').take(3).collect::<Vec<_>>().join(" ");
        assert_eq!(call.input, GoogleInput::Nothing, "{call:?}");
        assert!(call.arguments.contains(&"--quiet".into()), "{call:?}");
        for (lock, value) in LOCKS {
            assert_eq!(call.environment[lock], value, "{call:?}");
        }
        let asks_nobody = [
            "version",
            "auth list",
            "config get auth/impersonate_service_account",
        ];
        let has_account = !asks_nobody.contains(&&*about);
        assert_eq!(
            call.option("account"),
            has_account.then_some(LINH),
            "{call:?}"
        );
        let has_project = has_account && about != "projects list";
        assert_eq!(call.option("project").is_some(), has_project, "{call:?}");
        commands.push(about);
    }
    commands.sort();
    commands.dedup();
    assert_eq!(
        commands,
        [
            "alloydb clusters list",
            "alloydb instances describe",
            "alloydb instances list",
            "auth list",
            "config get auth/impersonate_service_account",
            "projects list",
            "sql instances describe",
            "sql instances list",
            "version",
        ]
    );
    assert!(google.switched_on().is_empty());
}

/// Three windows ask at once, and gcloud is not there. The shell hangs, and costs its time once.
#[tokio::test]
async fn nobody_looks_for_gcloud_twice_at_once() {
    let (google, folder) = (FakeGoogle::new(), crate::Folder::new());
    let at = folder.0.display();
    let missing = Google::new(Machine {
        shell: crate::shell(&folder, &format!("echo x >> '{at}/asked'; sleep 600")),
        shell_takes: Duration::from_secs(1),
        folders: Vec::new(),
        ..machine(&google)
    });
    let (one, two, three) = tokio::join!(
        missing.accounts(),
        missing.projects(LINH),
        missing.accounts()
    );
    for refusal in [one.unwrap_err(), two.unwrap_err(), three.unwrap_err()] {
        assert!(matches!(refusal, CloudRefusal::NoProgram { .. }));
    }
    assert_eq!(folder.read("asked").lines().count(), 1);

    let asked = asked(&google);
    let (one, two) = tokio::join!(asked.accounts(), asked.projects(LINH));
    assert!(one.is_ok() && two.is_ok());
    let versions = google.calls();
    let versions = versions.iter().filter(|call| call.command() == "version");
    assert_eq!(versions.count(), 1);
}

#[tokio::test]
async fn a_chosen_file_that_does_not_work_stands_in_the_way_of_every_call() {
    let google = FakeGoogle::new();
    let asked = asked(&google);
    let missing = std::path::Path::new("/nonexistent/gcloud");
    asked.program(Some(missing)).await.unwrap_err();
    let refusal = asked.accounts().await.unwrap_err();
    let expected = CloudRefusal::ChosenProgram {
        path: missing.to_owned().into(),
        exists: false,
        said: "No such file or directory (os error 2)".into(),
    };
    assert_eq!(refusal, expected);
    assert!(google.calls().is_empty());
}

/// An update puts it into another folder while Tandem runs.
#[tokio::test]
async fn a_gcloud_that_moves_is_found_again() {
    let (google, folder) = (FakeGoogle::new(), crate::Folder::new());
    let (old, new) = (folder.0.join("old"), folder.0.join("new"));
    for place in [&old, &new] {
        std::fs::create_dir(place).unwrap();
    }
    std::os::unix::fs::symlink(google.program(), old.join("gcloud")).unwrap();
    let asked = Google::new(Machine {
        folders: vec![old.clone(), new.clone()],
        ..machine(&google)
    });
    asked.accounts().await.unwrap();
    std::fs::rename(old.join("gcloud"), new.join("gcloud")).unwrap();
    assert_eq!(asked.accounts().await.unwrap().len(), 2);
    std::fs::remove_file(new.join("gcloud")).unwrap();
    let refusal = asked.accounts().await.unwrap_err();
    assert!(
        matches!(refusal, CloudRefusal::NoProgram { .. }),
        "{refusal:?}"
    );
}
