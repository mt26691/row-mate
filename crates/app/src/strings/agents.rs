//! Agents: connecting one, and what they can see. Parts between ` are code, and those between ** stand out.

use super::{form::Words, numbers::count};
use crate::agents::Kind;
use tandem_core::{AgentMode, StoreError};

// The title bar.

pub const NONE: &str = "No agent connected";
pub const PAUSED: &str = "Agents paused";
pub const STOPPED: &str = "Agents stopped";
pub const CANNOT_CONNECT: &str = "Agents cannot connect";
pub const SEES_NOTHING: &str = "sees no source";
/// It got its token since the start.
pub const NO_CALL_YET: &str = "no call yet";
/// It was there before, and nobody knows when it called then.
pub const NO_CALL_SINCE: &str = "no call since Tandem started";

pub fn last_call(ago: &str) -> String {
    format!("last call {ago}")
}

pub fn of_agents(number: usize) -> String {
    format!(", {number} agents")
}

/// In the status bar.
pub fn listens(port: u16) -> String {
    format!("MCP server on 127.0.0.1:{port}")
}

// The page on which one is connected.

pub const CONNECT: &str = "Connect an agent";
pub const CONNECT_ANOTHER: &str = "Connect another agent";
pub const WHAT_IT_CAN: &str = "It can read what you let it see, and it cannot run anything. Each agent gets its own token, which you \
                               can revoke.";
pub const KEEP_APART: &str = "Make one for each folder. Agents with the same token look like one, and you can only revoke them \
                              together.";
/// Only for Claude Code. It knows its servers by the folder, and we are always called the same there.
pub const ONE_IN_A_FOLDER: &str = "One folder has one agent. In a folder that has one already, this takes its place. A Git repository \
                                   is one folder, with all its worktrees.";

/// `others` is how many agents there are, and `name` one of them.
pub fn connected_already(name: &str, others: usize) -> String {
    match others {
        1 => format!("{name} is connected already. This one gets its own token and its own name."),
        others => format!(
            "{others} agents are connected already. This one gets its own token and its own name."
        ),
    }
}

pub const NAME: &str = "Name";
pub const CLAUDE_CODE: &str = "Claude Code";
/// What an agent is called that is no Claude Code, until somebody calls it something else.
pub const SOME_AGENT: &str = "Agent";

pub fn nameless() -> Words {
    (
        "An agent needs a name.".into(),
        "It stands wherever Tandem says what this agent did.".into(),
    )
}

pub fn name_too_long(most: usize) -> Words {
    (
        "This name is too long.".into(),
        format!("An agent is called by at most {most} characters."),
    )
}

pub fn name_taken() -> Words {
    (
        "An agent has this name already.".into(),
        "With another one you can tell them apart.".into(),
    )
}

/// For a screen reader.
pub const KINDS: &str = "How the agent connects";

pub const fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::ClaudeCode => CLAUDE_CODE,
        Kind::Address => "JSON with the address",
        Kind::Program => "JSON with a program",
    }
}

pub const fn copy(kind: Kind) -> &'static str {
    match kind {
        Kind::ClaudeCode => "Copy command",
        Kind::Address | Kind::Program => "Copy JSON",
    }
}

/// Below what is copied.
pub const fn use_it(kind: Kind) -> &'static str {
    match kind {
        Kind::ClaudeCode => {
            "Run it in a terminal, in the folder where you use Claude Code. It works only there. The full token is in the \
             copied command and can be copied once. After you have run it, it also stands in the history of your shell."
        }
        Kind::Address => {
            "For a client that calls an address. If you change the port, change it there too. The full token is in the copied \
             JSON and can be copied once."
        }
        Kind::Program => {
            "For a client that can only start a program. It finds the port by itself, and says “Open Tandem, then try again” \
             while Tandem is closed. The full token is in the copied JSON and can be copied once."
        }
    }
}

pub const LEAVES_NOTHING: &str = "The agent exists once you have copied this. Until then you can close the page, and nothing is left.";

pub fn no_way() -> Words {
    (
        "Agents cannot connect now.".into(),
        "Tandem does not listen for them.".into(),
    )
}

pub fn no_random_numbers() -> Words {
    (
        "No token could be made, because this computer gave no random numbers.".into(),
        "Try again.".into(),
    )
}

pub fn not_readable() -> Words {
    (
        "What you decided about agents could not be read.".into(),
        "As long as that is so, you cannot change it and no agent gets an answer.".into(),
    )
}

