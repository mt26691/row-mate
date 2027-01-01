//! A workspace without a window, for tests that start where the interface, an agent or the runtime would.

use tandem_core::{
    Actor, Applied, Command, CommandId, Envelope, Rejection, Stored, Timestamp, Workspace,
};

/// Numbers the commands and holds a clock that only the test moves. Nobody carries out the effects: they come back in
/// [`Applied`], and what would come of them is for the test to send as [`Actor::System`].
pub struct Headless {
    pub workspace: Workspace,
    pub now: Timestamp,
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
        }
    }

    pub fn send(&mut self, actor: Actor, command: Command) -> Result<Applied, Rejection> {
        let id = CommandId::new(self.next);
        self.next += 1;
        self.workspace
            .apply(Envelope::new(id, actor, self.now, command))
    }
}

#[cfg(test)]
mod tests {
    use tandem_core::{
        Environment, PasswordState, PostgresConfig, Source, SourceConfig, SourceId, TlsMode,
    };

    use super::*;

    #[test]
    fn the_first_command_does_not_take_the_id_of_a_stored_source() {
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
            }),
            password: PasswordState::NotGiven,
            group: None,
        };
        let mut headless = Headless::new(vec![source]);
        let open = Command::OpenTab {
            source: SourceId::new(1),
            title: None,
            text: "SELECT 1".into(),
        };
        assert!(headless.send(Actor::Human, open).is_ok());
        assert_eq!(headless.workspace.tabs().len(), 1);
    }
}
