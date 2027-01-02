# BigQuery facts

Tested with `bq` 2.1.42 of Google Cloud SDK 594.0.0 on Linux on 2027-01-01, against a local stand-in for the BigQuery API and with an invented login. **No real project was used.** So "tested" says what `bq` sends, prints and does. What BigQuery itself answers is known only from the description of the API inside the SDK ("source"), and the list at the end has to be tried on a real project. Google's documentation could not be opened from here.

## In short

- Everything we need goes through `bq`, without a token in Tandem: check, start with our own job id, limit, state, cancel, pages, lists.
- **The slowest point is the start of `bq`: 1.5 s at best here, 2 to 3 s while others build on this machine,** for each command. The processor time is the same 1.4 s, so a Mac may be quicker. One process of `bq shell` answers the same requests in 10 to 110 ms.
- `bq` prints rows without fractions of a second. Its log of the API's answers has them, with the order of the columns and the number of rows.
- The state of a job lives at BigQuery. What we lose, we find again by the job's id.

## The arguments

```text
bq --bigqueryrc=/dev/null --project_id=PAYS --format=json --headless=true --quiet=true --use_google_auth=true …
```

```text
check   … query --dry_run=true --use_legacy_sql=false --parameter=FILE
start   … --job_id=OURS --synchronous_mode=false query --use_legacy_sql=false --maximum_bytes_billed=N --parameter=FILE
state   … show --job=true PAYS:PLACE.OURS
cancel  … --synchronous_mode=false cancel PAYS:PLACE.OURS
rows    … head --job=true --start_row=500 --max_rows=500 PAYS:PLACE.OURS
```

The environment of the child:

| Variable | Why |
| --- | --- |
| `CLOUDSDK_CORE_ACCOUNT=…` | Chooses the account. `bq` has no argument for it. The user's configuration stays as it is. (tested) |
| **All that [`gcp-databases.md`](gcp-databases.md) sets for gcloud,** which the crate `google` does for both | See below |
| `CLOUDSDK_CORE_DISABLE_FILE_LOGGING=1` | **Otherwise each run of `bq` leaves an access token in plain text** in `logs/` of gcloud's folder: `bq` asks gcloud for it, and gcloud logs its own answer. The file here had mode 0644. (tested) |
| `CLOUDSDK_CORE_DISABLE_PROMPTS=1` | No question can wait for an answer. |
| `CLOUDSDK_CORE_DISABLE_USAGE_REPORTING=1`, `CLOUDSDK_COMPONENT_MANAGER_DISABLE_UPDATE_CHECK=1` | No usage report, no update notice. |
| `COLUMNS=100000` | `bq` breaks error texts at 80 columns, also inside names. With this they stay one line. (tested) |

**Who asks, and what it prints, is a matter of gcloud's configuration here too.** `bq` runs inside of gcloud's own code and asks `gcloud auth print-access-token` for the login. Tested on 2027-01-02, against the stand-in, each from the environment and from the configuration:

- An access token, a file with one, a file with another login, and a service account to act as: each wins over `CLOUDSDK_CORE_ACCOUNT`, and BigQuery is asked as somebody else, without a word or with a warning only. **Set to nothing in the environment, the named account asks,** whatever the configuration says. `auth/disable_credentials` changes nothing for `bq`.
- `log_http=true` in the configuration puts the request for the login on standard error, **with the refresh token.** `user_output_enabled=false` breaks every command: `bq` says that it has a bug. `show_structured_logs`, `verbosity` and `print_handled_tracebacks` change the error of a login as they do for gcloud. With our settings, nothing of this is left.
- **Limit: no impersonation in this version,** as for the lists of databases. So BigQuery is asked as the account that the source names, also if gcloud is set to act as a service account.
- **A password for gcloud's proxy is on the command line of `bq`'s child,** if it stands in the configuration (`proxy/password`): the wrapper passes it on as `--proxy_password=…`. It is the person's own setting, and every `bq` in their terminal does the same. To take it away would hide it, and then the proxy refuses us. (source)

## 1. The check before a run

