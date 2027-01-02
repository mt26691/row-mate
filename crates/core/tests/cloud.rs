//! What an instance of Google is, and what of it never shows.
#![cfg(test)]

use std::collections::BTreeMap;
use std::time::Duration;

use tandem_core::*;

const MARKER: &str = "zq-marker";

fn alloy_db(instance: &str) -> InstanceName {
    InstanceName::AlloyDb {
        project: "shop-prod".into(),
        region: "asia-southeast1".into(),
        cluster: "checkout".into(),
        instance: instance.into(),
    }
}

fn link(name: InstanceName, id: Option<&str>) -> InstanceLink {
    InstanceLink {
        name,
        id: id.map(Into::into),
        way: Way::Private,
        certificate: None,
    }
}

fn found(private: Option<&str>, public: Option<&str>, admits: Admission) -> FoundInstance {
    FoundInstance {
        name: alloy_db("main"),
        id: Some("uid-1".into()),
        version: Some("16".into()),
        kind: InstanceKind::Primary,
        state: InstanceState::Running,
        private_address: private.map(Into::into),
        public_address: public.map(Into::into),
        certificate: FoundCertificate::NotGiven,
        admits,
        labels: BTreeMap::new().into(),
    }
}

#[test]
fn only_the_name_and_the_id_together_are_the_same_instance() {
    let (main, read) = (alloy_db("main"), alloy_db("read"));
    let in_cloud_sql = InstanceName::CloudSql {
        project: "shop-prod".into(),
        region: "asia-southeast1".into(),
        instance: "main".into(),
    };
    let id = |id: &str| Some(Hidden::<String>::from(id));
    for (what, name, now, expected) in [
        ("the same", &main, id("uid-1"), true),
        ("made again under its name", &main, id("uid-2"), false),
        ("another one of the cluster", &read, id("uid-1"), false),
        ("the other service", &in_cloud_sql, id("uid-1"), false),
        ("Google says no id any more", &main, None, false),
    ] {
        let source = link(main.clone(), Some("uid-1"));
        assert_eq!(
            source.is_same_instance(name, now.as_ref()),
            expected,
            "{what}"
        );
    }
    // Nobody knows, twice, is not the same.
    assert!(!link(main.clone(), None).is_same_instance(&main, None));
    // The way does not count.
    let by_hand = InstanceLink {
        way: Way::ByHand,
        ..link(main.clone(), Some("uid-1"))
    };
    assert!(by_hand.is_same_instance(&main, id("uid-1").as_ref()));
}

fn authority(certificate: &str, fingerprint: Option<&str>) -> Authority {
    Authority {
        certificate: certificate.into(),
        fingerprint: fingerprint.map(Into::into),
    }
}

#[test]
fn an_authority_is_another_one_only_if_its_certificate_is() {
    let before = GoogleCertificate::Own {
        authority: authority("PEM 1", Some("0a1b")),
    };
    let after = |certificate, fingerprint| GoogleCertificate::Own {
        authority: authority(certificate, fingerprint),
    };
    assert_eq!(before, after("PEM 1", None));
    assert_ne!(before, after("PEM 2", Some("0a1b")));
    assert_eq!(&*before.authority().certificate, "PEM 1");
}

#[test]
fn an_instance_says_why_it_needs_a_proxy() {
    use Admission::{Everyone, OnlyClientCertificates, OnlyConnectors};
    let (private, public) = (Some("10.20.0.5"), Some("203.0.113.20"));
    for (private, public, admits, expected) in [
        (private, None, Everyone, None),
        (None, public, Everyone, None),
        (None, None, Everyone, Some(WhyProxy::NoAddress)),
        // An address does not help there, and a missing one is not the reason.
        (
            private,
            public,
            OnlyConnectors,
            Some(WhyProxy::OnlyConnectors),
        ),
        (None, None, OnlyConnectors, Some(WhyProxy::OnlyConnectors)),
        (
            None,
            public,
            OnlyClientCertificates,
            Some(WhyProxy::OnlyClientCertificates),
        ),
    ] {
        let instance = found(private, public, admits);
        assert_eq!(instance.needs_proxy(), expected, "{admits:?}");
    }
}

