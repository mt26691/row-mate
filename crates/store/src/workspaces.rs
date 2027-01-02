//! Tabs, closed tabs and the layout.
//!
//! Nothing that is not understood costs the human a tab: a side or a reason that only a newer version knows counts as the
//! usual one. It stays in the file until it changes here, and so does each part of the layout.

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Map, Value};
use tandem_core::{
    ClientId, ClosedTab, Layout, NoRun, Revision, RunId, SourceId, StoreError, StoredWorkspace,
    Tab, TabId, Timestamp, WorkspaceId, WorkspaceStore,
};

use crate::Store;
use crate::rows::{self, Columns, from_word, not_json, word};

impl WorkspaceStore for Store {
    fn workspace(&self, id: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        self.database.read(|data| read(data, id))
    }

    /// Also an error if nothing has changed but nothing could be saved either. So the runtime can ask for that at the
    /// start, before the human has typed the first word.
    fn save_workspace(
        &self,
        now: &StoredWorkspace,
        before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        self.database.write(|data| {
            let known = before.filter(|before| before.id == now.id);
            if let Some(known) = known {
                return write(data, now, Some(known));
            }
            write(data, now, read(data, now.id)?.as_ref())
        })
    }
}

/// A tab with everything that depends on its place.
struct Placed<'a> {
    tab: &'a Arc<Tab>,
    place: usize,
    closed: Option<&'a ClosedTab>,
}

/// The open tabs and the closed ones.
fn placed(workspace: &StoredWorkspace) -> impl Iterator<Item = Placed<'_>> {
    let open = workspace
        .tabs
        .iter()
        .enumerate()
        .map(|(place, tab)| Placed {
            tab,
            place,
            closed: None,
        });
    let closed = workspace.closed.iter().enumerate();
    open.chain(closed.map(|(place, closed)| Placed {
        tab: &closed.tab,
        place,
        closed: Some(closed),
    }))
}

impl Placed<'_> {
    fn columns(&self, workspace: WorkspaceId) -> rusqlite::Result<Columns> {
        // Each field has its column here or its table. A new one does not compile before it has a place too.
        let Tab {
            id: _,
            source,
            title,
            from_text,
            side,
            text: _,
            revision,
            run,
            no_run,
            opened_by,
        } = &**self.tab;
        let hidden = |text: &Option<tandem_core::Hidden<String>>| text.as_deref().cloned().into();
        Ok(vec![
            ("workspace", workspace.number().cast_signed().into()),
            ("place", signed(self.place).into()),
            ("source", source.number().cast_signed().into()),
            ("title", hidden(title)),
            ("from_text", hidden(from_text)),
            ("side", word(side).map_err(not_json)?.into()),
            ("revision", revision.number().cast_signed().into()),
            ("run", run.map(|run| run.number().cast_signed()).into()),
            ("no_run", word(no_run).map_err(not_json)?.into()),
            (
                "opened_by",
                opened_by.map(|client| client.number().cast_signed()).into(),
            ),
            (
                "closed_at",
                self.closed.map(|it| it.closed_at.micros()).into(),
            ),
            (
                "closed_index",
                self.closed.map(|it| signed(it.index)).into(),
            ),
        ])
    }

    fn is(&self, other: &Self) -> bool {
        // Cheap, and true for nearly all of them after a key.
        Arc::ptr_eq(self.tab, other.tab) && self.place == other.place && self.closed == other.closed
    }
}

fn write(
    data: &Connection,
    now: &StoredWorkspace,
    before: Option<&StoredWorkspace>,
) -> rusqlite::Result<()> {
    // First, because every tab refers to it.
    write_layout(data, now, before)?;

    let mut gone: HashMap<TabId, Placed<'_>> = before
        .into_iter()
        .flat_map(placed)
        .map(|placed| (placed.tab.id, placed))
        .collect();
    for placed in placed(now) {
        let before = gone.remove(&placed.tab.id);
        if before.as_ref().is_some_and(|before| placed.is(before)) {
            continue;
        }
        let id = placed.tab.id.number().cast_signed();
        let columns = before.as_ref().map(|before| before.columns(now.id));
        rows::save(
            data,
            "tab",
            id,
            placed.columns(now.id)?,
            columns.transpose()?,
        )?;
        // By what it says, because another run or another name makes another `Arc` too.
        if before.is_none_or(|before| before.tab.text != placed.tab.text) {
            let text = vec![("text", placed.tab.text.to_string().into())];
            rows::save(data, "tab_text", id, text, None)?;
        }
    }
    for tab in gone.into_keys() {
        data.prepare_cached("DELETE FROM tab WHERE id = ?1")?
            .execute([tab.number().cast_signed()])?;
    }
    Ok(())
}