- `query --dry_run=true` with `--format=json` prints the whole answer of the API. Needed are, under `statistics.query`: `statementType`, `totalBytesProcessed`, `totalBytesProcessedAccuracy`, `referencedTables`, `schema`, and `undeclaredQueryParameters`. (tested, the last one source)
- The accuracy is `PRECISE`, `LOWER_BOUND`, `UPPER_BOUND` or `UNKNOWN`. `totalBytesProcessed` can be missing. (source)
- `statementType` has one word for each kind: `SELECT`, `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `CREATE_TABLE`, `CREATE_TABLE_AS_SELECT`, `EXPORT_DATA`, `CALL`, `SCRIPT` and many more. Two statements are `SCRIPT`. Treat an unknown word as "not a `SELECT`". (source)
- A `schema` comes only from a successful check of GoogleSQL. (source) So for a script expect none, and read the schema with the rows. (unverified)
- An invalid statement gives the error that the run would give, and no job. (source) The error is text on standard output, exit code 1. (tested)
- What `referencedTables` says for a wildcard table, a view and `INFORMATION_SCHEMA`, and how many bytes a script reports. (unverified)
- Without `--use_legacy_sql=false` the API takes the old language. Always send it. (source)
- Legacy `#legacySQL` in the first line of a statement may still choose the old language. (unverified)

## 2. Starting

- **The statement goes in through standard input.** `bq` reads it there when the command has no text. It was in no command line of any child. (tested) An empty input is an error, exit code 1. (tested)
- `--synchronous_mode=false` prints the job as JSON and ends, exit code 0, as soon as BigQuery has taken it. The job carries the place in `jobReference.location`. (tested) Leave out `--location`, and BigQuery chooses it from the data. (unverified)
- **The same job id cannot run twice:** exit code 2, "Already Exists: Job …". (tested)
- `bq` itself sends a request again after a lost connection. Then "Already Exists" can come for our own first try. So after this error, and after every doubtful end, ask for the state of that id. (source)
- A job id has letters, digits, `_` and `-`, at most 1,024. (source) Write it down before the start.
- `--maximum_bytes_billed=N` reaches BigQuery as the limit of the job. (tested) Above it the query fails without a charge. (source) **A limit of 0 is silently left out.** (tested)
- `--project_id` is the project that pays and wins over the configuration. (tested) Without one anywhere: "Cannot start a job without a project id.", exit code 1. (tested)
- `--label=key:value`, `--use_cache=false`, `--job_timeout_ms=N` and the global `--dataset_id=D` for short names arrive as given. Without `--use_cache` nothing is sent, and BigQuery uses its cache. (tested)
- `--create_session=true` and `--session_id=ID` arrive too. So temporary tables and variables over several runs look possible. (tested that they are sent, the rest unverified)

**Parameters: always as a file.** `--parameter=/absolute/file.json`, a list as in the API:

```json
[{"name": "a", "parameterType": {"type": "INT64"}, "parameterValue": {"value": "9007199254740993"}},
 {"name": "b", "parameterType": {"type": "ARRAY", "arrayType": {"type": "INT64"}}, "parameterValue": {"arrayValues": []}},
 {"name": "c", "parameterType": {"type": "STRING"}, "parameterValue": {"value": null}}]
```

- It arrives letter by letter: big numbers, NULL, the text `NULL`, empty text, arrays with elements, empty arrays. Without `name` they are for `?`. (tested)
- The file must be a real one. `/dev/fd/3` fails, because a child of the wrapper reads it. (tested) So write it with mode 0600 into a folder of our own, and delete it once `bq` has ended.
- The form `--parameter=name:TYPE:value` is unfit: everyone on the machine can read it with `ps`, the text `NULL` becomes NULL, an empty array becomes an empty object, and a value without a colon that is the name of a file makes `bq` read that file. (tested)

## 3. While it runs

