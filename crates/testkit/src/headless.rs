//! **Stub.** A workspace without a window. It compiles against `core`, and every command is rejected until T102 has
//! written `Workspace::apply`.

use tandem_core::{Actor, Applied, Command, CommandId, Envelope, Rejection, Timestamp, Workspace};

/// Numbers the commands and holds a clock that only the test moves.
pub struct Headless {
    pub workspace: Workspace,
    pub now: Timestamp,
    next: u64,
}

impl Headless {
    pub fn new(workspace: Workspace) -> Self {
        Self {
            workspace,
            now: Timestamp::from_micros(0),
            next: 1,
        }
    }

    pub fn send(&mut self, actor: Actor, command: Command) -> Result<Applied, Rejection> {
        let id = CommandId::new(self.next);
        self.next += 1;
        self.workspace
            .apply(Envelope::new(id, actor, self.now, command))
    }
}
