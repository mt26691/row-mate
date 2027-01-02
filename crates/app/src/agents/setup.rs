//! What a client needs to call Tandem, as the human copies it: a command for a shell, or JSON for a file.
//!
//! The commands are those of `claude` 2.1, see `facts/mcp.md`. They are one line. Not every shell waits for the end of what
//! is pasted: if there were two, the first program would read the second one as its input.

use crate::desk::ForAgents;
use tandem_core::Secret;

/// What the clients call us, and always that, because people allow tools by the name of their server. So Claude Code, which
/// keeps one server of each name in a folder, has one agent there.
const SERVER: &str = "tandem";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ClaudeCode,
    /// For a client that calls an address.
    Address,
    /// For a client that can only start a program, which then finds the port by itself.
    Program,
}

/// What stands where the token belongs.
#[derive(Clone, Copy)]
pub enum Token<'a> {
    /// For the clipboard, and never for the screen.
    Full(&'a Secret),
    /// It is made when somebody copies it.
    NotYet,
    /// It was copied, and nobody can read it again.
    Gone,
}

impl Token<'_> {
    pub fn words(&self) -> &str {
        match self {
            Self::Full(token) => token.expose(),
            Self::NotYet => "tdm_••••••••••••",
            Self::Gone => "hidden",
        }
    }
}

impl Kind {
    /// With `replace` it takes the place of an entry that Claude Code may have in the folder. Without that, the command fails
    /// there. Entries for other folders stay.
    ///
    /// `None` if this kind is not there. A path that is no Unicode does not fit into JSON, so that one is not there either.
    pub fn text(self, to: &ForAgents, token: Token, replace: bool) -> Option<String> {
        let address = format!("http://127.0.0.1:{}/mcp", to.port);
        let bearer = format!("Bearer {}", token.words());
        let servers = |lines: &[String]| {
            let lines = lines.join(",\n      ");
            format!(
                "{{\n  \"mcpServers\": {{\n    {}: {{\n      {lines}\n    }}\n  }}\n}}",
                json(SERVER)
            )
        };
        Some(match self {
            Self::ClaudeCode => {
                let header = format!("Authorization: {bearer}");
                let add = ["claude", "mcp", "add", "--transport", "http"];
                let add = shell(
                    add.into_iter()
                        .chain([SERVER, &address, "--header", &header]),
                );
                // `;` and not `&&`, because there can be nothing to remove.
                match replace {
                    true => shell(["claude", "mcp", "remove", SERVER, "-s", "local"]) + "; " + &add,
                    false => add,
                }
            }
            Self::Address => servers(&[
                "\"type\": \"http\"".to_owned(),
                format!("\"url\": {}", json(&address)),
                format!("\"headers\": {{ \"Authorization\": {} }}", json(&bearer)),
            ]),
            Self::Program => servers(&[
                format!("\"command\": {}", json(to.program.as_deref()?.to_str()?)),
                "\"args\": [\"mcp\"]".to_owned(),
                format!("\"env\": {{ \"TANDEM_TOKEN\": {} }}", json(token.words())),
            ]),
        })
    }
}

fn json(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn shell<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    let words: Vec<_> = words.into_iter().map(quoted).collect();
    words.join(" ")
}