fn write_layout(
    data: &Connection,
    now: &StoredWorkspace,
    before: Option<&StoredWorkspace>,
) -> rusqlite::Result<()> {
    if before.is_some_and(|before| before.layout == now.layout) {
        return Ok(());
    }
    let fields = |layout: &Layout| match serde_json::to_value(layout) {
        Ok(Value::Object(fields)) => Ok(fields),
        Ok(_) => Ok(Map::new()),
        Err(error) => Err(not_json(error)),
    };
    let (id, before) = (now.id.number().cast_signed(), before.map(|it| &it.layout));
    let before = before.map(fields).transpose()?.unwrap_or_default();
    let mut kept: Map<_, _> = stored_layout(data, now.id)?
        .and_then(|stored| serde_json::from_str(&stored).ok())
        .unwrap_or_default();
    for (field, value) in fields(&now.layout)? {
        if before.get(&field) != Some(&value) || !kept.contains_key(&field) {
            kept.insert(field, value);
        }
    }
    let layout = vec![("layout", Value::Object(kept).to_string().into())];
    rows::save(data, "workspace", id, layout, None)
}

fn stored_layout(data: &Connection, id: WorkspaceId) -> rusqlite::Result<Option<String>> {
    data.query_row(
        "SELECT layout FROM workspace WHERE id = ?1",
        [id.number().cast_signed()],
        |row| row.get(0),
    )
    .optional()
}

fn read(data: &Connection, id: WorkspaceId) -> rusqlite::Result<Option<StoredWorkspace>> {
    let Some(layout) = stored_layout(data, id)? else {
        return Ok(None);
    };
    let mut found = StoredWorkspace {
        // `core` decides what a part is worth that it cannot read. Without a whole layout, the tabs are still there.
        layout: serde_json::from_str(&layout).unwrap_or_default(),
        ..StoredWorkspace::empty(id)
    };
    let all = "SELECT tab.*, text FROM tab LEFT JOIN tab_text USING (id) WHERE workspace = ?1 ORDER BY place, tab.id";
    let mut all = data.prepare(all)?;
    let mut all = all.query([id.number().cast_signed()])?;
    while let Some(row) = all.next()? {
        let tab = Arc::new(tab(row)?);
        match row.get::<_, Option<i64>>("closed_at")? {
            None => found.tabs.push(tab),
            Some(closed_at) => found.closed.push(ClosedTab {
                tab,
                closed_at: Timestamp::from_micros(closed_at),
                index: row
                    .get::<_, Option<i64>>("closed_index")?
                    .and_then(|index| index.try_into().ok())
                    .unwrap_or(0),
            }),
        }
    }
    Ok(Some(found))
}

fn tab(row: &Row<'_>) -> rusqlite::Result<Tab> {
    let number = |column| Ok::<_, rusqlite::Error>(row.get::<_, i64>(column)?.cast_unsigned());
    Ok(Tab {
        id: TabId::new(number("id")?),
        source: SourceId::new(number("source")?),
        title: text(row, "title")?.map(Into::into),
        from_text: text(row, "from_text")?.map(Into::into),
        side: from_word(row.get("side")?).unwrap_or_default(),
        text: text(row, "text")?.unwrap_or_default().as_str().into(),
        revision: Revision::new(number("revision")?),
        run: row
            .get::<_, Option<i64>>("run")?
            .map(|run| RunId::new(run.cast_unsigned())),
        no_run: from_word(row.get("no_run")?).unwrap_or(NoRun::Never),
        opened_by: row
            .get::<_, Option<i64>>("opened_by")?
            .map(|client| ClientId::new(client.cast_unsigned())),
    })
}

/// SQLite does not look whether a text is one. If the disk has changed a byte of it, the rest is still worth a lot.
fn text(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<String>> {
    let bytes = row.get_ref(column)?.as_bytes_or_null()?;
    Ok(bytes.map(|bytes| String::from_utf8_lossy(bytes).into_owned()))
}

fn signed(number: usize) -> i64 {
    number.try_into().unwrap_or(i64::MAX)
}
