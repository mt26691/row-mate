use tandem_core::{
    Actor, AgentMode, MaskPlan, PolicyGate, Reason, SourcePolicy, StatementFacts, Verdict,
};

/// The rules of `SECURITY.md`, as far as they are built.
#[derive(Clone, Copy, Debug)]
pub struct Gate;

impl PolicyGate for Gate {
    /// T302 reads the facts of what the human ran and says which columns are masked. Until then all of them are. In S3 no
    /// mode lets an agent run anything, and S5 brings the first one that does.
    fn check(&self, actor: &Actor, source: &SourcePolicy, _: &StatementFacts) -> Verdict {
        match actor {
            Actor::Human | Actor::System => Verdict::Allow(MaskPlan::Everything),
            Actor::Agent { .. } => Verdict::Deny(match source.mode {
                AgentMode::Off => Reason::NoSuchThing,
                mode @ AgentMode::Draft => Reason::Mode(mode),
                AgentMode::Read | AgentMode::WriteWithApproval => Reason::NotBuilt,
            }),
        }
    }
}
