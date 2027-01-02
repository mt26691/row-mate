//! The tab bar, the list of all tabs, and what stands in the window while none is open.

use super::{
    numbers::{self, count},
    progress::Said,
    sources,
};
use std::time::Duration;
use tandem_core::{Environment, Extent, NoRun, Run, RunEnd, RunState, Side};

pub const NEW: &str = "New tab";
pub const NEXT: &str = "Next tab";
pub const PREVIOUS: &str = "Previous tab";
pub const START: &str = "Start";

/// The commands, where nothing else says that they are about a tab.
pub mod command {
    pub const CLOSE: &str = "Close tab";
    pub const REOPEN: &str = "Reopen closed tab";
    pub const RENAME: &str = "Rename tab";
    pub const DUPLICATE: &str = "Duplicate tab";
    pub const CHANGE_SOURCE: &str = "Change source of the tab…";
    pub const MOVE_LEFT: &str = "Move tab left";
    pub const MOVE_RIGHT: &str = "Move tab right";
    pub const TO_OTHER_SIDE: &str = "Move tab to the other side";
    pub const OTHER_SIDE: &str = "Go to the other side";
    pub const LIST: &str = "All tabs";
    pub const MENU: &str = "Menu of the tab";
}

// The menu of a tab.
pub const RENAME: &str = "Rename";
pub const DUPLICATE: &str = "Duplicate";
pub const CHANGE_SOURCE: &str = "Change source…";
pub const MOVE_LEFT: &str = "Move left";
pub const MOVE_RIGHT: &str = "Move right";
pub const OTHER_SIDE: &str = "Move to the other side";
pub const CLOSE: &str = "Close";
pub const REOPEN: &str = "Reopen";

/// What a screen reader calls a bar. `side` is for a split window, which has two.
pub const fn tabs(side: Option<Side>) -> &'static str {
    match side {
        None => "Tabs",
        Some(Side::Left) => "Tabs on the left",
        Some(Side::Right) => "Tabs on the right",
    }
}

/// What a screen reader calls the field in a tab.
pub const NAME: &str = "Name of the tab";
/// A tab that nobody named, whose text has no name and whose source is gone.
pub const NO_NAME: &str = "No name";

pub fn menu_of(name: &str) -> String {
    format!("Menu of {name}")
}

/// What a screen reader says for the × of a tab.
pub fn close(name: &str) -> String {
    format!("{CLOSE} {name}")
}

/// `Reopen “refunds today”`
pub fn reopen(name: &str) -> String {
    format!("{REOPEN} “{name}”")
}

/// A second tab of the same name on the same source.
pub fn numbered(name: &str, number: usize) -> String {
    format!("{name} {number}")
}

// ------------------------------------------------------------ what goes on in a tab

pub const RUNNING: &str = "running";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";
pub const NO_ANSWER: &str = "no answer";
pub const CLOSED: &str = "closed";

/// A tab in a sentence. People give them names that are sentences too.
pub fn quoted(name: &str) -> String {
    format!("“{name}”")
}

/// The same for one that nobody sees in the bar.
pub fn which_is_closed(name: &str) -> String {
    format!("“{name}”, which you closed,")
}

/// The same if one on another source has the same name.
pub fn on_source(name: &str, source: &str) -> String {
    format!("“{name}” on {source}")
}

/// What a screen reader says for a tab. It says by itself which one of how many it is.
pub fn read_out(name: &str, state: Option<&str>, source: Option<(&str, Environment)>) -> String {
    let mut said = name.to_owned();
    if let Some(state) = state {
        said = format!("{said}, {state}");
    }
    match source {
        Some((source, environment)) => {
            format!("{said}, {source}, {}", sources::environment(environment))
        }
        None => said,
    }
}

/// `prod-replica, Production`
pub fn source(name: &str, environment: Environment) -> String {
    format!("{name}, {}", sources::environment(environment))
}

