use tandem_core::{
    Actor, AgentMode, ColumnMask, MaskPlan, Output, Outputs, PolicyGate, Reason, SourcePolicy,
    StatementFacts, UnknownPart, Verdict,
};

/// The rules of `SECURITY.md`, as far as they are built.
#[derive(Clone, Copy, Debug)]
pub struct Gate;

impl PolicyGate for Gate {
    /// Nobody stops the human, so the answer for what they ran is what agents get of the result. In S3 no mode lets an
    /// agent run anything, and S5 brings the first one that does.
    fn check(&self, actor: &Actor, source: &SourcePolicy, facts: &StatementFacts) -> Verdict {
        match actor {
            Actor::Human | Actor::System => Verdict::Allow(plan(facts)),
            Actor::Agent { .. } => Verdict::Deny(match source.mode {
                AgentMode::Off => Reason::NoSuchThing,
                mode @ AgentMode::Draft => Reason::Mode(mode),
                AgentMode::Read | AgentMode::WriteWithApproval => Reason::NotBuilt,
            }),
        }
    }
}

/// Which columns the human has unmasked is in the facts already. They were made with the masks of the same moment.
fn plan(facts: &StatementFacts) -> MaskPlan {
    let outputs = match &facts.outputs {
        // Without a tree nobody can say anything about a column, whatever it says here.
        Outputs::Columns(outputs) if !facts.unknown.contains(&UnknownPart::Tree) => outputs,
        _ => return MaskPlan::Everything,
    };
    let columns = outputs.iter().map(|output| match output {
        Output::Clean => ColumnMask::Open,
        Output::Plain(origins) => ColumnMask::Masked(origins.clone()),
        Output::Made(origins) => ColumnMask::Made(origins.clone()),
        Output::Json(origins) => ColumnMask::Json(origins.clone()),
        Output::Unknown => ColumnMask::NotKnown,
    });
    MaskPlan::Columns(columns.collect())
}
