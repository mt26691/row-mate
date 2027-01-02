//! A workspace without a window, for tests that start where the interface, an agent or the runtime would.

use tandem_core::{
    Actor, Applied, Command, CommandId, Envelope, PolicyGate, Rejection, Stored, Timestamp,
    Workspace,
};
use tandem_policy::Gate;

/// Numbers the commands and holds a clock that only the test moves. Nobody carries out the effects: they come back in
/// [`Applied`], and what would come of them is for the test to send as [`Actor::System`].
pub struct Headless {
    pub workspace: Workspace,
    pub now: Timestamp,
    /// The real one, if the test does not put another in its place.
    pub gate: Box<dyn PolicyGate>,
    next: u64,
}

impl Headless {
    /// Starts with what was stored, such as some sources, or `Stored::default()` for nothing. Their ids are used already.
    pub fn new(stored: impl Into<Stored>) -> Self {
        let stored = stored.into();
        Self {
            next: stored.highest_number().unwrap_or(0) + 1,
            workspace: Workspace::new(stored),
            now: Timestamp::from_micros(0),
            gate: Box::new(Gate),
        }
    }

    pub fn send(&mut self, actor: Actor, command: Command) -> Result<Applied, Rejection> {
        let id = CommandId::new(self.next);
        self.next += 1;
        let envelope = Envelope::new(id, actor, self.now, command);
        self.workspace.apply(envelope, &*self.gate)
    }
}

#[cfg(test)]
mod tests {
    use tandem_core::{
        AgentMode, ClientId, Environment, MaskPlan, PasswordState, PostgresConfig, Reason, Reply,
        ResultCheck, RunLimits, RunTarget, Source, SourceConfig, SourceId, StatementFacts, TlsMode,
        TokenHash, UnknownPart, Verdict,
    };

    use super::*;
    use crate::FixedVerdict;

    fn with_a_source() -> Headless {
        let source = Source {
            id: SourceId::new(1),
            name: "stored".into(),
            environment: Environment::Local,
            config: SourceConfig::Postgres(PostgresConfig {
                host: "localhost".into(),
                port: 5432,
                database: "test".into(),
                role: "test".into(),
                schema: None,
                tls: TlsMode::Off,
                authority: None,
                instance: None,
            }),
            password: PasswordState::NotGiven,
            group: None,
        };
        Headless::new(vec![source])
    }

    fn open() -> Command {
        Command::OpenTab {
            source: SourceId::new(1),
            title: None,
            text: "SELECT 1".into(),
        }
    }

    #[test]
    fn the_first_command_does_not_take_the_id_of_a_stored_source() {
        let mut headless = with_a_source();
        assert!(headless.send(Actor::Human, open()).is_ok());
        assert_eq!(headless.workspace.tabs().len(), 1);
    }

    #[test]
    fn an_agent_is_let_in_and_the_gate_says_what_it_gets() {
        let mut headless = with_a_source();
        let add = Command::AddClient {
            name: "an agent".into(),
            token: TokenHash::new([7; 32]),
        };
        let added = headless.send(Actor::Human, add).unwrap();
        let Reply::ClientAdded(client) = added.reply else {
            panic!("{added:?}");
        };
        let agent = Actor::Agent {
            client,
            label: "an agent".into(),
        };
        assert_eq!(
            headless.send(agent, open()).unwrap_err(),
            Rejection::UnknownSource,
            "every source is off at first"
        );
        let stranger = Actor::Agent {
            client: ClientId::new(0),
            label: "an agent".into(),
        };
        assert_eq!(
            headless.send(stranger, open()).unwrap_err(),
            Rejection::Refused(Reason::UnknownClient)
        );

        let mode = Command::SetAgentMode {
            source: SourceId::new(1),
            mode: AgentMode::Draft,
            for_production: false,
        };
        headless.send(Actor::Human, mode).unwrap();
        for (gate, expected) in [
            (None, MaskPlan::Everything),
            (Some(MaskPlan::Columns(vec![])), MaskPlan::Columns(vec![])),
        ] {
            if let Some(masks) = gate {
                headless.gate = Box::new(FixedVerdict(Verdict::Allow(masks)));
            }
            assert_eq!(run_and_check(&mut headless), expected);
        }
    }

    fn run_and_check(headless: &mut Headless) -> MaskPlan {
        let opened = headless.send(Actor::Human, open()).unwrap();
        let Reply::TabOpened { tab, revision } = opened.reply else {
            panic!("{opened:?}");
        };
        let run = Command::RunTab {
            tab,
            revision,
            target: RunTarget::All,
            limits: RunLimits::rows(10),
            reason: None,
        };
        let started = headless.send(Actor::Human, run).unwrap();
        let Reply::RunStarted(run) = started.reply else {
            panic!("{started:?}");
        };
        let ResultCheck::UnderWay(order) = &headless.workspace.run(run).unwrap().check else {
            panic!("nobody asked for a check");
        };
        let checked = Command::ResultChecked {
            run,
            order: order.number,
            facts: Some(Box::new(StatementFacts::not_known(UnknownPart::Tree))),
        };
        headless.send(Actor::System, checked).unwrap();
        let ResultCheck::Done(checked) = &headless.workspace.run(run).unwrap().check else {
            panic!("the check was not taken");
        };
        checked.masks.clone()
    }
}