/// How the newest run of a tab went, as the last line of its tooltip: `Done 3 min ago, 34 rows`.
pub fn newest_run(run: &Run, ago: Duration) -> String {
    let when = ago_in_words(ago);
    let rows = numbers::rows(run.tally.rows);
    match &run.state {
        RunState::Queued | RunState::Running | RunState::Streaming | RunState::Cancelling(_) => {
            "Running".to_owned()
        }
        RunState::Paused { .. } | RunState::Finished(RunEnd::Succeeded(Extent::Limit)) => {
            format!("Done {when}, {rows}, more available")
        }
        RunState::Finished(RunEnd::Succeeded(_)) => format!("Done {when}, {rows}"),
        RunState::Finished(RunEnd::Failed(_)) => format!("Failed {when}"),
        RunState::Finished(RunEnd::Cancelled(_)) => format!("Cancelled {when}"),
        RunState::Finished(RunEnd::Abandoned(_)) => format!("No answer {when}"),
    }
}

/// `refunds today: done, 18 rows`. Said when a run ends in a tab that nobody sees.
pub fn ended(name: &str, how: &str) -> String {
    format!("{name}: {how}")
}

/// `done, 18 rows`
pub fn done(rows: u64) -> String {
    format!("{DONE}, {}", numbers::rows(rows))
}

/// `3 tabs are done, 1 failed`. Said when several have ended.
pub fn ended_together(done: usize, failed: usize, no_answer: usize) -> String {
    let all = [(done, DONE), (failed, FAILED), (no_answer, NO_ANSWER)];
    let mut said = String::new();
    for (number, word) in all.into_iter().filter(|(number, _)| *number > 0) {
        said = match (said.is_empty(), number, word) {
            (true, 1, NO_ANSWER) => "1 tab got no answer".to_owned(),
            (true, _, NO_ANSWER) => format!("{number} tabs got no answer"),
            (true, 1, FAILED) => "1 tab failed".to_owned(),
            (true, _, FAILED) => format!("{number} tabs failed"),
            (true, 1, _) => format!("1 tab is {word}"),
            (true, _, _) => format!("{number} tabs are {word}"),
            (false, _, NO_ANSWER) => format!("{said}, {number} got no answer"),
            (false, _, _) => format!("{said}, {number} {word}"),
        };
    }
    said
}

/// `just now`, `3 min ago`, `2 h ago`, `yesterday`, `5 days ago`. No calendar: nobody knows the zone of the person.
pub fn ago_in_words(ago: Duration) -> String {
    const HOUR: u64 = 60 * 60;
    const DAY: u64 = 24 * HOUR;
    match ago.as_secs() {
        0..60 => "just now".to_owned(),
        seconds @ 60..HOUR => format!("{} min ago", seconds / 60),
        seconds @ HOUR..DAY => format!("{} h ago", seconds / HOUR),
        seconds if seconds < 2 * DAY => "yesterday".to_owned(),
        seconds => format!("{} days ago", count(seconds / DAY)),
    }
}

// ------------------------------------------------------------ the list of all tabs

/// In the field above the list.
pub const LOOK_FOR: &str = "Name, source, or failed";
pub const THIS_TAB: &str = "this tab";
pub const LOOKS_AT: &str = "Looks at names, sources and states, not at the text of a tab.";
pub const CLEAR: &str = "Clear the filter";

/// What the button at the end of the bar is called.
pub fn all(number: usize) -> String {
    format!("All {} tabs", count(number as u64))
}

/// `60 open tabs`, and `4 of 60 open tabs` while something is typed.
pub fn open_tabs(found: Option<usize>, of: usize) -> String {
    of_tabs(found, of, "open")
}

/// `23 closed tabs`, and `2 of 23 closed tabs` while something is typed.
pub fn closed_tabs(found: Option<usize>, of: usize) -> String {
    of_tabs(found, of, CLOSED)
}

fn of_tabs(found: Option<usize>, of: usize, which: &str) -> String {
    let tabs = if of == 1 { "tab" } else { "tabs" };
    let of = count(of as u64);
    match found {
        Some(found) => format!("{} of {of} {which} {tabs}", count(found as u64)),
        None => format!("{of} {which} {tabs}"),
    }
}

/// `closed 2 h ago`
pub fn closed(ago: Duration) -> String {
    format!("{CLOSED} {}", ago_in_words(ago))
}

/// What the keys do, in pieces: a key, and what follows it.
pub const LIST_KEYS: [(ListKey, &str); 3] = [
    (ListKey::Enter, " goes to the tab or reopens it. "),
    (ListKey::Close, " closes it. "),
    (ListKey::Leave, " leaves."),
];

