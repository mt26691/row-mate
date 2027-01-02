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
