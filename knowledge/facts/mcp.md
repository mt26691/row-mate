# MCP and rmcp facts

Checked on 2027-01-01 against specification 2026-07-28 and `rmcp` 3.17.1. (source, unless marked)

- 2026-07-28 removes the handshake, sessions and stream resumption. Each request carries its protocol version and client capabilities. Servers must implement `server/discover`.
- **Closing the response stream cancels the request.** A dropped connection also loses the answer, and the client sends the call again with a new id. Tools that start something need their own protection against duplicates.
- Roots, sampling and logging are deprecated.
- `tools/list` should have a fixed order, and its result needs `ttlMs` and `cacheScope`.
- `rmcp` supports 2024-11-05 to 2026-07-28. Set `legacy_session_mode = false`, so that older clients are served without sessions too.
- `rmcp` accepts only loopback `Host` values by default. **Origin checking is off by default.** Call `enforce_origin_validation()`.
- Inside a tool, `ctx.extensions.get::<http::request::Parts>()` gives the HTTP request, which is how a tool learns which token was used.
- Setup command for Claude Code: `claude mcp add --transport http <name> <url> --header "Authorization: Bearer …"`. (tested, `claude mcp add --help`)
- **`claude mcp add` refuses a name that is there already,** with "MCP server tandem already exists in local config" and exit code 1. `claude mcp remove <name> -s local` takes it away first. Without `-s` it refuses when the name is in two scopes, and if it is only in `user` it deletes what every other folder lives on. With nothing to remove it says so and ends with 1, so the next command comes after `;` and not after `&&`. (tested with `claude` 2.1.358 and a home folder of its own)
- **`claude mcp` reads its input to the end of what is there.** Of two lines that are pasted it takes the second one from the shell, which then never runs: in `dash`, and in `bash` and `zsh` if the terminal does not mark what is pasted, as with the `bash` 3.2 of macOS. One line with `;` runs everywhere. (tested in `dash` 0.5.12, `bash` 5.2 and `zsh` 5.9 on a pseudo terminal with the real `claude`, with marks and without, twice each; macOS itself not tested)
- It holds for the folder in which it is run, scope `local`, unless `--scope user` says otherwise. **A Git repository is one folder, whichever folder of it you are in, and its worktrees share the entry.** (tested)
- **`claude mcp list` calls every server of the folder at once:** `server/discover`, then `initialize`, with the token. So that alone proves that a connection works. (tested with a server that writes down what it hears)
- A space in front of a command keeps it out of the history only if `HISTCONTROL` of `bash` or `HIST_IGNORE_SPACE` of `zsh` says so. Neither does as they come. The `.bashrc` of Debian and Ubuntu sets the first one. (tested)
- `--header` and `-e` take everything behind them, so the name and the address come before them. (tested)

## Claude Code sub-agents

- Definitions in `.claude/agents/` load when a session starts. In a session that was already running when the folder was created, they were not found; a new process found them. Until then, start a general agent and tell it to read the role file. (tested)