/// As one word for a shell. What can stand between `"` stands there, because that is the same in every shell. For the rest
/// it is the way of `sh`, `bash` and `zsh`.
fn quoted(word: &str) -> String {
    let is_plain = |one: char| one.is_ascii_alphanumeric() || "-_./:".contains(one);
    if !word.is_empty() && word.chars().all(is_plain) {
        word.to_owned()
    } else if !word.contains(['"', '$', '`', '\\', '!', '%']) {
        format!("\"{word}\"")
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    #[cfg(unix)]
    use std::{ffi::OsString, os::unix::ffi::OsStringExt, process::Command};

    const STRANGE: &str = "/Applications/Đối soát's \"own\" $HOME `id` \\ 50% & co!/tandem";

    fn to(program: &str) -> ForAgents {
        ForAgents {
            port: 7433,
            program: Some(program.into()),
        }
    }

    fn token() -> Secret {
        Secret::new("tdm_0123abcd")
    }

    /// Those that read the command on the computers of people. `zsh` is the one of every Mac.
    #[cfg(unix)]
    const SHELLS: [&str; 3] = ["sh", "bash", "zsh"];

    /// What a program gets, one run after the other, from each shell.
    #[cfg(unix)]
    fn arguments(command: &str) -> Vec<Vec<String>> {
        // A function in the place of the program, so nothing on the machine is asked or changed.
        const CLAUDE: &str = "claude() { for one in \"$@\"; do printf '%s\\0' \"$one\"; done; }\n";
        let heard = SHELLS.into_iter().map(|name| {
            let script = format!("{CLAUDE}{command}");
            let said = Command::new(name).arg("-c").arg(script).output();
            // A shell that is left out without a word looks like one that was tried.
            let said = said.unwrap_or_else(|why| {
                panic!("{name} cannot be tried: {why}. scripts/dev-env.sh check says how to get it")
            });
            assert!(said.status.success() && said.stderr.is_empty(), "{name}");
            let said = String::from_utf8(said.stdout).unwrap();
            let words = said.split_terminator('\0').map(ToOwned::to_owned);
            words.collect()
        });
        heard.collect()
    }

    #[cfg(unix)]
    const ADD: [&str; 8] = [
        "mcp",
        "add",
        "--transport",
        "http",
        "tandem",
        "http://127.0.0.1:7433/mcp",
        "--header",
        "Authorization: Bearer tdm_0123abcd",
    ];
    #[cfg(unix)]
    const REMOVE: [&str; 5] = ["mcp", "remove", "tandem", "-s", "local"];

    fn command(replace: bool) -> String {
        let text = Kind::ClaudeCode.text(&to("tandem"), Token::Full(&token()), replace);
        text.unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_reads_the_command_as_it_is_meant() {
        for heard in arguments(&command(false)) {
            assert_eq!(heard, ADD);
        }
        for heard in arguments(&command(true)) {
            assert_eq!(
                heard,
                [&REMOVE[..], &ADD].concat(),
                "the old entry goes first"
            );
        }
    }

    /// In a terminal a program reads from where the shell reads. So the first one gets what the shell has not taken yet, and
    /// the real one does read.
    #[cfg(unix)]
    #[test]
    fn both_commands_run_when_they_are_pasted_into_a_terminal() {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/agents/paste.py");
        // The folder for what it writes is the one of the machine, which can have any name.
        let folder = std::env::temp_dir().join(format!("it's a folder {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let paste = |shell: &str, how: &str, text: &str| {
            let mut python = Command::new("python3");
            python.env("TMPDIR", &folder);
            let said = python.args(["-I", script, shell, how, text]).output();
            let said = said.unwrap();
            let why = String::from_utf8_lossy(&said.stderr).into_owned();
            assert!(said.status.success(), "{shell}, {how}: {why}");
            String::from_utf8(said.stdout).unwrap()
        };
        let expected = format!("{}\n{}\n", REMOVE.join("|"), ADD.join("|"));
        for shell in SHELLS {
            for how in ["marked", "typed"] {
                assert_eq!(
                    paste(shell, how, &command(true)),
                    expected,
                    "{shell}, {how}"
                );
            }
        }
        // The test would find it if there were two lines.
        let two_lines = command(true).replace("; ", "\n");
        assert_ne!(paste("bash", "typed", &two_lines), expected);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_gets_every_word_back_as_it_was() {
        let words = [
            STRANGE, "", "a b", "it's", "~", "*", "a\nb", "#", "{a,b}", ";",
        ];
        let command = shell(["claude"].into_iter().chain(words));
        for heard in arguments(&command) {
            assert_eq!(heard, words);
        }
    }

    #[test]
    fn json_is_read_as_it_is_meant_also_with_a_strange_path() {
        let read = |kind: Kind| -> Value {
            let text = kind.text(&to(STRANGE), Token::Full(&token()), false);
            serde_json::from_str(&text.unwrap()).unwrap()
        };
        assert_eq!(
            read(Kind::Address),
            json!({ "mcpServers": { "tandem": {
                "type": "http",
                "url": "http://127.0.0.1:7433/mcp",
                "headers": { "Authorization": "Bearer tdm_0123abcd" },
            } } })
        );
        assert_eq!(
            read(Kind::Program),
            json!({ "mcpServers": { "tandem": {
                "command": STRANGE,
                "args": ["mcp"],
                "env": { "TANDEM_TOKEN": "tdm_0123abcd" },
            } } })
        );
    }

    #[test]
    fn without_a_program_that_can_be_named_there_is_no_json_for_it() {
        let with = |program| ForAgents {
            port: 7433,
            program,
        };
        let text = |to: &ForAgents| Kind::Program.text(to, Token::NotYet, false);
        assert_eq!(text(&with(None)), None);
        #[cfg(unix)]
        {
            let no_unicode = OsString::from_vec(vec![b'/', 0xff]);
            assert_eq!(text(&with(Some(no_unicode.into()))), None);
        }
    }

    #[test]
    fn what_is_drawn_has_no_token_and_says_where_it_goes() {
        for kind in [Kind::ClaudeCode, Kind::Address, Kind::Program] {
            for token in [Token::NotYet, Token::Gone] {
                let text = kind.text(&to("tandem"), token, true).unwrap();
                assert!(text.contains(token.words()), "{text}");
            }
        }
    }
}
