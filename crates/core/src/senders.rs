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
        Command::ChangeSource { .. } => matches!(actor, Human),
        // Google's answer alone moves nothing.
        Command::FollowInstances(_) => matches!(actor, Human),
        Command::SetGroup { .. } => matches!(actor, Human),
        Command::RenameGroup { .. } => matches!(actor, Human),
        Command::StorePassword { .. } => matches!(actor, Human),
        Command::AnswerPassword { .. } => matches!(actor, Human),
        Command::RemoveSource { .. } => matches!(actor, Human),
        Command::RenameTab { .. } => matches!(actor, Human),
        Command::MoveTab { .. } => matches!(actor, Human),
        Command::DuplicateTab { .. } => matches!(actor, Human),
        Command::CloseTab { .. } => matches!(actor, Human),
        Command::ReopenTab { .. } => matches!(actor, Human),
        Command::SetTabSource { .. } => matches!(actor, Human),
        Command::EndSession { .. } => matches!(actor, Human),
        Command::SetLayout(_) => matches!(actor, Human),
        // What agents may do is never up to one of them.
        Command::SaveSourcesAgain { .. } => matches!(actor, Human),
        Command::AddClient { .. } => matches!(actor, Human),
        Command::ChangeClient { .. } => matches!(actor, Human),
        Command::ClientRevoked { .. } => matches!(actor, Human),
        Command::PauseAgents { .. } => matches!(actor, Human),
        Command::StartAgentsOver => matches!(actor, Human),
        Command::SetAgentMode { .. } => matches!(actor, Human),
        Command::SetSharing { .. } => matches!(actor, Human),
        Command::SetMasks { .. } => matches!(actor, Human),
        Command::FindMasked { .. } => matches!(actor, Human | System),
        Command::CheckResult { .. } => matches!(actor, Human),
        Command::SelectionChanged { .. } => matches!(actor, Human),
        Command::ViewportChanged { .. } => matches!(actor, Human),

        Command::SourceChanged { .. } => matches!(actor, System),
        Command::RunProgress { .. } => matches!(actor, System),
        Command::RunFinished { .. } => matches!(actor, System),
        Command::ResultEvicted { .. } => matches!(actor, System),
        Command::SessionChanged { .. } => matches!(actor, System),
        Command::CatalogChanged { .. } => matches!(actor, System),
        Command::ResultChecked { .. } => matches!(actor, System),
        Command::ClientSeen(_) => matches!(actor, System),
        Command::AgentsSaved(_) => matches!(actor, System),
        Command::AgentsNotSaved { .. } => matches!(actor, System),
        Command::StorageChanged(_) => matches!(actor, System),
        Command::AgentStorageChanged(_) => matches!(actor, System),
    }
}