- `show --job=true` gives `status.state` (`PENDING`, `RUNNING`, `DONE`) and, as BigQuery fills them, `statistics.query.queryPlan` and `timeline`. (tested) BigQuery gives no percentage. (source)
- **`DONE` does not mean success.** A failed job has `status.errorResult` with `reason`, `message` and sometimes `location`. Bytes billed and cache: `statistics.query.totalBytesBilled`, `cacheHit`. (source)
- The place of a mistake is only in the text, as `at [line:column]` at its end. (source) Whether the column counts letters, UTF-16 units or bytes is open. (unverified)
- Reasons worth a sentence of ours: `invalidQuery`, `notFound`, `accessDenied`, `stopped` (source), and `bytesBilledLimitExceeded`, `quotaExceeded`, `rateLimitExceeded`, `resourcesExceeded`, `responseTooLarge`. (unverified) A missing filter on the partition column probably has the reason `invalidQuery`, and only the text tells. (unverified)
- Cancel: exit code 0, the job as JSON, **and after it a line of plain text** such as "Job cancel has been requested.". Then the job becomes `DONE` with the reason `stopped`. An unknown id: exit code 2. (tested) "Cancelled jobs may still incur costs." (source)
- **Ending `bq` never cancels the job.** After SIGINT, SIGTERM and SIGKILL no request to cancel was sent. (tested)
- One `bq` is four processes at times: a shell, a wrapper, `bq`, and gcloud. Killing only the first left two that went on asking. Give each call a process group of its own and end the group: nothing was left. (tested)
- The job is found by its id from any new process. (tested) BigQuery keeps what it knows of a job for six months. (source) Outside the regions `US` and `EU` the place is needed, so write down the place with the id. (source)
- If Tandem died before the start was answered, the place is not known. Then `ls --jobs=true` lists one's own jobs, newest first. (tested that it lists; the order is source)
- A script has child jobs: `ls --jobs=true --parent_job_id=ID` gives each with its kind and its first line in the text. (tested)
- **No command of `bq` has a time limit.** Against a server that took the connection and said nothing it hung for more than 6 minutes, until it was killed. Tandem needs limits of its own. (tested)

## 4. Rows

- `head --job=true --start_row=S --max_rows=500` reads a finished job from row S, without a new job. Past the end: `[]`. If BigQuery sends less than asked, `bq` goes on with the next page itself. (tested) The first answer can be shorter than the page because one answer has at most about 10 MB. (source)
- On a job that still runs: "is not done", exit code 1. On a failed one: its error, exit code 1. (tested)
- A result of `INSERT` and the like has no rows. `head` answers with what the API gives. Do not ask: the kind is known from the check.
- How long a result can be read, and by whom: about a day, in an anonymous table of the person who ran it. (unverified)
- A table without a query, for free: `head --start_row=S --max_rows=N PROJECT:DATASET.TABLE`. That is two requests, one for the rows and one for the columns. (tested) Probably not for views, which store no rows. (unverified)
- 100,000 rows with 13 MB took 0.9 s longer than one row, and `bq` took 205 MB of memory. (tested)

What the formats do to the values: (all tested)

| | `json`, `prettyjson` | `csv` | `pretty` |
| --- | --- | --- | --- |
| `INT64`, `NUMERIC`, `BIGNUMERIC` | exact, as text | exact | exact |
| `FLOAT64` with `NaN`, `-Infinity`, 1.79E308 | as text | as text | as text |
| `TIMESTAMP` | **whole seconds** | whole seconds | whole seconds |
| `DATE`, `TIME`, `DATETIME` | exact, with microseconds | exact | exact |
| `BYTES` | Base64 | Base64 | Base64 |
| `JSON`, `INTERVAL`, `GEOGRAPHY` | the API's text | same | same |
| `NULL` against empty text | `null` and `""` | **both empty** | `NULL`, the same as the text `NULL` |
| `STRUCT`, `ARRAY` | objects and lists | **refused** | JSON as text |
| Order of the columns | **by name** | as in the result | as in the result |

- The fraction of a second is cut in every format, also inside `ARRAY`, `STRUCT` and `RANGE`. A `TIMESTAMP` outside the years that Python knows becomes `<date out of range for display>`. No flag changes that in this version. (tested) The code has a switch ready, `use_full_timestamp`, "full precision ISO8601 string", but no command offers it yet: `--use_full_timestamp=true` is an unknown flag. (tested) A later SDK may bring it, so look for it after each update.
- `json` has no schema and no number of rows. Two fields with the same name become one. (tested)

**The answer of the API as it is:** `--format=none --apilog=stderr` prints nothing on standard output and each answer of the API as one line on standard error. (tested)

```text
I0101 23:11:02.512345 139873 model.py:196] b'{"kind": "bigquery#getQueryResultsResponse", "schema": …, "totalRows": "1700", "rows": […]}'
```

