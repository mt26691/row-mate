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
| `proof/` | You touch classification or masking |
| `adr/` | You are about to question a decision, or make a new one |
| `facts/` | You use GPUI Kit, PostgreSQL, gcloud, rmcp, tokio, SQLite, the keychain or cargo |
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
| 2027-01-01 | A run of the human stops at 500 rows, as in DataGrip, and no longer at 10,000. Agents keep their 1,000. | user |
| 2027-01-01 | SQL gets its colours in S2, and no longer in S11 | user |
| 2027-01-01 | Sources can be put into groups with names of one's own (SRC-8) | user |
| 2027-01-01 | Every source starts at Off for agents, and the human turns each one on. The brief had Read on production and Write with approval elsewhere, which would show an agent everything from its first call. See question 11. | Claude |
| 2027-01-01 | Tandem can query BigQuery (BQ-1 and on). The brief had it under "Not in v1". | user |
| 2027-01-01 | Tandem finds the databases of a Google Cloud project: AlloyDB, Cloud SQL for PostgreSQL, BigQuery (GCP-1 and on) | user |
| 2027-01-01 | Their order: finding databases (G1) right after S2, BigQuery (B1) right after S3. The user asked for both, so they do not wait for S6 as the product manager proposed. | Claude |

The ADRs are proposals until the user accepts them.

## Waiting for the user

| # | Question | Used until answered |
| --- | --- | --- |
| 1 | How is production PostgreSQL reached today: directly, through a local proxy, or SSH? | Direct or local proxy. SSH stays in Phase 4. |
| 2 | On production with no agent role, may the agent read with the human's role, or only draft? | The brief: read-only with a warning. Recommended: Draft. It is one policy setting, so either answer fits. |
| 3 | May the agent compare a masked column with a literal, `WHERE email = '…'`, without asking? | The brief: ask. Recommended: allow equality. Also one policy setting. |
| 4 | Is the product name Tandem final? The repository is called row-mate. | Tandem |
| 5 | Which DataGrip keymap do you use? | The macOS default |
| 6 | Are your logs in the project itself or in a central log bucket? | In the project; bucket fields are optional |
| 7 | Is there a PgBouncer in transaction mode in front of production? | No; the source has a setting for it |
| 8 | On Linux, two libraries have a mistake of a few lines each. `zed-xim-ctext` (MIT) loses letters of Vietnamese typed on X11. `cosmic-text` (MIT or Apache-2.0) leaves out a number that stands before the first Hebrew or Arabic letter of a line, so the editor can show less than what is sent. May we keep corrected copies in this repository, and report both to their authors? | No copies here and no reports. macOS is not affected. The grid works around the second one, the editor cannot. The first fix is used for our own tests only. |
| 9 | Do ⌘3 for the list of all tabs and ⇧F6 for renaming a tab fit what your hands know from DataGrip? | Yes, until you say otherwise |
| 10 | When Tandem asks for a password it does not have, should it be kept in the keychain unless you choose otherwise? | Yes. The other choice keeps it until you quit |
| 11 | Should every source be off for agents until you turn it on, or start at Read on production and Write with approval elsewhere, as in the brief? | Off for every source |
| 12 | How do you reach AlloyDB from your machine today: over a VPN, with Google's Auth Proxy, or through another machine? And with a role and password, or your Google account? | Over a VPN or a proxy you start yourself, with role and password. If it is Google's proxy, Tandem starting it (G2) follows directly. |
| 13 | Does your BigQuery project pay by the bytes read or for reserved capacity, and how much does a usual query of yours read? | By the bytes. Runs up to 20 GiB without asking, asks above, refuses above 1 TiB. Each source can change both. |
| 14 | BigQuery's own command cuts fractions of a second from every timestamp. Is that good enough? | Yes, and the column says so. `STRING(created_at)` in the query shows all of it. |

## Adding a fact

Facts age. Each one in `facts/` states the version and how it was checked: **tested** (ran it), **source** (read the code or specification) or **unverified** (believed, not checked). Fix or delete a fact that turns out wrong. Do not add what a reader can see in our own code.
