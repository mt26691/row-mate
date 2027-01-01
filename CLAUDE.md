# Tandem

A native desktop client for SQL databases and cloud logs, shared by a person and an AI agent. Rust, GPUI Kit, PostgreSQL, gcloud, MCP.

## Where we are

**Phase 0 is done: knowledge, design and the task list. Building starts with slice S0 in `knowledge/TASKS.md`.** The status column there says where we are. Update this section when a phase changes.

Phases and gates are in `knowledge/BRIEF.md` section 11. At a gate, show the result. The user said on 2027-01-01 to open pull requests, merge them and continue without waiting.

## Read first

- `knowledge/README.md` says which document your task needs and lists decisions that override the brief.
- `knowledge/FEATURES.md` is what we build, `design/DESIGN.md` how it looks, `knowledge/TASKS.md` what is next.

## How work flows

| Step | Agent | Produces |
| --- | --- | --- |
| 1 | `product-manager` | Finds and completes features in `knowledge/FEATURES.md` |
| 2 | `designer` | Screens and states in `design/` |
| 3 | `technical-lead` | Plan and tasks in `knowledge/TASKS.md` |
| 4 | `senior-software-engineer` | One task, one crate, with tests. Several run at once. |
| 5 | `reviewer` | Findings only. Changes nothing. |

**One feature at a time, finished for real.** Engineers work in parallel inside a feature, not on several half-done ones. The next feature starts when the current one passes every check in `FEATURES.md`, the reviewer says merge, and it is on `main`. If time runs out, fewer finished features are better than more unfinished ones.

Definitions are in `.claude/agents/`. The main session owns the rest of `knowledge/`, launches the agents, merges their work, updates task status and talks to the user.

Agents start without this conversation. Give each one the goal, the task or feature id, and the files to read. An engineer's worktree starts from the branch of the current slice, so merge first what the agent needs. Each worktree has its own target folder: cargo silently runs the other one's code if two share it.

## Rules

- Numbered principles in the brief: the lower number wins. Number 1 is that the human has priority.
- No agent, tool or mode writes to a database without the human's approval.
- The repository is public. No real hosts, names, credentials, customer rows or log lines, also not in tests and mockups.
- A hard-to-reverse choice needs an ADR in `knowledge/adr/`, including what was rejected.
- Check library APIs in the source of the pinned version. Record what you learn in `knowledge/facts/` with how it was checked.
- No `unwrap` outside tests. No `unsafe` without a written reason. No secrets or row data in logs.
- Report what works, what does not, and what was not tested. Never show fake data or a success state for something that is not built.

## Commands

```bash
node design/build.mjs
```

```bash
node design/shoot.cjs
```

The first rebuilds the mockups and checks contrast. The second retakes the screenshots and needs Playwright.

```bash
scripts/check.sh
```

There is no CI yet, by the user's decision, so run this before every merge. It checks format, the design build, licences and known problems of outside crates, the picture of our crates, clippy with warnings as errors, and all tests. It stops at the first fault, and its last line says what is wrong. `scripts/dev-env.sh check` installs what it needs.

```bash
scripts/prove.sh S0
```

Runs the real app on a display of its own, uses it as a person would and takes pictures. One proof per slice; the release build is checked too.

```bash
scripts/worktree.sh T105
```

Creates `../wt/T105` on `s1/T105` from the main checkout's branch, with outside crates already built. `scripts/worktree.sh rm T105` removes it, unless work would be lost. Run `scripts/worktree.sh seed` after merging a change to dependencies.