/// A source is stored with its link, and a later version has to read it.
#[test]
fn a_link_is_the_same_after_it_was_stored() {
    let name = InstanceName::CloudSql {
        project: "shop-prod".into(),
        region: "asia-southeast1".into(),
        instance: "billing-db".into(),
    };
    let link = InstanceLink {
        certificate: Some(GoogleCertificate::Shared {
            authority: authority("PEM", Some("0a1b")),
            dns_name: "a1b2.example.com".into(),
        }),
        way: Way::Public,
        ..link(name, Some("2026-01-01T00:00:00Z"))
    };
    let stored = serde_json::to_value(&link).unwrap();
    assert_eq!(
        stored,
        serde_json::json!({
            "name": { "CloudSql": {
                "project": "shop-prod", "region": "asia-southeast1", "instance": "billing-db",
            } },
            "id": "2026-01-01T00:00:00Z",
            "way": "Public",
            "certificate": { "Shared": {
                "authority": { "certificate": "PEM", "fingerprint": "0a1b" },
                "dns_name": "a1b2.example.com",
            } },
        })
    );
    assert_eq!(
        serde_json::from_value::<InstanceLink>(stored).unwrap(),
        link
    );
}

#[test]
fn no_name_address_or_account_shows() {
    let names = [
        InstanceName::AlloyDb {
            project: MARKER.into(),
            region: MARKER.into(),
            cluster: MARKER.into(),
            instance: MARKER.into(),
        },
        InstanceName::CloudSql {
            project: MARKER.into(),
            region: MARKER.into(),
            instance: MARKER.into(),
        },
    ];
    let certificates = [
        GoogleCertificate::Own {
            authority: authority(MARKER, Some(MARKER)),
        },
        GoogleCertificate::Shared {
            authority: authority(MARKER, Some(MARKER)),
            dns_name: MARKER.into(),
        },
    ];
    let mut shown = Vec::new();
    for (name, certificate) in names.into_iter().zip(certificates) {
        shown.push(format!(
            "{:?}",
            InstanceLink {
                certificate: Some(certificate.clone()),
                ..link(name.clone(), Some(MARKER))
            }
        ));
        let instance = FoundInstance {
            name,
            id: Some(MARKER.into()),
            kind: InstanceKind::Replica {
                of: Some(MARKER.into()),
            },
            certificate: FoundCertificate::Given(certificate),
            labels: BTreeMap::from([(MARKER.to_owned(), MARKER.to_owned())]).into(),
            ..found(Some(MARKER), Some(MARKER), Admission::Everyone)
        };
        let answer = FoundInstances {
            instances: vec![instance],
            silent: SilentRegions::Named(vec![MARKER.into()]),
            not_postgres: NotPostgres::default(),
        };
        shown.push(format!("{answer:?}"));
    }
    for refusal in [
        CloudRefusal::NoProgram {
            searched: vec![
                Searched::Broken {
                    path: std::path::PathBuf::from(MARKER).into(),
                    said: MARKER.into(),
                },
                Searched::Folder {
                    path: std::path::PathBuf::from(MARKER).into(),
                    exists: true,
                },
            ],
        },
        CloudRefusal::ChosenProgram {
            path: std::path::PathBuf::from(MARKER).into(),
            exists: false,
            said: MARKER.into(),
        },
        CloudRefusal::NoPermission {
            said: MARKER.into(),
        },
        CloudRefusal::NoAnswer {
            after: Duration::from_secs(60),
            command: MARKER.into(),
        },
        CloudRefusal::Other {
            said: MARKER.into(),
        },
    ] {
        shown.push(format!("{refusal:?} {refusal}"));
    }
    for shown in shown {
        assert!(!shown.contains(MARKER), "{shown}");
        assert!(
            shown.contains("[hidden]"),
            "the test forgot the marker: {shown}"
        );
    }
}
