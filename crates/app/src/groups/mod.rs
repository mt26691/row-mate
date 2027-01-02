//! Groups of sources (SRC-8). A group is a name that the human gave to some of them, and it only sorts: every place
//! that lists sources has them in the order of [`in_order`].

mod choose;
#[cfg(test)]
mod tests;

pub(crate) use choose::{Choose, ChooseEvent};

use crate::{desk::Desk, parts::find::plain};
use gpui_kit::Context;
use std::sync::Arc;
use tandem_core::{Command, GroupName, Rejection, Source, SourceId, Workspace};

/// Those without a group first, or they would seem to belong to the last one. Then the groups by name. Within a group
/// they stay in the order in which they were added.
pub(crate) fn in_order(workspace: &Workspace) -> Vec<Arc<Source>> {
    let mut all: Vec<_> = workspace.sources().cloned().collect();
    all.sort_by_cached_key(|source| source.group.as_ref().map(Place::of));
    all
}

/// Whether both stand in the same group, or both in none.
pub(crate) fn are_together(one: &Source, other: &Source) -> bool {
    match (&one.group, &other.group) {
        (Some(one), Some(other)) => one.is_same(other),
        (one, other) => one.is_none() && other.is_none(),
    }
}

/// The groups that can be seen, in their order, and how many sources each of them has.
pub(crate) fn all(workspace: &Workspace) -> Vec<(GroupName, usize)> {
    let sources = in_order(workspace);
    let groups = sources.chunk_by(|one, other| are_together(one, other));
    groups
        .filter_map(|group| Some((group[0].group.clone()?, group.len())))
        .collect()
}

/// The name as it is written in the sources that have it, also those that this version cannot read.
pub(crate) fn there(workspace: &Workspace, name: &GroupName) -> Option<GroupName> {
    if workspace.in_group(name).is_empty() {
        return None;
    }
    let mut groups = workspace.sources().filter_map(|one| one.group.as_ref());
    let written = groups.find(|one| one.is_same(name));
    Some(written.unwrap_or(name).clone())
}

/// Puts one source into a group or takes it out of its own. What a person has moved has to be seen, so the group unfolds.
pub(crate) fn put(
    desk: &mut Desk,
    source: SourceId,
    group: Option<GroupName>,
    cx: &mut Context<Desk>,
) -> Result<(), Rejection> {
    let command = Command::SetGroup {
        sources: vec![source],
        group: group.clone(),
    };
    desk.send(command, cx)?;
    if let Some(group) = group {
        unfold(desk, &group, cx);
    }
    Ok(())
}

pub(crate) fn unfold(desk: &mut Desk, group: &GroupName, cx: &mut Context<Desk>) {
    desk.change_layout(
        |layout| layout.folded.retain(|folded| !folded.is_same(group)),
        cx,
    );
}

/// Where a name stands among others: as people sort them, so "test 2" comes before "test 10" and "đối tác" before
/// "kho hàng".
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    parts: Vec<Part>,
    /// "đa" and "da" are two groups, and the sources of both must not get mixed.
    exactly: String,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// How many digits it has, and which. That way it can have any length.
    Number(usize, String),
    Letter(char),
}

impl Place {
    fn of(name: &GroupName) -> Self {
        let plain = plain(name.as_str());
        let mut parts = Vec::new();
        let mut rest = plain.as_str();
        while let Some(first) = rest.chars().next() {
            let digits = rest.len()
                - rest
                    .trim_start_matches(|one: char| one.is_ascii_digit())
                    .len();
            let (part, length) = match digits {
                0 => (Part::Letter(first), first.len_utf8()),
                _ => {
                    let number = rest[..digits].trim_start_matches('0');
                    (Part::Number(number.len(), number.to_owned()), digits)
                }
            };
            parts.push(part);
            rest = &rest[length..];
        }
        Self {
            parts,
            exactly: name.key(),
        }
    }
}
