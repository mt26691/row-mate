//! By the column: its name, a rule by hand, where its values come from, or that nobody knows.

use tandem_core::*;
use tandem_policy::{AgentValue, Gate, for_agent, text_for_agent};

fn column(number: u32, name: &str) -> ColumnRef {
    ColumnRef {
        relation: RelationRef {
            number: Some(1),
            schema: Some("public".into()),
            name: "customers".into(),
        },
        number: Some(number),
        name: name.into(),
    }
}

fn origins(names: &[&str]) -> Origins {
    let numbered = names.iter().zip(1..);
    let origins = numbered.map(|(name, number)| Origin::Column(column(number, name)));
    origins.collect()
}

fn key(key: Option<&str>) -> Origins {
    let key = key.map(Into::into);
    Origins::from([Origin::JsonKey { column: None, key }])
}

fn agent() -> Actor {
    Actor::Agent {
        client: ClientId::new(1),
        label: "an agent".into(),
    }
}

fn facts(outputs: Outputs) -> StatementFacts {
    StatementFacts {
        class: StatementClass::Read,
        unknown: [].into(),
        outputs,
        ..StatementFacts::not_known(UnknownPart::Tree)
    }
}

fn plan(facts: &StatementFacts) -> MaskPlan {
    match Gate.check(&Actor::Human, &SourcePolicy::at_first(), facts) {
        Verdict::Allow(plan) => plan,
        other => panic!("{other:?}"),
    }
}

fn left(value: Option<&str>, column: &ColumnMask) -> Option<String> {
    let left = for_agent(value, column, &NameRule::default());
    left.map(|value| value.into_string())
}

#[test]
fn no_mode_lets_an_agent_run_anything() {
    let clean = facts(Outputs::Columns(vec![Output::Clean]));
    for (mode, reason) in [
        (AgentMode::Off, Reason::NoSuchThing),
        (AgentMode::Draft, Reason::Mode(AgentMode::Draft)),
        (AgentMode::Read, Reason::NotBuilt),
        (AgentMode::WriteWithApproval, Reason::NotBuilt),
    ] {
        let policy = SourcePolicy {
            mode,
            for_production: true,
            ..SourcePolicy::at_first()
        };
        let verdict = Gate.check(&agent(), &policy, &clean);
        assert_eq!(verdict, Verdict::Deny(reason));
    }
}

#[test]
fn what_is_known_of_a_column_says_what_agents_get_of_it() {
    let email = origins(&["email"]);
    let outputs = Outputs::Columns(vec![
        Output::Clean,
        Output::Plain(email.clone()),
        Output::Made(email.clone()),
        Output::Json(email.clone()),
        Output::Unknown,
    ]);
    let plan = plan(&facts(outputs));
    let expected = [
        ColumnMask::Open,
        ColumnMask::Masked(email.clone()),
        ColumnMask::Made(email.clone()),
        ColumnMask::Json(email),
        ColumnMask::NotKnown,
    ];
    for (at, expected) in expected.iter().enumerate() {
        assert_eq!(plan.column(at, 5), expected);
        // Nobody knows which is which.
        assert_eq!(plan.column(at, 6), &ColumnMask::NotKnown);
    }
}

#[test]
fn a_statement_that_nobody_could_follow_has_no_open_column() {
    let not_known = StatementFacts::not_known(UnknownPart::Tree);
    assert_eq!(plan(&not_known), MaskPlan::Everything);
    // Somebody lists columns all the same.
    let contradiction = StatementFacts {
        outputs: Outputs::Columns(vec![Output::Clean]),
        ..not_known
    };
    assert_eq!(plan(&contradiction), MaskPlan::Everything);
}

#[test]
fn a_hidden_column_says_what_it_was_and_nothing_else() {
    for (origins, expected) in [
        (origins(&["email"]), "[masked:email]"),
        (origins(&["work_emails"]), "[masked:email]"),
        (origins(&["Mật khẩu"]), "[masked:matkhau]"),
        // By hand, or because it had another name.
        (origins(&["salary"]), "[masked:salary]"),
        (origins(&["lương_tháng"]), "[masked:lương_tháng]"),
        // From both halves of a UNION.
        (origins(&["email", "work_email"]), "[masked:email]"),
        (origins(&["email", "phone"]), "[masked]"),
        (origins(&["email", "salary"]), "[masked]"),
        // The name comes from the database, and ours have to look different.
        (origins(&["salary] and [more"]), "[masked]"),
        (origins(&["a\nb"]), "[masked]"),
        (origins(&[&"long".repeat(40)]), "[masked]"),
        (origins(&[""]), "[masked]"),
        (key(Some("customerEmail")), "[masked:email]"),
        (key(None), "[masked]"),
        (Origins::new(), "[masked]"),
    ] {
        for column in [
            ColumnMask::Masked(origins.clone()),
            ColumnMask::Made(origins),
        ] {
            // `NULL` says that somebody has no email.
            for value in [Some("zq-marker"), Some(""), None] {
                assert_eq!(left(value, &column).as_deref(), Some(expected));
            }
        }
    }
    for value in [Some("zq-marker"), Some(""), None] {
        let not_known = left(value, &ColumnMask::NotKnown);
        assert_eq!(not_known.as_deref(), Some("[masked]"));
    }
}

/// Unmasked by hand, or never masked.
#[test]
fn an_open_column_leaves_as_it_is_except_for_what_gives_itself_away() {
    let json = ColumnMask::Json(Origins::new());
    for column in [&ColumnMask::Open, &json] {
        for value in [
            "",
            " ",
            "NULL",
            "paid",
            "4.50",
            "Nguyễn Văn An",
            "1, 2 and 3",
        ] {
            assert_eq!(left(Some(value), column).as_deref(), Some(value));
        }
        assert_eq!(left(None, column), None);
        let email = left(Some("write to anna@example.com"), column);
        assert_eq!(email.as_deref(), Some("write to [masked:email]"));
    }
}

/// Otherwise an agent would change it in the wrong place.
#[test]
fn the_text_of_a_tab_stays_as_it_was_typed() {
    let text = "SELECT id FROM customers WHERE email = 'anna@example.com'";
    let tab = Tab {
        id: TabId::new(1),
        source: SourceId::new(2),
        title: None,
        from_text: None,
        side: Side::Left,
        text: text.into(),
        revision: Revision::new(1),
        run: None,
        no_run: NoRun::Never,
        opened_by: None,
    };
    assert_eq!(AgentValue::of_tab(&tab).as_str(), text);
}

#[test]
fn a_text_from_elsewhere_is_looked_into_as_well() {
    let text = "invalid input syntax for type integer: \"anna@example.com\"";
    let left = text_for_agent(text, &NameRule::default());
    let expected = "invalid input syntax for type integer: \"[masked:email]\"";
    assert_eq!(left.as_str(), expected);
    assert_eq!(format!("{left:?}"), "[value]");
}