- It has all that `json` loses: the schema with its nested fields, the order of the columns, the total, the token of the next page, two fields of one name, and the `TIMESTAMP` as seconds with a fraction, such as `1.772323199123456E9`. Errors are there as JSON, with reason and place. (tested)
- The text between the quotes is a Python literal of bytes: `\n`, `\'`, `\\`, `\xe1` have to be undone. We need a small reader for it. (tested)
- No token and no header of the request was in it. The statement is, so this pipe never goes into a log of ours. (tested) Never use `--httplib2_debuglevel`: that prints headers. (source)
- **It is a log and no promise.** A new SDK can change it. So Tandem should try it once when it connects, and if the line looks different fall back to `json` and say "to the second" in the head of the column.
- As a number with 16 digits a `TIMESTAMP` is exact to the microsecond between the years 1684 and 2255. What BigQuery writes for others is open. (unverified)

## 5. Lists

| What | Arguments | Requests |
| --- | --- | --- |
| Projects | `ls --projects=true --max_results=10000` | one for each page |
| Datasets | `ls --datasets=true --max_results=10000 PROJECT:` | one for each page |
| Tables, views | `ls --max_results=100000 PROJECT:DATASET` | 3 for 3,000 tables |
| One table | `show PROJECT:DATASET.TABLE` | 1 |
| Only its columns | `show --schema=true PROJECT:DATASET.TABLE` | 1 |
| Functions | `ls --routines=true PROJECT:DATASET` | (source) |

- **Without `--max_results` only the first 50 come, and nothing says that there are more.** (tested)
- The list of tables has name, kind (`TABLE`, `VIEW`, `MATERIALIZED_VIEW`, `EXTERNAL`, `SNAPSHOT`) how it is partitioned and clustered, and whether it demands a filter on the partition column. It has **no columns, no size and no description**. Those need `show` for each table: description, columns with nested fields and their descriptions, rows, bytes. (tested)
- So reading all columns of a dataset of 3,000 tables takes 3,000 requests. The other way is a query on `INFORMATION_SCHEMA.COLUMNS`, which is a job, and is billed with at least 10 MB. (unverified)
- The list of projects shows those where the account may see BigQuery, and not one that only shares a dataset. (source) A project can be typed by hand.
- Lists and `show` are no jobs. That they are free is the common understanding. (unverified)
- `--print_last_token=true` and `--page_token=…` page by hand. (tested)

## 6. Time

| | Here |
| --- | --- |
| One `bq` command, best run | 1.45 s, of which 1.4 s are processor time |
| The same at a load of 14 to 19 on four cores | 2.2 to 3.2 s |
| Of it, asking gcloud for the login | 0.55 s |
| `bq shell`: start to first question | 1.6 s, once |
| `bq shell`: one `head`, `show`, `ls`, `cancel` | 10 to 110 ms |
| `bq query` that was started before and waits for its input | 1.0 to 1.3 s where a new one took 2.2 s. Job id, limit and file of parameters are fixed when it is started, so it serves a check, or a run with the usual limit. |

- If every click cost a second and a half, opening a dataset, a table and "Load more" would each feel stuck, and a check after each pause in typing would always be late. So do not start a process for each click.
- **`bq shell` serves many requests in one process.** It reads one command in each line from standard input and prints `PROJECT> ` when it is ready for the next one, also into a pipe. It ends when its input is closed, so it ends with us, also after a crash. With `--format=none --apilog=stderr` it gives raw answers. (tested)
  - It gets a new token through gcloud by itself when the old one runs out. That request takes 1.2 s, the next is fast again. When the login has expired, the request fails with the same text as elsewhere, and the shell stays usable. (tested)
  - There is no exit code for a single command: an error is the text "BigQuery error in … operation: …". (tested)
  - Flags before the command, such as `--job_id` and `--location`, hold for the whole life of the shell. The place goes into the name instead: `PROJECT:PLACE.JOB`. That works for `show`, `head` and `cancel`. (tested)
  - One command is one line, so a statement with line breaks cannot go in. **Check and start need a process of their own.** (tested)
  - It takes about 100 MB of memory in two processes. So one for each source, not one for each tab. (tested)
- A script of our own over the modules of `bq`: five lines that replace one function and start `bq` as usual printed the `TIMESTAMP` with all digits. (tested) So it is possible, and Tandem itself would still hold no token. Against it: the modules are not made for others and change with each release, we would ship a script for Google's Python, and **the token would live in a process that runs our code**. The log gives the same values without that.
- `--use_gcloud_config_cache=true` saves the half second of gcloud, but writes the token into `~/.bigquery/`. Not for us. (tested)
- Calling the API from Rust would need the token in Tandem. Ruled out.

