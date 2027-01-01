use tandem_core::{StoreError, StoredWorkspace, WorkspaceId, WorkspaceStore};

use crate::Store;

impl WorkspaceStore for Store {
    /// Nothing was ever saved, because this version cannot do it yet.
    fn workspace(&self, _id: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        Ok(None)
    }

    fn save_workspace(
        &self,
        _now: &StoredWorkspace,
        _before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
}
