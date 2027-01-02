use std::sync::Arc;

use super::{Workspace, done, note, tab_mut};
use crate::{
    Applied, CancelReason, Effect, Event, Extent, Progress, Rejection, Reply, Run, RunEnd, RunId,
    RunState, RunTarget, SessionState, Tally, TextRange, Timestamp,
};

impl Workspace {
    /// A tab has one active run and shows the rows of its newest one. So this waits for nothing: it is refused while
    /// another run works, and it ends one that is only paused.
    pub(super) fn run_tab(&mut self, mut run: Run) -> Result<Applied, Rejection> {
        let target = match run.target {
            RunTarget::AtCursor(at) => TextRange::new(at, at),
            RunTarget::Selection(range) => range,
            RunTarget::All => TextRange::new(0, run.text.len()),
        };
        if !target.fits(&run.text) {
            return Err(Rejection::OutsideText);
        }
        let source = self.usable(run.source)?.clone();
        let before = self.tab(run.tab).ok_or(Rejection::UnknownTab)?.run;
        if let Some(before) = before.and_then(|id| self.run(id))
            && !matches!(
                before.state,
                RunState::Finished(_) | RunState::Paused { .. }
            )
        {
            return Err(Rejection::AlreadyRunning(before.id));
        }

        let mut applied = done(None, None);
        if let Some(before) = before {
            self.let_go(
                before,
                CancelReason::RunByHuman,
                run.created_at,
                &mut applied,
            );
        }
        self.behind.remove(&run.tab);
        // If only the password is another one now, the runtime could not know it by itself.
        if self.session(run.tab) == Some(SessionState::Outdated) {
            applied.effects.push(Effect::EndSession { tab: run.tab });
        }
        run.check = self.first_check(run.source);
        let run = Arc::new(run);
        Arc::make_mut(tab_mut(&mut self.tabs, run.tab)?).run = Some(run.id);
        self.runs.insert(run.id, run.clone());
        applied.reply = Reply::RunStarted(run.id);
        applied.events.push(changed(&run));
        applied.effects.push(Effect::StartRun { run, source });
        Ok(applied)
    }

    /// For a run that its tab does not show any more. Its rows go at once, or when it has ended.
    pub(super) fn let_go(
        &mut self,
        id: RunId,
        reason: CancelReason,
        at: Timestamp,
        applied: &mut Applied,
    ) {
        self.stop(id, reason, at, applied);
        if let Some(run) = self.runs.get_mut(&id)
            && is_over(run)
        {
            drop_rows(run, applied);
        }
    }

    /// Ends what the run is doing, if it is doing anything.
    pub(super) fn stop(
        &mut self,
        id: RunId,
        reason: CancelReason,
        at: Timestamp,
        applied: &mut Applied,
    ) {
        let Some(run) = self.runs.get_mut(&id) else {
            return;
        };
        match run.state {
            RunState::Finished(_) | RunState::Cancelling(_) => return,
            // Nobody cancelled it: it had brought what it was asked for.
            RunState::Paused { .. } => {
                applied.effects.push(Effect::EndPause { run: id });
                Arc::make_mut(run).finish(RunEnd::Succeeded(Extent::Limit), at);
            }
            RunState::Queued | RunState::Running | RunState::Streaming => {
                applied.effects.push(Effect::CancelRun { run: id, reason });
                Arc::make_mut(run).state = RunState::Cancelling(reason);
            }
        }
        note(applied, changed(run));
    }

    pub(super) fn cancel_run(&mut self, id: RunId) -> Result<Applied, Rejection> {
        let run = self.active_run_mut(id)?;
        if let RunState::Cancelling(_) = run.state {
            return Ok(done(None, None));
        }
        let reason = CancelReason::ByHuman;
        Arc::make_mut(run).state = RunState::Cancelling(reason);
        Ok(done(
            [changed(run)],
            [Effect::CancelRun { run: id, reason }],
        ))
    }

    pub(super) fn load_more(&mut self, id: RunId, at: Timestamp) -> Result<Applied, Rejection> {
        let run = self.active_run_mut(id)?;
        match run.state {
            // Without the rows so far, the next ones would be a result with a hole at the top.
            RunState::Paused { until } if at < until && !run.evicted => {}
            _ => return Err(Rejection::TooLate),
        }
        Arc::make_mut(run).state = RunState::Streaming;
        Ok(done([changed(run)], [Effect::ContinueRun { run: id }]))
    }

    pub(super) fn run_progress(
        &mut self,
        id: RunId,
        progress: Progress,
        at: Timestamp,
    ) -> Result<Applied, Rejection> {
        let run = self.active_run_mut(id)?;
        if let Progress::Found(statement) = progress
            && !statement.fits(&run.text)
        {
            return Err(Rejection::OutsideText);
        }
        let run = Arc::make_mut(run);
        // Without the text, which is long and never changes.
        let known = |run: &Run| (run.statement, run.started_at, run.tally, run.state.clone());
        let before = known(run);
        run.learn(progress, at);
        let event = (known(run) != before).then(|| changed(run));
        Ok(done(event, None))
    }

    pub(super) fn run_finished(
        &mut self,
        id: RunId,
        end: RunEnd,
        tally: Tally,
        at: Timestamp,
    ) -> Result<Applied, Rejection> {
        let run = Arc::make_mut(self.active_run_mut(id)?);
        run.tally = run.tally.or_more(tally);
        run.finish(end, at);
        let mut applied = done([changed(run)], None);
        let shown = self.tabs.iter().any(|tab| tab.run == Some(id));
        if let Some(run) = self.runs.get_mut(&id)
            && !shown
        {
            drop_rows(run, &mut applied);
        }
        Ok(applied)
    }

    pub(super) fn result_evicted(&mut self, id: RunId) -> Result<Applied, Rejection> {
        let run = self.runs.get_mut(&id).ok_or(Rejection::UnknownRun)?;
        if run.evicted {
            return Ok(done(None, None));
        }
        Arc::make_mut(run).evicted = true;
        Ok(done([changed(run)], None))
    }

    fn active_run_mut(&mut self, id: RunId) -> Result<&mut Arc<Run>, Rejection> {
        let run = self.runs.get_mut(&id).ok_or(Rejection::UnknownRun)?;
        if is_over(run) {
            Err(Rejection::TooLate)
        } else {
            Ok(run)
        }
    }
}

fn is_over(run: &Run) -> bool {
    matches!(run.state, RunState::Finished(_))
}

fn drop_rows(run: &mut Arc<Run>, applied: &mut Applied) {
    if !run.evicted {
        Arc::make_mut(run).evicted = true;
        applied.effects.push(Effect::DropResult { run: run.id });
        note(applied, changed(run));
    }
}

pub(super) fn changed(run: &Run) -> Event {
    Event::RunChanged {
        run: run.id,
        tab: run.tab,
    }
}
