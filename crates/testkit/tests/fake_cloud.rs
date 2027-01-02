//! What a test can make the fake Google do, and that it keeps to what is written at `Cloud`.
#![cfg(test)]

use std::path::Path;
use std::time::Duration;

use tandem_connector_api::{
    Cloud, CloudAccount, CloudPlace, CloudRefusal, CloudService, InstanceName, Presence,
    ProgramFound, SilentRegions,
};
use tandem_testkit::{
    CloudCall, CloudQuestion, FakeCloud, Gate, alloy_db, cloud_sql, found, project, script,
};
use tokio::time::timeout;

const LINH: &str = "linh@example.com";

fn place(project: &str) -> CloudPlace {
    CloudPlace {
        account: LINH.into(),
        project: project.into(),
    }
}

#[tokio::test]
async fn one_service_refuses_and_the_other_one_answers() {
    let fake = FakeCloud::new();
    let billing = cloud_sql("shop-prod", "billing-db");
    fake.set_instances(
        "shop-prod",
        found(CloudService::CloudSql, vec![billing.clone()]),
    );
    let alloy = CloudQuestion::Instances(CloudService::AlloyDb);
    fake.refuse(alloy, CloudRefusal::ApiOff);

    let place = place("shop-prod");
    let (refused, listed) = tokio::join!(
        fake.instances(&place, CloudService::AlloyDb),
        fake.instances(&place, CloudService::CloudSql),
    );
    assert_eq!(refused, Err(CloudRefusal::ApiOff));
    let listed = listed.unwrap();
    assert_eq!(listed.instances, [billing]);
    assert_eq!(listed.silent, SilentRegions::NeverSaid);

    fake.accept(alloy);
    let empty = fake.instances(&place, CloudService::AlloyDb).await.unwrap();
    assert_eq!(empty, found(CloudService::AlloyDb, Vec::new()));
    assert_eq!(
        fake.calls()[0],
        CloudCall::Instances {
            account: LINH.into(),
            project: "shop-prod".into(),
            service: CloudService::AlloyDb,
        }
    );
}

#[tokio::test]
async fn a_short_list_does_not_say_that_an_instance_is_gone() {
    let fake = FakeCloud::new();
    let [listed, silent, gone] =
        ["listed", "silent", "gone"].map(|name| cloud_sql("shop-prod", name));
    fake.set_instances(
        "shop-prod",
        found(CloudService::CloudSql, vec![listed.clone()]),
    );
    fake.set_unlisted(silent.name.clone());

    let ask = async |name: &InstanceName| fake.is_there(LINH, name).await;
    assert_eq!(ask(&listed.name).await, Ok(Presence::There));
    assert_eq!(ask(&silent.name).await, Ok(Presence::There));
    assert_eq!(ask(&gone.name).await, Ok(Presence::NotFound));

    // Nobody knows, which is neither of the two.
    fake.refuse(CloudQuestion::IsThere, CloudRefusal::OutOfReach);
    assert_eq!(ask(&gone.name).await, Err(CloudRefusal::OutOfReach));
}

#[tokio::test]
async fn a_dropped_call_runs_no_longer() {
    let (fake, gate) = (FakeCloud::new(), Gate::new());
    fake.on(CloudQuestion::Projects, script().hold(&gate));
    let waiting = tokio::spawn({
        let fake = fake.clone();
        async move { fake.projects(LINH).await }
    });
    gate.reached().await;
    assert_eq!(fake.running(), 1);

    waiting.abort();
    assert!(waiting.await.unwrap_err().is_cancelled());
    assert_eq!(fake.running(), 0);

    gate.open();
    let projects = fake.projects(LINH).await.unwrap();
    assert_eq!(projects, [project("shop-prod", "Shop production")]);
    assert_eq!(fake.calls().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn it_can_be_silent() {
    let fake = FakeCloud::new();
    fake.on(CloudQuestion::Accounts, script().hang());
    let hour = Duration::from_secs(3_600);
    assert!(timeout(hour, fake.accounts()).await.is_err());
}

#[tokio::test]
async fn accounts_and_projects_are_checked_as_google_does() {
    let fake = FakeCloud::new();
    let nobody = fake.projects("nobody@example.com").await;
    assert_eq!(nobody, Err(CloudRefusal::LoginExpired));
    let nowhere = fake
        .instances(&place("shop-prd"), CloudService::AlloyDb)
        .await;
    assert_eq!(nowhere, Err(CloudRefusal::UnknownProject));

    // A typed project works, although the list does not have it.
    fake.set_projects(Vec::new());
    let main = alloy_db("shop-data-eu", "checkout", "checkout-main");
    fake.set_instances("shop-data-eu", found(CloudService::AlloyDb, vec![main]));
    assert_eq!(fake.projects(LINH).await, Ok(Vec::new()));
    let typed = fake
        .instances(&place("shop-data-eu"), CloudService::AlloyDb)
        .await;
    assert_eq!(typed.unwrap().instances.len(), 1);

    fake.set_accounts(Vec::new());
    assert_eq!(fake.accounts().await, Err(CloudRefusal::NoAccount));
    assert_eq!(fake.projects("").await, Err(CloudRefusal::NoAccount));
    assert_eq!(fake.projects(LINH).await, Err(CloudRefusal::LoginExpired));
    fake.set_accounts(vec![CloudAccount {
        name: LINH.into(),
        is_active: false,
    }]);
    assert_eq!(fake.accounts().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_chosen_program_is_said_to_be_chosen() {
    let fake = FakeCloud::new();
    let found = fake.program(None).await.unwrap();
    assert_eq!(found.found, ProgramFound::LoginShell);
    let chosen = Path::new("/home/linh/sdk/bin/gcloud");
    let program = fake.program(Some(chosen)).await.unwrap();
    assert_eq!(
        (program.path.as_path(), program.found),
        (chosen, ProgramFound::Chosen)
    );
}

#[test]
#[should_panic(expected = "an instance of another service or project")]
fn an_instance_in_the_wrong_list_is_a_fault_of_the_test() {
    let billing = cloud_sql("shop-prod", "billing-db");
    FakeCloud::new().set_instances("shop-prod", found(CloudService::AlloyDb, vec![billing]));
}

#[test]
#[should_panic(expected = "use `FakeCloud::refuse`")]
fn rows_are_no_answer_of_google() {
    FakeCloud::new().on(CloudQuestion::Projects, script().rows(1));
}
