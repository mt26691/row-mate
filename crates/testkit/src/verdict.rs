use tandem_core::{Actor, PolicyGate, SourcePolicy, StatementFacts, Verdict};

/// A gate that always says the same, whoever asks and whatever they want to run. For a test of what comes after the
/// verdict. Everybody else takes [`tandem_policy::Gate`], as the app does.
#[derive(Clone, Debug)]
pub struct FixedVerdict(pub Verdict);

impl PolicyGate for FixedVerdict {
    fn check(&self, _: &Actor, _: &SourcePolicy, _: &StatementFacts) -> Verdict {
        self.0.clone()
    }
}