pub fn refused() -> Words {
    ("Tandem could not do that.".into(), "Try again.".into())
}

/// Nobody gets an answer, however well they are connected.
pub fn stopped(why: StoreError) -> Words {
    let why = match why {
        StoreError::NotReadable => not_readable().0,
        _ => super::storage::why_only(why).into(),
    };
    (
        "Agents are stopped.".into(),
        format!("{why} An agent that calls now gets no answer."),
    )
}

pub fn paused() -> Words {
    (
        "You have paused agents.".into(),
        "One that calls now hears that, and nothing else.".into(),
    )
}

// After it was copied.

pub fn connect(name: &str) -> String {
    format!("Connect {name}")
}

pub fn no_call_from(name: &str) -> String {
    format!("No call from {name} yet")
}

/// As in the line about our storage.
pub fn is_connected(name: &str) -> String {
    format!("{name} is connected")
}

/// A program that keeps what is copied cannot be told that this is a secret.
pub fn copied(ago: &str) -> String {
    format!(
        "Copied {ago}. The full token is in your clipboard now, and a clipboard manager may keep it. It cannot be copied \
         again. If you lost it, make a new one. The old one stops working then."
    )
}

/// Beside a command that takes the place of another entry.
pub const REMOVES_FIRST: &str = "It first removes the entry `tandem` of this folder. If there is none, Claude Code says so, and the \
                                 rest works all the same.";

pub const NEW_TOKEN: &str = "Make a new token";

pub fn waiting(name: &str) -> String {
    format!("Waiting for the first call from {name}")
}

pub fn still_waiting(seconds: u64) -> String {
    format!("Still waiting, {}:{:02}", seconds / 60, seconds % 60)
}

pub fn stranger(ago: &str) -> Words {
    (
        "A program called with a token that Tandem does not know,".into(),
        format!("{ago}."),
    )
}

/// What to check when nobody has called.
pub const fn when_silent(kind: Kind) -> [&'static str; 3] {
    match kind {
        Kind::ClaudeCode => [
            "Run `claude mcp list` in the same folder. It should show `tandem`, and it calls Tandem at once.",
            "Did the copied command say that `tandem` already exists? Then make a new token. The command for it takes the \
             place of the old entry.",
            START_CLAUDE_AGAIN,
        ],
        Kind::Address | Kind::Program => [
            "Is the JSON in the file from which the client reads its servers? Some clients want only the part inside of \
             `mcpServers`.",
            START_CLIENT_AGAIN,
            ASK_SOMETHING,
        ],
    }
}

/// The same when somebody has called with another token.
pub const fn when_strange(kind: Kind) -> [&'static str; 3] {
    match kind {
        Kind::ClaudeCode => [
            "Did you run the copied command in the folder where you use Claude Code? It works only there.",
            "An older entry may still be there. Make a new token. The command for it takes the place of that entry.",
            START_CLAUDE_AGAIN,
        ],
        Kind::Address | Kind::Program => [
            "An older entry with another token may still be there. Put the copied one in its place.",
            START_CLIENT_AGAIN,
            ASK_SOMETHING,
        ],
    }
}

const START_CLAUDE_AGAIN: &str = "Start Claude Code again. It looks for servers when it starts.";
const START_CLIENT_AGAIN: &str =
    "Start the client again. Most of them look for servers only when they start.";
const ASK_SOMETHING: &str =
    "Ask it something about your database. Some clients do not call before that.";

pub fn last_call_came(ago: &str) -> String {
    format!("Its last call came {ago}.")
}

pub const ANOTHER: &str = "Connect another";
pub const TO_TABS: &str = "Go to your tabs";

// Which sources they see.

pub const SEEN: &str = "What agents can see";
pub const SEEN_MEANS: &str = "Every source is off until you choose it. An agent does not even learn its name. Your choice holds for \
                              every agent, and you can change it later in the menu of a source. They get the results that you load \
                              from then on, with masked columns replaced. But **the text of your tabs is sent as you typed it**: an \
                              address in `'a@example.com'` reaches them.";
pub const NO_SOURCES: &str = "There is no source yet. Each one that you add starts at Off.";

