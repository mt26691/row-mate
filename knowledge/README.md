# Knowledge

What everyone who works on Tandem, human or agent, should know before changing code. Visual design lives in `../design/`.

## Read what your task needs

| File | Read it when |
| --- | --- |
| `FEATURES.md` | You design, plan or build a feature |
| `TASKS.md` | You want to know what is next, or you were given a task id |
| `BRIEF.md` | You need the exact requirement, number or scope |
| `ARCHITECTURE.md` | Always, before writing code |
| `CRATES.md` | You write code: the rules for your crate |
| `SECURITY.md` | You touch statements, results, MCP, secrets or logs |
| `MCP.md` | You touch the MCP server, its tools or the bridge |
| `adr/` | You are about to question a decision, or make a new one |
| `facts/` | You use GPUI Kit, PostgreSQL, gcloud or rmcp |
| `../design/DESIGN.md` | You touch anything a person sees |

## Decisions that change the brief

| Date | Decision | By |
| --- | --- | --- |
| 2027-01-01 | Design files live in `design/`, not `docs/` | user |
| 2027-01-01 | Everything else that would be in `docs/` lives in `knowledge/` | user asked for a knowledge folder |
| 2027-01-01 | Sub-agents, knowledge and design come first. No product code until the design is done. | user |
| 2027-01-01 | The visual direction in `design/` is approved | user |
| 2027-01-01 | Roles: product manager finds and completes features, technical lead plans, senior engineers implement | user |
| 2027-01-01 | No CI for now. Checks run locally. | user |
| 2027-01-01 | Deadline: Tuesday 2027-01-05, 04:00 in Australia. Read as Sydney time, the earliest there: 2027-01-04 17:00 UTC. | user |
| 2027-01-01 | Finish each feature properly before starting the next one | user |
| 2027-01-01 | Finished work goes to `main` through a pull request and is merged without waiting. | user |

The ADRs are proposals until the user accepts them.

## Waiting for the user

| # | Question | Used until answered |
| --- | --- | --- |
| 1 | How is production PostgreSQL reached today: directly, through a local proxy, or SSH? | Direct or local proxy. SSH stays in Phase 4. |
| 2 | On production with no agent role, may the agent read with the human's role, or only draft? | The brief: read-only with a warning. Recommended: Draft. It is one policy setting, so either answer fits. |
| 3 | May the agent compare a masked column with a literal, `WHERE email = '…'`, without asking? | The brief: ask. Recommended: allow equality. Also one policy setting. |
| 4 | Is the product name Tandem final? The repository is called row-mate. | Tandem |

## Adding a fact

Facts age. Each one in `facts/` states the version and how it was checked: **tested** (ran it), **source** (read the code or specification) or **unverified** (believed, not checked). Fix or delete a fact that turns out wrong. Do not add what a reader can see in our own code.