/// A key that the foot of the list names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKey {
    Enter,
    Close,
    Leave,
}

/// Nothing has what was typed.
pub fn none_called(typed: &str, open: usize, closed: usize) -> Said {
    let (open, closed) = (count(open as u64), count(closed as u64));
    Said {
        title: format!("No tab is called “{typed}”"),
        more: format!("{open} open and {closed} closed tabs were searched."),
    }
}

// ------------------------------------------------------------ a tab without a result

/// Why there is no result, and what to do. Results are never stored, and nobody should have to guess where they went.
///
/// `source` is the one that the tab is on now. `connected` says whether any tab has been connected since the start.
pub fn no_result(why: NoRun, source: &str, connected: bool) -> Said {
    let (title, more) = match why {
        NoRun::Never => (
            super::progress::NOTHING_YET.to_owned(),
            super::progress::HOW_TO_RUN,
        ),
        NoRun::Restarted => (
            "Results are not kept after a restart. Run again.".to_owned(),
            match connected {
                true => "The text is back.",
                false => "The text is back. Nothing has connected yet.",
            },
        ),
        NoRun::Reopened => (
            "Results are not kept when a tab is closed. Run again.".to_owned(),
            "The text is back.",
        ),
        NoRun::OtherSource => (
            format!("This tab is on {source} now"),
            "Nothing has run there yet. The text is unchanged.",
        ),
    };
    Said {
        title,
        more: more.to_owned(),
    }
}

// ------------------------------------------------------------ no tab at all

pub const NONE_OPEN: &str = "No tab is open";
pub const HOW_TO_OPEN: &str = "Open a table from the sidebar, or start with an empty tab.";
pub const CLOSED_LAST: &str = "Closed last";

/// `New tab on prod-replica`
pub fn new_on(source: &str) -> String {
    format!("{NEW} on {source}")
}

/// Before and behind the key that opens the list.
pub fn kept(most: usize) -> (String, &'static str) {
    (
        format!("The text of the last {most} closed tabs is kept. "),
        " lists them all.",
    )
}

// ------------------------------------------------------------ the source of a tab

/// In the place of its name, where the source of the tab is gone.
pub const CHOOSE_SOURCE: &str = "Choose a source";

/// What a screen reader says for the button that changes it.
pub fn source_of_tab(name: &str, environment: Environment) -> String {
    format!("Source of this tab: {}", source(name, environment))
}

/// Somebody removed the source while its menu was open.
pub const SOURCE_GONE: &str = "That source is gone. The tab stays where it is.";

/// What changing the source does. `goes` is the source whose rows are shown, if there are any.
pub fn changing(goes: Option<&str>) -> String {
    match goes {
        Some(source) => format!("Runs nothing. The rows of {source} go."),
        None => "Runs nothing.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_ago_has_the_word_that_fits() {
        let minute = 60;
        let (hour, day) = (60 * minute, 24 * 60 * minute);
        let said = [
            0,
            59,
            minute,
            59 * minute,
            hour,
            23 * hour,
            day,
            2 * day,
            9 * day,
        ];
        assert_eq!(
            said.map(|seconds| ago_in_words(Duration::from_secs(seconds))),
            [
                "just now",
                "just now",
                "1 min ago",
                "59 min ago",
                "1 h ago",
                "23 h ago",
                "yesterday",
                "2 days ago",
                "9 days ago",
            ]
        );
    }

    #[test]
    fn several_ends_are_one_sentence() {
        assert_eq!(ended_together(3, 1, 0), "3 tabs are done, 1 failed");
        assert_eq!(ended_together(1, 0, 2), "1 tab is done, 2 got no answer");
        assert_eq!(ended_together(0, 2, 1), "2 tabs failed, 1 got no answer");
        assert_eq!(ended_together(0, 0, 2), "2 tabs got no answer");
    }

    #[test]
    fn one_tab_is_not_called_tabs() {
        assert_eq!(open_tabs(None, 1), "1 open tab");
        assert_eq!(open_tabs(Some(1), 60), "1 of 60 open tabs");
        assert_eq!(closed_tabs(None, 23), "23 closed tabs");
    }
}
