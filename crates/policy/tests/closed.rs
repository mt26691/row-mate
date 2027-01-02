//! What is not built yet refuses or masks. T302 replaces the parts of this that it builds.
#![cfg(test)]

use tandem_core::*;
use tandem_policy::{Gate, for_agent};

fn agent() -> Actor {
    Actor::Agent {
        client: ClientId::new(1),
        label: "an agent".into(),
    }
}

/// Even one that says that all is well.
fn facts() -> StatementFacts {
    StatementFacts {
        class: StatementClass::Read,
        unknown: [].into(),
        outputs: Outputs::Columns(vec![Output::Clean]),
        ..StatementFacts::not_known(UnknownPart::Tree)
    }
}

#[test]
fn no_mode_lets_an_agent_run_anything() {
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
        let verdict = Gate.check(&agent(), &policy, &facts());
        assert_eq!(verdict, Verdict::Deny(reason));
    }
}

#[test]
fn the_human_is_never_stopped_and_agents_get_nothing_of_it_yet() {
    let policy = SourcePolicy::at_first();
    for actor in [Actor::Human, Actor::System] {
        let verdict = Gate.check(&actor, &policy, &facts());
        assert_eq!(verdict, Verdict::Allow(MaskPlan::Everything));
    }
}

#[test]
fn no_value_leaves_before_somebody_looks_at_it() {
    let names = NameRule::default();
    let origins = Origins::new();
    for column in [
        ColumnMask::Open,
        ColumnMask::Json(origins.clone()),
        ColumnMask::Masked(origins.clone()),
        ColumnMask::Made(origins),
        ColumnMask::NotKnown,
    ] {
        for value in [Some("zq-marker"), Some(""), None] {
            let left = for_agent(value, &column, &names);
            assert_eq!(left.as_str(), "[masked]");
            assert_eq!(format!("{left:?}"), "[value]");
        }
    }
}
