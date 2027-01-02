//! What agents get of the results that the human has loaded.

use std::sync::Arc;

use super::{Workspace, done, note, runs::changed};
use crate::{
    AgentMode, Applied, CheckOrder, Checked, Effect, PolicyGate, Rejection, ResultCheck, RunId,
    SourceId, StatementFacts,
};

impl Workspace {
    /// For a run that starts now.
    pub(super) fn first_check(&mut self, source: SourceId) -> ResultCheck {
        if self.agent_mode(source) == AgentMode::Off {
            ResultCheck::NotWanted
        } else {
            ResultCheck::UnderWay(self.next_order(source))
        }
    }

    pub(super) fn next_order(&mut self, source: SourceId) -> CheckOrder {
        self.orders += 1;
        CheckOrder {
            number: self.orders,
            masks: self.policy(source).masks.clone(),
        }
    }

    pub(super) fn check_result(&mut self, id: RunId) -> Result<Applied, Rejection> {
        let run = self.run(id).ok_or(Rejection::UnknownRun)?;
        let source = run.source;
        match run.check {
            ResultCheck::Failed if !run.evicted => {}
            ResultCheck::UnderWay(_) => return Ok(done(None, None)),
            _ => return Err(Rejection::TooLate),
        }
        self.usable(source)?;
        let mut applied = done(None, None);
        self.check_again(id, &mut applied);
        Ok(applied)
    }

    /// The masks are others now.
    pub(super) fn check_all_again(&mut self, source: SourceId, applied: &mut Applied) {
        if self.agent_mode(source) == AgentMode::Off {
            return;
        }
        let runs = self.runs.values().filter(|run| {
            run.source == source && !run.evicted && run.check != ResultCheck::NotWanted
        });
        for run in runs.map(|run| run.id).collect::<Vec<_>>() {
            self.check_again(run, applied);
        }
    }

    fn check_again(&mut self, id: RunId, applied: &mut Applied) {
        let Some(source) = self.run(id).map(|run| run.source) else {
            return;
        };
        let order = self.next_order(source);
        let source = self.source(source).cloned();
        if let Some((run, source)) = self.runs.get_mut(&id).zip(source) {
            Arc::make_mut(run).check = ResultCheck::UnderWay(order);
            note(applied, changed(run));
            applied.effects.push(Effect::CheckResult {
                run: run.clone(),
                source,
            });
        }
    }

    /// The source is off now. If it is not any more one day, the old results are still from before.
    pub(super) fn nobody_checks(&mut self, source: SourceId, applied: &mut Applied) {
        let runs = self
            .runs
            .values_mut()
            .filter(|run| run.source == source && run.check != ResultCheck::NotWanted);
        for run in runs {
            Arc::make_mut(run).check = ResultCheck::NotWanted;
            note(applied, changed(run));
        }
    }

    pub(super) fn result_checked(
        &mut self,
        id: RunId,
        order: u64,
        facts: Option<Box<StatementFacts>>,
        gate: &dyn PolicyGate,
    ) -> Result<Applied, Rejection> {
        let run = self.run(id).ok_or(Rejection::UnknownRun)?;
        match &run.check {
            ResultCheck::UnderWay(wanted) if wanted.number == order => {}
            _ => return Err(Rejection::TooLate),
        }
        let check = match facts {
            Some(facts) => {
                let verdict = gate.check(&run.actor, &self.policy(run.source), &facts);
                let masks = verdict.into_masks();
                ResultCheck::Done(Arc::new(Checked {
                    facts: *facts,
                    masks,
                }))
            }
            None => ResultCheck::Failed,
        };
        let run = self.runs.get_mut(&id).ok_or(Rejection::UnknownRun)?;
        Arc::make_mut(run).check = check;
        Ok(done([changed(run)], None))
    }
}
