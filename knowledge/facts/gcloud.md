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
- The 20,000 character filter limit was not confirmed. (unverified)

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