pub const OFF: &str = "Off";
pub const SEE_YOUR_WORK: &str = "They see your tabs and what you load";
pub const SEE_SCHEMA: &str = "They see only its schema";
/// A column that holds a copy of a masked one could be missing.
pub const NOT_READ_YET: &str = "They get nothing until its columns are read";
pub const NOT_READ: &str = "They get nothing. Its columns cannot be read";

pub const LET_IN: &str = "Let agents see it";
/// It asks first.
pub const LET_IN_ASKS: &str = "Let agents see it…";
pub const SWITCH_OFF: &str = "Switch off";
pub const TRY_AGAIN: &str = "Try again";

pub fn let_in(name: &str) -> String {
    format!("Let agents see {name}")
}

pub fn switch_off(name: &str) -> String {
    format!("Switch off {name} for agents")
}

pub fn read_again(name: &str) -> String {
    format!("Read the columns of {name} again")
}

/// `are_masked_again` is whether the human had unmasked columns, and they went with what had let agents in: another label or
/// another address of the source.
pub fn off_again(name: &str, are_masked_again: bool) -> Words {
    let masks = match are_masked_again {
        true => "The columns that you had unmasked are masked again. ",
        false => "",
    };
    (
        format!("Agents no longer see {name}."),
        format!("{masks}What they have received cannot be taken back."),
    )
}

/// Agents did not see it before either, so nothing has changed for them.
pub fn masked_again(name: &str) -> Words {
    (
        format!("The columns that you had unmasked in {name} are masked again."),
        "Its environment or its address has changed. Agents do not see it.".into(),
    )
}

// In the menu of a source, and behind its name in the tree.

pub const IN_MENU: &str = "What agents can do here";
/// What a mode is called, and what it means.
pub const fn mode(mode: AgentMode) -> (&'static str, &'static str) {
    match mode {
        AgentMode::Off => (OFF, "They do not know this source"),
        // No later one can be chosen yet.
        AgentMode::Draft | AgentMode::Read | AgentMode::WriteWithApproval => {
            (DRAFT, "See your tabs and results, run nothing")
        }
    }
}
pub const DRAFT: &str = "Draft";
pub const HIDE_WORK: &str = "Hide my tabs and results";
pub const LEAVES_SCHEMA: &str = "schema only";
/// Hiding does not reach these.
pub const THEIR_TABS: &str =
    "An agent goes on reading the tabs that it has opened, also what you type there.";
pub const CHOSEN: &str = "chosen";
pub const ON: &str = "on";
/// One that is chosen, for a screen reader.
pub fn is(what: &str, state: &str) -> String {
    format!("{what}, {state}")
}

/// For a screen reader, behind the name of a source.
pub const SEEN_IN_DRAFT: &str = "agents see it";

// The log of the server.

pub const LOG: &str = "What stays in the log of a server";
pub const LOG_MEANS: &str = "To find masked columns, Tandem asks the server how it reads your statement. That leaves the statement in \
                             the server’s log, with the values in it, unless the role of the source may set `log_min_messages`.";
pub const ASK_ADMIN: &str = "An administrator of the server can allow it, from PostgreSQL 15 on:";
pub const COPY: &str = "Copy";

// The question before agents see production.

pub fn asks(name: &str) -> String {
    format!("Let agents see {name}?")
}

pub const EVERY_AGENT: &str = "Every agent, from now on. They run nothing. They see:";

/// What they see of it, and how. `role` is the one that Tandem logs in with, and `masked` how many columns are masked as
/// far as somebody has looked already.
pub fn what_they_see(role: &str, masked: Option<usize>) -> [Words; 4] {
    let masked = match masked {
        None | Some(0) => "Masked columns are replaced".to_owned(),
        Some(1) => "1 column is masked".to_owned(),
        Some(masked) => format!("{} columns are masked", count(masked as u64)),
    };
    [
        (
            "Results you load".into(),
            format!("{masked}, the rest has its real values"),
        ),
        (
            "Your tabs here".into(),
            "Their text as you typed it, values too".into(),
        ),
        ("The schema".into(), "Names, types, comments".into()),
        (
            "The server’s log".into(),
            format!("Keeps your statements, unless {role} may set log_min_messages"),
        ),
    ]
}

pub fn for_good() -> Words {
    (
        "Cannot be taken back.".into(),
        "You can switch it off at any time, but not undo what an agent has received.".into(),
    )
}

pub const DO_LET_IN: &str = "Let agents see it";
pub const SHOW_MASKED: &str = "Masked columns…";
pub const KEEP_OFF: &str = "Keep it off";
