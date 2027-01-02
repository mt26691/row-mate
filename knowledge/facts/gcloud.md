# gcloud facts

Tested with Google Cloud SDK 594.0.0 on Linux on 2027-01-01, against a local stand-in for the Logging API. No real project was used.

- Output arrives page by page. With a 3 second delay before page 2, the first 1,000 entries were readable after 0.7 s. No unbuffering flag is needed. (tested)
- One request asks for at most 1,000 entries. `--limit=2000` made 2 requests. (tested)
- When the server returns short or empty pages, gcloud keeps asking. `--limit=1000` made 5 requests in that case. **The cost of a run is not known in advance.** (tested)
- With invalid credentials it prints `[]` to standard output and exits with 1. Never show "no entries" before reading the exit code. (tested)
- `CLOUDSDK_AUTH_ACCESS_TOKEN` in the environment wins over `--account`. Remove it from the child's environment. (tested) `CLOUDSDK_AUTH_ACCESS_TOKEN_FILE` and `CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE` win over it too. (source, `core/credentials/store.py`)
- The composed filter reaches the API unchanged, including the closing parenthesis on its own line after a `--` comment. (tested)
- `--freshness` adds a one-day limit when the order is descending and the filter does not contain the word `timestamp`. Our filters always contain it. (source)
- `--bucket`, `--location` and `--view` read from a log bucket, which central logging setups need. (source)
- Starting gcloud alone took about 0.45 s here. Measure it on the user's Mac. (tested)
- Google documents 60 `entries.list` requests per minute per project. Everyone using that project shares it. (source, quota page)
- A filter has at most 20,000 characters, and an empty one is allowed and matches everything. (source, description of `ListLogEntriesRequest` in the SDK)

Added on 2027-01-02, with the same version and a stand-in for `entries.list` on this machine, an invented login and an empty configuration folder. The scripts were not kept: T2201 builds them again as tests.

- **The filter can come through the input,** so that no list of processes shows it: `gcloud logging read --flags-file=- --project=… --account=…`, with two lines of YAML as the input, `? "FILTER"` and `: null`. The filter is written as a JSON string in ASCII. It reached the API letter by letter: 33,000 characters, a leading `-`, a line `--limit=3`, quotes, backslashes, a tab, U+2028, U+007F and an emoji. (tested) gcloud's help only describes flags in such a file, so a newer version may refuse it. (source, `calliope/cli.py`)
- The shorter `{"FILTER": null}` fails above about 1,000 characters, which is a limit of YAML for keys. Written directly instead of in ASCII, U+007F is refused. (tested)
- **Python holds back the first 8 KB.** Ten entries of a first page came only after 4.8 s, together with the second page. With `PYTHONUNBUFFERED=1` they came after 0.4 s. The line above about the first 1,000 entries holds because they are larger than that. (tested)
- **While Google finds nothing, gcloud is silent.** Five empty pages of 1.5 s each, then one entry: 9.6 s without a byte, and 6 requests. Silence does not mean that gcloud hangs. (tested)
- **A used-up quota costs more requests.** After a 429, gcloud asked four more times and gave up after 35 s. What had arrived came out as a whole array with its closing bracket, and exit code 1. (tested)
- A filter that Google refuses ends with exit code 1, `[]`, and `ERROR: (gcloud.logging.read) INVALID_ARGUMENT:` followed by Google's words. The words themselves were invented here. (tested)
- `--limit=1001` makes two requests, for 1,000 and for 1. So whether there is more after a full page costs one request to know. (tested)
- Timestamps keep their nine digits. In `jsonPayload`, 8841, 8841.0, 8841.5 and 9007199254740993 come out as they went in. Keys are sorted by name. (tested)
- Entries with the same timestamp come in the order of their `insertId`. (source, description of `ListLogEntriesRequest` in the SDK)

## The query language

Added on 2027-01-02 for T2203. Google's page "Logging query language" cannot be reached from here. **(said)** means that a web search quoted or retold it, so it is second-hand. Nothing here was tried against Google.

- `--` starts a comment that goes to the end of the line. Comments stand at the beginning, between words and at the end, and count for the 20,000 characters. (said) The older page "Advanced logs queries" says that there are none.
- `AND`, `OR` and `NOT` count only in capitals. In small letters they are words to search for. `NOT` binds most, then `OR`, then `AND`. A missing operator means `AND`. (said) So `a OR b AND c` is `(a OR b) AND c`, other than in SQL.
- These need `"…"`: text that begins with `+`, `-` or `.`, or has one of `~ = ( ) : > < , . *` in it. A `"` inside gets a backslash before it. (said)
- Names of Google's own fields are read as `camelCase` exactly, or as `snake_case` in any case. So `TIMESTAMP` is the field `timestamp`. Keys in `jsonPayload` and `labels` have to be exact. A part of a path with special characters stands in `"…"`. (said)
- A function can take the field too: `CAST(timestamp, STRING) =~ "…"`. (said) We do not count that as setting the range.
- **gcloud adds a day by itself if the filter does not have the word `timestamp` in small letters.** `TIMESTAMP>="2020-01-01T00:00:00Z"` becomes `timestamp>="<a day ago>" AND TIMESTAMP>=…`, and older entries are missing in silence. The word in a comment is enough to stop it. It also puts no brackets around the filter: `a OR b` becomes `timestamp>="…" AND a OR b`. (tested, by calling `MakeTimestampFilters` and `JoinFilters` of `command_lib/logs/read.py`)

What nobody says, and what the code does about it:

| Question | What we do |
| --- | --- |
| Is `'…'` a string? | It gets no colour. Brackets have to be right in both cases. |
| Is `--` inside a word a comment, as in `a=b--c`? | It belongs to the word, because comments stand between words. The rest of the line has no colour. |
| May a string go over a line break? | Yes. If not, Google refuses the filter. |
| Which numbers are there? | Digits with a fraction and an exponent, and a `-` directly behind a comparison. Everything else has no colour. |
| Is another space than that of ASCII a space? | No, it is a letter, except around the whole filter. |

## What it writes

Added on 2027-01-02 for T2202, with gcloud 594.0.0 and its own printer for JSON, called with invented entries.

- Each entry comes in one go, two spaces to the right, and the comma behind it only with the next one. `[]` stands in one line. So an entry is whole with its last bracket, and there is no need to wait for the comma. (source, `core/resource/json_printer.py`, and tested)
- It is UTF-8. Letters such as `ế`, U+2028 and U+007F come as they are, control characters as `\u0001`. So a line break in the output is never part of a text. (tested)
- An entry has about 256 KiB at most, one of an audit log 512 KiB. (said, by Google's page "Quotas and limits") Even if each byte of it were written as `\u0001`, it would stay far below our limit of 16 MiB.
- `serde_json` 1.0.158 finds the end of a `RawValue` in a loop, without a limit for the depth, and does not read its numbers. (source, `ignore_value` in `de.rs`, and tested with 100,000 brackets) The feature `raw_value` was already on in the app, through GPUI.
