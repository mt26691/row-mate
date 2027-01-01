use crate::{Actor, Command};

/// Who may send what. This is the only place where it is decided, and a new command does not compile without a line.
pub(crate) fn may_send(actor: &Actor, command: &Command) -> bool {
    use Actor::{Agent, Human, System};
    match command {
        Command::AddSource { .. } => matches!(actor, Human),
        Command::SetPassword { .. } => matches!(actor, Human),
        Command::OpenTab { .. } => matches!(actor, Human | Agent { .. }),
        // S4 lets agents edit, together with the rules that protect what the human types.
        Command::EditTab { .. } => matches!(actor, Human),
        // S5 lets them run, together with the check of what a statement does, and cancel the runs that are their own.
        Command::RunTab { .. } => matches!(actor, Human),
        Command::CancelRun { .. } => matches!(actor, Human),
        Command::LoadMore { .. } => matches!(actor, Human),

        Command::SourceChanged { .. } => matches!(actor, System),
        Command::RunProgress { .. } => matches!(actor, System),
        Command::RunFinished { .. } => matches!(actor, System),
        Command::ResultEvicted { .. } => matches!(actor, System),
    }
}
