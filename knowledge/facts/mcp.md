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

## The server of `rmcp` 3.17.1 in our own HTTP layer

- `StreamableHttpService::handle` takes any `http::Request`, so it needs no `axum` or `tower`. The factory that makes the handler gets no request. A tool finds the head of the request in `ctx.extensions`, **with every header, so take `Authorization` out first**. `rmcp` itself does not print the head. At the level `trace` it logs the whole body of each request and answer, so its log may never be kept.
- `handle` looks at `Host`, then at `Origin`, then at the method. A `Host` that is missing or malformed gets 400, a foreign one 403. Without our layer: any port is fine, a second `Host` header is not noticed, and a refused value is logged as a warning.
- **A slow body has no time limit,** only one of 4 MiB (413).
- **The JSON of a body is read inside of `handle`, without a pause,** with `serde_json::from_slice`. Nothing in the configuration moves it to another thread. 4 MiB of `{},` took 270 MB and most of a second in a debug build. (tested)
- `legacy_session_mode: false` leaves only `POST`; everything else gets 405 with `Allow`. `NeverSessionManager` is the session manager for it. Since 2026-07-28 there is never a session.
- `Accept` has to name `application/json` and `text/event-stream` (406), and `Content-Type` has to be `application/json` (415).
- No version header means 2025-03-26, and one that it does not know gets 400. 2026-07-28 also needs `_meta` with the same version, and `Mcp-Method` and `Mcp-Name` have to match the body. `initialize` always means the old handshake. A notification gets 202.
- `json_response: true` answers with one JSON object, and with a stream if the tool sends something before its answer.
- If the client goes, the future of the tool is dropped. A panic in a tool becomes an error for the client.
- An error of JSON-RPC leaves `id` out if it was not read. `ListToolsResult::default()` has no `ttlMs`.
- The client: `auth_header` takes the token without "Bearer ". `ClientLifecycleMode` chooses between `initialize` and `server/discover`. Its default HTTP client obeys `HTTP_PROXY`, also for 127.0.0.1 unless `NO_PROXY` names it.

## `hyper` 1.13.1 as a server of HTTP/1

- `header_read_timeout` needs a timer, and it also runs while a connection that is kept alive has nothing to do. Then it closes without an answer.
- It answers 431 to a head that is too large before our service is asked.
- `100 Continue` is sent when the body is read, so a request that is refused by its head never sends one.
- If a request ends in the middle, the future of the service is dropped.
- `without_shutdown()` gives the socket back. That is needed to say why a request was refused: if the client goes on sending after we have closed, the system throws away the answer that it has not read. (tested, `slow.rs` in `mcp/tests/port`)

## Claude Code 2.1.358 as a client

Tried with its own configuration folder against the port of T306, and read on the way. (tested, Linux)

- It asks `server/discover` with 2026-07-28 and then `tools/list`, one connection for each request. If the first one is refused, it tries once more with `initialize` and 2025-11-25. So a wrong token counts twice for each start.
- It sends no `Origin`. `Host` is what the address in the command says.
- **At 401 it shows the body of the answer to the person,** in `claude mcp get`: "Server rejected the configured Authorization header (HTTP 401)", and then our JSON with message and hint. With a header of its own it does not try to sign in with OAuth.
- With an empty list of tools it says "Connected".
- `claude mcp add` prints `[REDACTED]` for the header, and the token is then in the command line and in `.claude.json`.

## Claude Code sub-agents

- Definitions in `.claude/agents/` load when a session starts. In a session that was already running when the folder was created, they were not found; a new process found them. Until then, start a general agent and tell it to read the role file. (tested)
