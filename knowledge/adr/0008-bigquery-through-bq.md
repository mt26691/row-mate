# 8. BigQuery through `bq`: one warm shell per source, and values from its log

Proposed, 2027-01-02.

**Situation.** Tandem never holds an access token (`SECURITY.md`), so BigQuery's API cannot be called from Rust. Google's `bq` signs in by itself, but each start takes 1.5 to 3 s, and what it prints has lost the fractions of a second, the order of the columns and one of two fields with the same name. Two things help, both run against a stand-in for the API (`facts/bigquery.md`): one process of `bq shell` answers a request in 10 to 110 ms, and with `--format=none --apilog=stderr` it writes each answer of the API as it is, one line each.

**Decision.**
- Everything goes through `bq`, started by the crate `google`.
- **One `bq shell` for each pair of account and paying project,** shared by all tabs and the catalog. It starts when the source is first used and serves lists, the state of a job, rows and cancel. It ends after 10 idle minutes and with Tandem, because its input closes, also after a crash. If it breaks, a new one starts: nothing lives in it.
- **The check and the start of a query are processes of their own,** because a command of the shell is one line and a statement is not. One process for the next check may be started ahead and wait for its input. One for a run never is.
- **Cancel never waits for the shell.** If that is busy, cancel gets a process of its own.
- **Values, names, order and number of rows come from the log line.** The first answer of each new shell is read strictly. If it does not look as expected, that shell is started again with `--format=json`, and every loss is named where it happens (BQ-8). It never falls back in silence, and never fails only because of the log.
- What comes out of this pipe contains statements and rows. It goes to the parser and into no log of ours.

**Rejected.**
- *The API from Rust, with a token from gcloud.* The quickest and cleanest way, but the token would be in our process. That is a rule of the brief.
- *What `bq` prints, alone.* No fractions of a second, so GRID-1 would be broken for every `TIMESTAMP`. It stays as the fallback.
- *A script of ours over the Python modules of `bq`.* It worked. But those modules change with each release, and the token would live in a process that runs our code.
- *One `bq` for each call.* Opening a dataset, a table and "Load more" would each take two seconds.
- *One shell for each tab.* About 100 MB each.
- *`--use_gcloud_config_cache`,* which saves half a second and writes the token to the disk.

**Cost.** We read a debugging output that Google promises to nobody. A shell has no exit code for a single command, so an error is known by its text or its JSON. It does one thing at a time. A run takes about two seconds longer than it must.

**Changes our mind.** A `bq` that offers `use_full_timestamp`, which is in its code already: then `json` has the fractions, though not the order. Or the user allows a token in memory: then the API replaces all of this behind the same connector.
