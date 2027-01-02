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
- **`claude mcp add` refuses a name that is there already,** with "MCP server tandem already exists in local config" and exit code 1. `claude mcp remove <name>` takes it away first. (tested with `claude` 2.1.358 and a home folder of its own)
- It holds for the folder in which it is run, scope `local`, unless `--scope user` says otherwise. So people run it where they work. (tested)
- `--header` and `-e` take everything behind them, so the name and the address come before them. (tested)

## Claude Code sub-agents

- Definitions in `.claude/agents/` load when a session starts. In a session that was already running when the folder was created, they were not found; a new process found them. Until then, start a general agent and tell it to read the role file. (tested)