## 7. What it writes, and how it fails

- Files: only in gcloud's own folder, as every gcloud command does: `access_tokens.db`, `default_configs.db`, `gce`, `.last_survey_prompt.yaml`, and the logs named above. Nothing in the home folder. (tested)
- No first question, also with an empty home folder. (tested)
- **`~/.bigqueryrc` changes every flag that we do not give,** also a destination table. `--bigqueryrc=/dev/null` or `BIGQUERYRC=/dev/null` switches it off. An unknown flag in it ends `bq` with exit code 1. (tested)
- **With an impersonated service account the wrapper puts the token on the command line of its child,** where `ps` shows it to everyone. `--use_google_auth=true` avoids it, works with an ordinary login too and takes no longer. (tested)
- "You have encountered a bug in the BigQuery CLI" comes with the whole command line. That is one more reason to keep values out of it. (tested)
- `gcloud config list` asks Google for the project, and took 30 s without a network. `gcloud config get account` and `gcloud auth list` do not. (tested)

**Errors of BigQuery are on standard output, and standard error is empty. Errors of the login are the other way round.** Read the exit code first. (tested)

| What happened | Exit | Where | Time here | How to know it |
| --- | --- | --- | --- | --- |
| Table or job not found, id taken | 2 | output | 1.5 s | `Not found: …`, `Already Exists: …` |
| Permission missing | 1 | output | 1.5 s | `Access Denied: …` |
| API switched off | 1 | output | 1.5 s | `has not been used in project … or it is disabled` |
| Quota used up | 1 | output | 1.5 s | `Quota exceeded: …` |
| Too many at once | 1 | output | 5.7 s, 4 tries | `Exceeded rate limits: …` |
| BigQuery busy (503) | 1 | output | 11 s, 4 tries | its text |
| Connection dropped | 1 | output | 11.5 s, 8 tries | `Could not connect with BigQuery server …` |
| Login expired | 1 | error | 0.5 s | `There was a problem refreshing your current auth tokens`, `Reauthentication failed` |
| No account | 1 | error | 0.5 s | `You do not currently have an active account selected.` |
| Login refused by BigQuery (401) | 1 | output | 3.1 s | `Invalid Credentials` |
| No network | 1 | output | up to 8 s | `Cannot contact server`, or the "bug" text with `Traceback` |

With the raw answers the reason is a field and needs no guessing from text.

## 8. What of `connector-api` fits

| Part | Fits? |
| --- | --- |
| `Connector`, one in the app | Yes. `connect` can be instant, because there is no server session. It should start the shared `bq shell` in the background. |
| `read_address`, `find_sources` | `find_sources` reads files of this machine. The projects of an account need a network and a choice before, so that is another call (see `gcp-databases.md`). |
| The password | `None` always. But `PasswordState::NotGiven` makes the interface speak of a password, and `ConnectCause::WrongPassword` is wrong here. Needed: a login that lives elsewhere, and the cause "login expired". |
| `SourceConfig` | Needs a second variant: account, project that pays, dataset for short names, projects to show, limits. `is_same_login`, the form and the error texts take the one variant apart with `let` and will not compile then, which is good: each place has to decide. |
| `Session`, one for each tab | As a handle yes. It must not be a process of its own (100 MB each). "Whoever drops the run must drop the session" ends our process but **not the job**: dropping has to cancel, or the query goes on and costs. |
| `Session::run` | Partly. The job id must be known to `runtime` **before** the start, so that it can be found after a crash. The bytes billed come at the end. Neither has a place in `RowSink` or `RunSummary`. |
| `limit_reached(left)` | Yes, with a very long `left`: nothing is held open. Better is a way to read a finished job from row N, which also serves "after a restart". |
| A check before the run | **Missing.** Something like `check(statement)` with bytes, how sure, kind, columns, tables, parameters, or the error. |
| `Capabilities` | Missing: has a check with a size, can read a finished run again, needs a password, only reads. |
| `Language` | The trait fits; the implementation is new. `quick_look` can stay careful, since the check gives BigQuery's own word for the kind. |
| `RelationRef` | Has schema and name. BigQuery has project, dataset, table. Either `schema` holds `project.dataset`, or there is one more field. I would take the first: it is one step to quote in `build`, and core stays as it is. |
| `CatalogScope::Schemas` | Yes, as datasets. `SchemaInfo::tables` is a number that is not known before the dataset is opened: it must become optional. |
| `CatalogScope::Schema` | **No.** It promises "everything, and nothing that has to be read later". Columns need a request for each table. Needed: a third scope for one relation, and `columns` that can be "not read yet". Search and completion have to live with that. |
| `Relation`, `Column` | Nested fields can be a type name such as `STRUCT<a INT64, b ARRAY<STRING>>`, or children. Partitioning by a column has no list of partitions. Snapshots have no kind. |
| `DatabaseError` | `code` is an SQLSTATE: the reason goes there. `position` is a byte: it has to be worked out from line and column. New causes: over the limit, quota used up, filter on the partition column missing. |
| `SourceReport` | No: no count of tables, no role. The account, the project and whether a query may run there. |
| `RowBatch`, `ColumnKind` | Yes. Text or native, from batch to batch, is just right. `STRUCT` and `ARRAY` as `Json`. |

## Advice

1. One `bq shell` for each source, started when the source is opened, for lists, state, rows and cancel, with raw answers. If it breaks, start a new one: nothing is lost.
2. Check and start as processes of their own, with the statement on standard input. Keep one check, and one run with the usual limit, started and waiting, so that the person waits about one second and not two.
3. Write down project, place and job id before the start. After every doubt ask for the state and never send again.
4. Time limits of our own on everything: 60 s for a list, 30 s for a state.
5. Test the line of the raw answer at each connect, and name the SDK's version in the diagnostics.

## To be checked on the user's Mac with a real project

`P` is a project, `D.T` a table, `J` a job id. `BQ` stands for `bq --bigqueryrc=/dev/null --project_id=P --format=json --headless=true --quiet=true --use_google_auth=true`. Everything here is free, except where it says so.

| Question | Command |
| --- | --- |
| How long does one command take? It was never measured on an idle machine. | `time BQ ls --max_results=1` |
| Does the login work as it is, also with `--use_google_auth=true`? | The same |
| What does a check of a plain, a clustered and a wildcard table say, and how sure is it? | ``echo 'SELECT * FROM `P.D.T`' \| BQ query --dry_run=true --use_legacy_sql=false`` and the same with `T_*` |
| A view, `INFORMATION_SCHEMA.COLUMNS`, two statements, `CREATE TEMP FUNCTION` above a query, a first line `#legacySQL` | The same command |
| Does a check say that the cache will answer? | The same command, for a query that ran a minute ago |
| How is the column in `at [line:column]` counted? | `echo "SELECT 'ấ𝄞', nix" \| BQ query --dry_run=true --use_legacy_sql=false` |
| Which text and reason has a missing filter on the partition column? | A check of a table that demands one |
| Does BigQuery find the place by itself, and does the answer carry it? | `echo 'SELECT 1' \| BQ --job_id=J --synchronous_mode=false query --use_legacy_sql=false --maximum_bytes_billed=20000000` on data outside `US` (reads what the query reads) |
| Is the limit enforced, and what does it say? | The same with a large table and `--maximum_bytes_billed=1` (must cost nothing) |
| Does the raw answer look as described, and has `TIMESTAMP` six digits? | `bq --bigqueryrc=/dev/null --project_id=P --format=none --apilog=stderr --headless=true head --job=true --max_rows=5 J` |
| The largest page | The same with `--max_rows=100000`, and count the lines |
| Very old and very late times | A job with `SELECT TIMESTAMP '0001-01-01', TIMESTAMP '9999-12-31 23:59:59.999999'` |
| Can rows be read after a day? | The command for rows, 20 and 30 hours later |
| Cancel, and what was billed | Cancel a long query, then `BQ show --job=true J` (**can cost up to the full price**) |
| The login runs out in a `bq shell` | Leave one open for 2 hours, then `ls` |
| Lists | `BQ ls --projects=true --max_results=10000`, `BQ ls --datasets=true --max_results=10000 P:`, `BQ ls --max_results=100000 P:D` |
| Without permission to run queries | The check in a project where the account may only look |
| For a later version: does a service account that is impersonated work? | `CLOUDSDK_AUTH_IMPERSONATE_SERVICE_ACCOUNT=… BQ ls --max_results=1`, and look at `ps` meanwhile |
