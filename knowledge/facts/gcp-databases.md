# Facts about the databases of a Google Cloud project

Tested with Google Cloud SDK 594.0.0, `alloydb-auth-proxy` 1.19.0 and `cloud-sql-proxy` 2.28.4 on Linux on 2027-01-01, against a local stand-in for the APIs and with an invented login. **No real project was used.** The proxies were built from their source and led through a stand-in for an instance, with real TLS, to a real PostgreSQL 16. What needs a real project or a Mac is the list at the end.

**What "(tested)" says and what it does not.** It means the real gcloud or the real proxy in front of our own server. So it says what gcloud makes of an answer, and never what Google answers. Google's own sentences in this file are from its documentation, from the source of gcloud, or from reports of other people, and where nothing is said they are our guess. Nobody here has seen one of them.

## In short

- Three calls of gcloud, side by side, find all there is. Each takes 1 to 2 s here, at a load of 13 to 20 on four cores.
- **gcloud can switch an API on, and did so when a `y` was on its standard input.** `--quiet` rules it out.
- **When a region of Cloud SQL does not answer, gcloud says nothing.** Its instances are simply missing. So "gone" needs a second question for each instance.
- Through both proxies, queries and cancel work as with any local PostgreSQL, TLS off.
- Google's proxies go on running when their parent crashes.

## 1. The lists

```text
gcloud auth list --format=json --quiet
gcloud projects list                                    --account=A --format=json --quiet
gcloud alloydb clusters list                --project=P --account=A --format=json --quiet
gcloud alloydb instances list --cluster=- --region=- --project=P --account=A --format=json --quiet
gcloud sql instances list                   --project=P --account=A --format=json --quiet
gcloud alloydb instances describe I --cluster=C --region=R --project=P --account=A --format=json --quiet
gcloud sql instances describe I             --project=P --account=A --format=json --quiet
gcloud version                                                       --format=json --quiet
gcloud sql databases list --instance=I      --project=P --account=A --format=json --quiet
bq ls --datasets=true --max_results=10000 P:            (see bigquery.md)
```

The environment of the child:

- **Set to nothing, and not left out,** so that the account that we name answers or nobody does: `CLOUDSDK_AUTH_ACCESS_TOKEN`, `…_AUTH_ACCESS_TOKEN_FILE`, `…_AUTH_CREDENTIAL_FILE_OVERRIDE` and `…_AUTH_IMPERSONATE_SERVICE_ACCOUNT`. Each wins over the account, and all but the first can also stand in the configuration, where leaving out the variable changes nothing. gcloud takes an empty one as none. (tested for each, from the file and from the environment) The same for `…_AUTH_AUTHORITY_SELECTOR`, `…_AUTH_AUTHORIZATION_TOKEN_FILE` and `…_CORE_API_KEY`, which add a second identity to the request (the key: tested, the others: source), and `CLOUDSDK_AUTH_DISABLE_CREDENTIALS=false`, as with `true` gcloud asks as nobody. (tested)
- Set as locks and for silence: `CLOUDSDK_CORE_DISABLE_PROMPTS=1`, `CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API=0`, `CLOUDSDK_CORE_DISABLE_FILE_LOGGING=1`, `CLOUDSDK_CORE_DISABLE_USAGE_REPORTING=1`, `CLOUDSDK_COMPONENT_MANAGER_DISABLE_UPDATE_CHECK=1`.
- **Set because the person may have set something else in their own configuration:** `CLOUDSDK_CORE_VERBOSITY=warning`, as `error` hides the warning about a silent region and `none` the reason of an error too; `CLOUDSDK_CORE_USER_OUTPUT_ENABLED=true`, as `false` gives exit code 0 and nothing on standard output; `CLOUDSDK_CORE_CONSOLE_LOG_FORMAT=standard`, as `detailed` puts the date before `WARNING:`. (tested) The rest of `core` in `core/properties/sections/core.py` was read for others:
  - `show_structured_logs=never`: as `always` or `log`, every warning and error is a line of JSON, without `ERROR:`. (tested)
  - `log_http=false`, `log_http_redact_token=true`, `log_http_show_request_body=false`, `log_http_streaming_body=false`: **otherwise each request stands on standard error, the one for the login with its refresh token, and with the second one off the access token too.** (tested)
  - `print_handled_tracebacks=false`, `print_unhandled_tracebacks=false`, `parse_error_details=true`: more or other text after the error. (tested, the last one made no difference here)
  - `disable_command_lazy_loading=false`: as `true`, each call first loads all commands that there are, and `gcloud version` takes two minutes. (tested)
  - `CLOUDSDK_BILLING_QUOTA_PROJECT=CURRENT_PROJECT`: a person or a company can let another project pay, with `billing/quota_project`. That one then goes out with every request as `x-goog-user-project`, also to AlloyDB, and an API that is off there reads like one that is off in ours. (tested) With our value it is as if nobody had set it, for `bq` too. (source) **Limit:** who may not use the project that we name for its quota, and has set another one because of that, gets a refusal from Cloud SQL. (unverified)
  - `lint=none`: with `AddCacheUpdater` every list of ours fails. (tested)
  - `CLOUDSDK_CORE_DRY_RUN=0`, which is no property: with `1` gcloud asks nobody, prints nothing and ends with 0. (tested)
  - Without an effect on our calls: `color_theme`, `interactive_ux_style`, `display_hints`, `format`, `default_format`. `--format=json` wins over the last two. (tested, `default_format` only read in the source)
- **Who gcloud acts as, it says itself:** `gcloud config get auth/impersonate_service_account --format=json --quiet`, 1 s and no network. A text, or `[]` and `(unset)` on standard error. The value can be a chain with commas; the last one is who acts. (tested, the chain from the source)
- **Limit: Tandem does not impersonate in this version.** Who has a role only as the service account that gcloud is set to act as gets a refusal. The refusal names that account, and Tandem asks gcloud for it only then. To act as it in Tandem, sign in with a key or with a login that has the role itself.

Standard input is `/dev/null`. For a stand-in: `CLOUDSDK_API_ENDPOINT_OVERRIDES_ALLOYDB`, `…_SQL`, `…_CLOUDRESOURCEMANAGER`, `…_SERVICEUSAGE`, each with a `/` at the end, and `CLOUDSDK_AUTH_TOKEN_HOST`. (tested)

- **One call covers all regions and all clusters:** `--cluster=-` and `--region=-` together are one request. `clusters list` without `--region` does the same. (tested)
- Without `--limit` everything comes, and gcloud follows the pages itself: 1,200 projects in 3 requests, 450 AlloyDB instances in 5. Cloud SQL is asked for 1,000 at once. (tested)
- `projects list` shows only active projects, and only those where the account has a role. (source) A project can be typed by hand.
- `gcloud auth list` uses no network and gives `account` and `status`, which is `ACTIVE` for one. (tested)
- `--account` and `--project` leave the user's configuration as it is. (tested) An account that gcloud does not know: exit code 1, "does not have any valid credentials". (tested)
- Requests for Cloud SQL name the project in the header `x-goog-user-project`, those for AlloyDB do not, if nobody has set `billing/quota_project`. (tested) So Cloud SQL may also need the right to use the project for its quota. (unverified)
- Databases: for Cloud SQL `sql databases list` names them without a login to the server. For a stopped instance the API refuses. **AlloyDB has no such command:** its databases are only known after a login. (source)
- `sql databases list` needs one call for each instance, so 1 to 2 s each. Asking the server itself after the login is quicker and shows what the role may open.

**AlloyDB.** The cluster has the version, the instance has the rest. An instance names its cluster only inside `name`: `projects/P/locations/R/clusters/C/instances/I`. (source)

| What | Field |
| --- | --- |
| Version | cluster `databaseVersion`: `POSTGRES_13` to `POSTGRES_18`, only the major one |
| Kind | `instanceType`: `PRIMARY`, `READ_POOL`, `SECONDARY` (the primary of a copy in another region). Cluster `clusterType`: `PRIMARY`, `SECONDARY` |
| Private and public address | `ipAddress`, `publicIpAddress`. Instances behind Private Service Connect have `pscInstanceConfig.pscDnsName` |
| Port | No field. 5432 for PostgreSQL; the proxies talk to 5433 (source of the proxy) |
| State | `state`: `READY`, `STOPPED`, `MAINTENANCE`, `FAILED` and seven others |
| Sign-in with the Google account | `databaseFlags["alloydb.iam_authentication"]` is `on` (the name of the flag: unverified) |
| TLS | `clientConnectionConfig.sslConfig.sslMode`: `ENCRYPTED_ONLY` or `ALLOW_UNENCRYPTED_AND_ENCRYPTED` |
| Only through a proxy or connector | `clientConnectionConfig.requireConnectors` |
| Connection pool | `connectionPoolConfig.enabled` |
| Certificate of the authority | **Not in the list, and no command of gcloud shows it.** |

**Cloud SQL.** (source)

| What | Field |
| --- | --- |
| Product and version | `databaseVersion`, such as `POSTGRES_16`, `MYSQL_8_0`, `SQLSERVER_2019_STANDARD`. With the minor one: `databaseInstalledVersion` |
| Kind | `instanceType`: `CLOUD_SQL_INSTANCE`, `READ_REPLICA_INSTANCE`, `READ_POOL_INSTANCE`, `ON_PREMISES_INSTANCE`. A replica has `masterInstanceName` |
| Addresses | `ipAddresses[]` with `type`: `PRIMARY` is the **public** one, `PRIVATE`, and `OUTGOING`, which takes no connections |
| Port | No field. 5432; the proxy talks to 3307 (source of the proxy) |
| State | `state`: `RUNNABLE` and others. A stopped one is `STOPPED`: gcloud writes that itself when `settings.activationPolicy` is `NEVER` (tested) |
| Sign-in with the Google account | `settings.databaseFlags[]` has `cloudsql.iam_authentication` = `on` (the name of the flag: unverified) |
| TLS | `settings.ipConfiguration.sslMode`. `TRUSTED_CLIENT_CERTIFICATE_REQUIRED` needs a client certificate, which our connector cannot send |
| Only through a proxy or connector | `settings.connectorEnforcement` is `REQUIRED` |
| Certificate of the authority, see below | `serverCaCert.cert`, with `sha1Fingerprint`, which `gcloud sql ssl server-ca-certs list` shows too, and `settings.ipConfiguration.serverCaMode`. |
| Name for the proxy | `connectionName`: `P:R:I` |

- **Trusting only the authority is enough for `GOOGLE_MANAGED_INTERNAL_CA`, where each instance has its own.** With `GOOGLE_MANAGED_CAS_CA` and `CUSTOMER_MANAGED_CAS_CA` the authority is shared, so the name has to be checked too, and that is `dnsName` or `dnsNames`, not the address. (source of the connector)
- **Google says what `CA_MODE_UNSPECIFIED` means, and nothing about a field that is missing:** "CA mode is unspecified. It is effectively the same as `GOOGLE_MANAGED_INTERNAL_CA`." (source, the description of the API) We take a missing `serverCaMode` as the same, because Google's APIs usually leave such values out. (unverified) If that is wrong, an authority that others share would be taken for one of its own, so look at it with a real project.
- Words that gcloud does not know, such as a new `serverCaMode` or `instanceType`, come through as they are. A new field of an instance of Cloud SQL does not. (tested)
- Labels: AlloyDB has `labels`, Cloud SQL has `settings.userLabels`, a project has `labels`. (source)

**Finding gcloud and starting it.** (tested on Linux; on a Mac all of it is unverified)

- `bin/gcloud` is a shell script. It follows links by itself, and takes its Python from `CLOUDSDK_PYTHON`, then from the one that came with it, then `python3` and others from `PATH`. At the end it becomes that Python with `exec`, so gcloud is one process. (source) Without a `PATH` that has a Python it fails, so the child gets the `PATH` of the login shell.
- Google's installer writes the `PATH` into `.zshrc`, which zsh reads only when it is interactive. So the shell is started with `-i -l -c`. Only bash was tried. That tcsh takes `-l` only when it is alone is from memory, and zsh and fish are not on this machine. (unverified)
- The shell lists its variables through `/usr/bin/awk`, with a zero byte after each. `env` writes lines, and a value with several lines then looks like variables of its own; `env -0` may be missing on a Mac (unverified). The awk of a Mac is the one that Debian calls `original-awk`: that one, `mawk`, `gawk` and the one of `busybox` all write zero bytes, line breaks and bytes that are no UTF-8 as they are. (tested, on Linux)
- An interactive shell in a process group of its own is stopped by the system if it has a terminal, as it wants to be in front. So with a terminal we do not ask it: then Tandem has the surroundings of that shell already.
- **A process group may only be ended before its leader was waited for.** After that the number is free, and the system can give it to a program of the person. `waitid` with `WNOWAIT` sees the end of the leader and leaves the number taken.
- Programs that the files of the login shell start, such as an agent for keys, stand in the same group. They get what they get when a terminal closes (SIGHUP) if the shell hangs, and nothing if it ended by itself. What was started with `nohup` goes on in both cases.
- `gcloud version` needs no account, and still writes `gce` and `.last_survey_prompt.yaml` into its own folder of settings. It makes that folder if it is missing.

## 2. When Google says no

**Every error: exit code 1, and the reason on standard error.** Standard output is then `[]` or empty, so read the exit code first. (tested)

| What happened | Text | Requests, time here |
| --- | --- | --- |
| API switched off | `… API has not been used in project P before or it is disabled. Enable it by visiting …`, and a line `reason: SERVICE_DISABLED` | 1, 1.5 s |
| Permission missing | AlloyDB: `PERMISSION_DENIED: Permission '…' denied …` and `reason: IAM_PERMISSION_DENIED`. The list of Cloud SQL: `[A] does not have permission to access projects instance [P] (or it may not exist): …`, which gcloud writes for every 403. Behind it `The client is not authorized to make this request.` (public reports) | 1, 1.6 s |
| Unknown project | AlloyDB: `NOT_FOUND: …`. The list of Cloud SQL: `Projects instance [P] not found: …`, with a `:` in P as `%3A`. **gcloud writes that from the address, for every 404,** also for a page of a company's proxy, so only the sentence behind it counts. Google's sentence is not known, we look for the name of the project in it. Cloud SQL may as well answer as for a missing role | 1, 1.5 s |
| A name or nothing in the place of a project | `(gcloud) The project property must be set to a valid project ID, …` and the advice to run `gcloud config set project`. A number: AlloyDB's commands refuse it, Cloud SQL's ask Google for it | 0, 0.7 s |
| An empty `--account=` | As without an account. It does not mean the active one | 0, 0.9 s |
| Login expired | `There was a problem refreshing your current auth tokens: …invalid_grant…`, or `Reauthentication failed. cannot prompt during non-interactive execution.` | 0, 1 s |
| No account | `You do not currently have an active account selected.` | 0, 0.9 s |
| Login refused by the API (401) | `UNAUTHENTICATED: …`, Cloud SQL `HTTPError 401: …` | 3, 1.5 to 2 s |
| A page of somebody in between | `HTTPError 404: <html>…` with the whole page, which can hold any words | 1, 1.5 s |
| Too many requests (429), not available (503) | `HttpError accessing <…>: response: …` with the JSON | 5, **29 to 35 s** |
| Nobody answers on the line | `gcloud crashed (ConnectionError): …` | **27 s** |
| Nobody answers when gcloud wants a new token | `There was a problem refreshing your current auth tokens: HTTPSConnectionPool(…): Max retries exceeded …`, and then "Please run: gcloud auth login" | 0, 1 s |
| A certificate that gcloud does not trust, as behind a company's proxy | `gcloud crashed (SSLError): …` with advice about `core/custom_ca_certs_file`, or the line above with `SSLError` in it. Both also say "Max retries exceeded", so look for `SSLError` first. (tested with a server of our own) | not measured |
| A server that says nothing | `gcloud crashed (ReadTimeout): …` | 5 times 300 s (source); with `CLOUDSDK_CORE_HTTP_TIMEOUT=3` 43 s in all (tested) |

- **The errors of Cloud SQL seem to have no `status`, and then gcloud writes the number of the answer in its place:** `HTTPError 404: The Cloud SQL instance does not exist.` So it stands in reports of other people from 2019 to 2026, of which we have seen excerpts in a search, and Google's documentation lists the error as `INSTANCE_DOES_NOT_EXIST`. With a status it would be `NOT_FOUND: The Cloud SQL instance does not exist.` A real project has shown us neither, so Tandem takes both, and our server can send both. (tested for both: gone, an unknown project, 401, 429, 503, a missing role, an API that is off)
  - Such an error also has no lines with a `reason`. (tested) Then an API that is off shows only in the sentence `… has not been used in project …`.
- **Cloud SQL says "does not have permission" also when the API is switched off.** Only the words behind it tell the two apart, and the line with the `reason`, if there is one. (tested)
- A warning can stand before the error. So we read from `ERROR: ` on. (unverified: none of ours did it)
- **Without a network gcloud can read like an expired login.** When its token has run out, it fails at the new one and tells the person to log in. (tested) Only `invalid_grant` and `Reauthentication failed` mean an expired login, not "problem refreshing". How often the token has run out is not measured; Google gives them for an hour. (unverified)
- **`gcloud sql instances describe` has words of its own for a missing permission:** `There was no instance found at projects/P/instances/I or you are not authorized to access it.`, without a `reason`. It is no 404 and does not mean that the instance is gone. With the second lock below it says the same when the API is switched off. (tested, and read in the source)
  - Its texts for 429 and 503 are `HTTPError 429: …` and `HTTPError 503: …`, or `RESOURCE_EXHAUSTED: …` and `UNAVAILABLE: …` with a status, not `HttpError accessing`. (tested)
- **A region that does not answer.** AlloyDB: exit code 0, the list without it, and on standard error `WARNING: The following locations were unreachable: projects/P/locations/R`. Cloud SQL: exit code 0, the list without it, **and nothing else**. The API does say it, in `warnings`, but gcloud drops that. (tested)
  - So whether an instance of Cloud SQL is gone: `gcloud sql instances describe I --project=P`, which fails with a 404. What it says while the region is silent is open. (unverified)
  - **Only Google's own words mean "gone":** a line `ERROR: (gcloud.` with our command, and then
    - for AlloyDB `NOT_FOUND: ` and a sentence with the whole path of the instance. That Google writes the path into it is our guess. (unverified) If the whole cluster was deleted, Google may name only that one, so the path of the cluster counts too. (unverified) A 404 without a status is not from this API.
    - for Cloud SQL `HTTPError 404: ` or `NOT_FOUND: ` and exactly `The Cloud SQL instance does not exist.` It has no name in it, so nothing else may stand there, and the command must have asked for one instance.

    "Not found" is also what a shell says about Python, docker about an image, and a proxy about a page. Everything else means "could not be checked".
  - Cloud SQL finds an instance by its name alone. If its `region` is another one than ours, it is another instance. A project cannot have a name twice at the same time.
  - gcloud puts `--cluster` and `--region` into the path of AlloyDB as they are: `--cluster=x/../../other/…` is another place. So each part has to look like a name before it is used.
  - `--log-http` prints the API's answer with the warning to standard error, and the token as `--- Token Redacted ---`. (tested) It is a debugging output; I would not build on it.

To repeat this table: `cargo test-one tandem-testkit --test google -- --ignored --nocapture` asks the real gcloud and the fake one the same questions, about five minutes long, and nothing reaches Google. `cargo test-one tandem-google --test google -- --ignored --nocapture` does the same with what Tandem makes of the answers.

**Does gcloud switch on an API?** Yes. Without `--quiet` it asks "API […] not enabled on project […]. Would you like to enable and retry?", and it takes the answer from standard input even when that is a pipe. With `y` both `alloydb` lists and `sql instances list` sent `…:enable` for their API. (tested) Three locks, each enough alone for these commands:

1. `--quiet` or `CLOUDSDK_CORE_DISABLE_PROMPTS=1`: no question, and the answer is the default, which is no. (tested) For other commands, such as `gcloud run deploy`, the default is **yes**. (source) We use none of those.
2. `CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API=0`: it does not even look. (tested) This switch is hidden, so it is the second lock and not the first.
3. Nothing on standard input (`/dev/null`): it asks, reads the end and takes the no. (tested)

## 3. Google's proxies

**Where they are on a Mac.** AlloyDB: a file to download, or `brew install alloydb-auth-proxy`. Cloud SQL: a file to download, or a component of the SDK, which then lies in the SDK's own `bin`. gcloud itself looks there first and then in `PATH`. (source) An app on a Mac does not get the `PATH` of the shell, so look also in `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin` and the `bin` beside the gcloud we found. (unverified on a Mac)

```text
alloydb-auth-proxy 'projects/P/locations/R/clusters/C/instances/I?unix-socket-path=/short/folder/a' \
  --gcloud-auth --run-connection-test --disable-built-in-telemetry   [--public-ip | --psc] [--auto-iam-authn]
cloud-sql-proxy 'P:R:I?unix-socket-path=/short/folder/b' \
  --gcloud-auth --run-connection-test --enable-builtin-metrics=false [--private-ip | --psc] [--auto-iam-authn]
```

- **The defaults are opposite:** AlloyDB's proxy takes the private address, Cloud SQL's the public one. (source) They bring no network: a private address that cannot be reached stays so. (tested) The source has a flag `--sql-data` for Cloud SQL that goes through Google's API without a network to the instance. What it needs and costs is open. (unverified)
- **Who they are.** By default they use Google's second login (`gcloud auth application-default login`). `--gcloud-auth` takes the first one: the proxy runs `gcloud config config-helper`, so `gcloud` has to be in its `PATH`, and the account can be chosen with `CLOUDSDK_CORE_ACCOUNT` in its environment. No token passes through Tandem. (tested) Their help calls this flag a legacy feature that should not be used. (source) Set `CLOUDSDK_CORE_DISABLE_FILE_LOGGING=1` here too, or gcloud writes that token into its log. (tested with `bq`, see `bigquery.md`)
- **Sign-in to the database with the Google account** (`--auto-iam-authn`): Cloud SQL's proxy refuses it together with `--gcloud-auth`, exit code 1. AlloyDB's accepts both. (tested that it starts; the sign-in itself is unverified)
- Never `--token`, `--login-token` or `--json-credentials`: everyone can read them with `ps`.
- **Ready** is a line on standard output: `The proxy has started successfully and is ready for new connections!` It came after 1.1 to 1.5 s, nearly all of it the login through gcloud. (tested)
- **But "ready" only means that it listens.** AlloyDB's proxy asked Google nothing until the first client came, and then closed that client's connection; the reason was only in its log. With `--run-connection-test` it goes on to `Connection test passed`, or `Connection test failed` and exit code 1. Wait for that line. (tested)
- **Failed**: exit code 1 and on standard error `The proxy has encountered a terminal error: …`. Port in use, no login, unknown instance and no way to the address each have their own text. (tested) The texts hold the names of project and instance, so they do not go into our log.
- SIGTERM ends it at once with exit code 143, SIGINT with 130. Clients see "server closed the connection". (tested) With SIGTERM the file of the socket is removed. (tested) `--max-sigterm-delay` waits for open connections first. (source)
- Both can send numbers about themselves to Google, switched off as above. (source)

**A port or a socket.**

- A port on `127.0.0.1` is open to every user and program of this machine. With `--auto-iam-authn` whoever reaches it is signed in as the human. So take a socket.
- **The folder has to be ours, with mode 0700.** AlloyDB's proxy makes folder and socket for the owner alone, but Cloud SQL's makes a folder with 0755 and a socket with 0777. (tested)
- `?unix-socket-path=` gives a short path. `--unix-socket=FOLDER` adds the whole name of the instance, and a socket's path on a Mac has at most 104 bytes. (tested on Linux; the 104 are from the system's headers, unverified)
- **After SIGKILL the file of the socket stays, and the next start fails with "address already in use".** So use a new folder for each start, or remove the file first. (tested)
- `--port=0` gives a free port with AlloyDB's proxy, named in the line `Listening on 127.0.0.1:38605`. With Cloud SQL's it means 5432. (tested)

**Ending together with us.** The proxies have no switch for it: after `kill -9` of the parent they went on. (tested) A shell between us and the proxy does it, without code of our own:

```text
/bin/sh -c '"$@" & p=$!; trap "kill $p" TERM INT; read -r _; kill $p; wait $p' tandem-proxy  PROXY ARGUMENTS…
```

Tandem holds the other end of the shell's standard input. When Tandem ends, in whatever way, the pipe closes, `read` returns and the shell ends the proxy. After `kill -9` of the parent nothing was left one second later. (tested on Linux) Only if the shell itself is killed does a proxy stay, so looking for old ones at the next start remains a good second net.

**Licence.** Both are Apache 2.0. What they are built from: Apache 2.0, MIT and BSD, nothing else, seen in the licence files of every module in the two programs. (tested) Handing them out would need those texts and the NOTICE files. They are 37 and 41 MB here. I would not: both had new versions in each of the last three months (their CHANGELOG), and an old one in our bundle is a risk.

## 4. Our PostgreSQL connector through a proxy

- Queries, and **cancel, which opens a second connection,** work through both. The proxy passes each connection on by itself. (tested with `psql`, which cancels the same way, and with `sslmode=disable`; not run with our connector)
- TLS has to be **off**: the proxy sends our question for TLS on to the server, which here had none. `TlsMode::at_first` gives `Off` for loopback and for a socket already. (tested, source) What a real instance answers to that question behind the proxy is open. (unverified)
- `PostgresConfig::host` takes the folder of a socket, and the port stays 5432. (source)
- **The keychain entry is named by the id of the source and not by the host,** but since T218 its content names host, port and role. (source) So whoever follows an instance to another address takes the password along, see [ADR 9](../adr/0009-instance-by-name.md).
- **Before T2002 `SourceConfig::is_same_login` compared host, port and role, and a changed host forgot the password.** A source that goes from "direct" to "through the proxy", or a proxy on another port, looks like another server. So a source needs to know its instance by Google's name (`projects/…/instances/I` or `P:R:I`), with the way to it beside that. Then the same instance and role are the same login, and a folder that changes with each start never gets into the configuration. T2002 built that, for an address that Google has named and for no other.
- **Connection pool.** AlloyDB has one of its own. A pooler that drops our settings is refused by name when we connect. (source) Keep to 5432.
- **Versions.** AlloyDB can be 13 and 14, Cloud SQL 9.6 and everything after it. Our tests run on 15 to 19. The list knows the major version, so it can be said before the connection.

**What AlloyDB may do differently,** nothing of which can be known from here: (unverified)

- `SELECT version()`: our report shows the first words, and expects something like `PostgreSQL 16.8`. That it says "PostgreSQL" and not "AlloyDB" is likely. The list of Google is the better source for the name.
- `pg_is_in_recovery()` on a read pool decides whether we call a source writable. `instanceType` says it for certain.
- Our catalog queries use only tables and functions of `pg_catalog` that every PostgreSQL has. AlloyDB brings schemas and extensions of its own, which should appear as extensions.
- The statement tree (T303) needs `debug_print_rewritten` and `client_min_messages`. Both can be set by every role in PostgreSQL. AlloyDB has changes in the planner and the executor, so its tree could have nodes or fields that our reader does not know. It is strict, so the result would be "not known" and the agent refused, never let through. The tree also goes into the server's log unless the role may set `log_min_messages`, and in the cloud that log is Cloud Logging, which others can read.

## What the specification says, compared

`FEATURES.md`, "Where the numbers come from":

- "`bq` cuts fractions, sorts fields by name, drops a limit of 0, …: read, not run." All of it was run now and is right. The fractions are not lost for us, see `bigquery.md`.
- "The proxies do not end with the program that started them": right. But they can be made to, see the shell above. GCP-7 then needs the search at the next start only as a second net.
- "… take the Cloud SQL sign-in only from the second login": right. AlloyDB's takes the first.
- "gcloud offers to switch on an API. With its prompts disabled, the answer is no": right, and without that a `y` in a pipe is enough.
- **GCP-2 and GCP-5, "a region that did not answer is named", cannot be kept for Cloud SQL** with what gcloud prints. Before "Gone" is said, each missing instance has to be asked for by name.
- **GCP-4, certificate of Cloud SQL:** checking only against the authority is right for `GOOGLE_MANAGED_INTERNAL_CA` alone.
- GCP-7 asks for a folder that only the user can open. That is needed, as Cloud SQL's socket is open to all. It should also remove what a killed proxy leaves, or the next start fails.

## To be checked on the user's Mac with a real project

Everything only reads. `P`, `A`, `R`, `C` and `I` as above.

| Question | Command |
| --- | --- |
| Started from the Dock: is gcloud found, and how? | Open Tandem from the Dock, "Google Cloud" in Settings. It must name the gcloud of the terminal. Then the same with `open -a Tandem` |
| How long does the login shell take? The limit is 3 s | `time zsh -i -l -c '/usr/bin/env >/dev/null' </dev/null` |
| Does a Mac ask something in between? | In the same start: no window about Apple's command line tools (that is its `/usr/bin/python3`), and none that asks for Downloads or Documents |
| Is everything ended on a Mac too? | `cargo test-one tandem-google --test google` |
| How long does each list take? | `time gcloud alloydb instances list --cluster=- --region=- --project=P --format=json --quiet`, and the other lists |
| Are the fields as described, mainly addresses, TLS, flags, `dnsName`? | The same, and `gcloud sql instances list --project=P --format=json --quiet` |
| What is said when an API is off or a right is missing? | `gcloud alloydb clusters list --project=ANOTHER --format=json --quiet; echo $?` |
| **What is said about an instance that is not there?** "Gone" depends on it. It reads nothing and costs nothing | `gcloud sql instances describe tandem-is-not-there --project=P --quiet; echo $?`, then `gcloud alloydb instances describe tandem-is-not-there --cluster=C --region=R --project=P --quiet; echo $?`, and the last one again with `--cluster=tandem-is-not-there` |
| And about a project that is not there? | `gcloud sql instances list --project=tandem-is-not-there --quiet; echo $?`, and `gcloud alloydb clusters list --project=tandem-is-not-there --quiet; echo $?` |
| Which roles are enough? | The same with an account that has only `roles/alloydb.viewer`, then `roles/cloudsql.viewer` |
| Is the private address reached, and how long does silence take? | `nc -vz -G 3 ADDRESS 5432` |
| Which certificate does AlloyDB show, and is there an authority to give to us? | `openssl s_client -starttls postgres -connect ADDRESS:5432 -showcerts </dev/null` |
| Where are the proxies? | `which alloydb-auth-proxy cloud-sql-proxy; ls "$(gcloud info --format='value(installation.sdk_root)')/bin"` |
| Does the proxy work with the first login, and how fast? | `alloydb-auth-proxy 'projects/P/locations/R/clusters/C/instances/I' --gcloud-auth --port 15432 --run-connection-test --disable-built-in-telemetry` |
| Sign-in with the Google account through it | The same with `--auto-iam-authn`, then `psql "host=127.0.0.1 port=15432 user=A dbname=postgres sslmode=disable" -c 'select current_user'` |
| Cancel through it | `psql "host=127.0.0.1 port=15432 user=U dbname=postgres sslmode=disable" -c 'select pg_sleep(30)'`, then Ctrl-C |
| Does it end with us on a Mac too? | The shell from section 3 with `--port 15433`, then end its parent with `kill -9` and look with `pgrep -fl auth-proxy` |
| What does AlloyDB say it is, on the primary and on a read pool? | `SELECT version(), current_setting('server_version'), pg_is_in_recovery();` |
| Can our role read the statement tree? | `SET client_min_messages = log; SET debug_print_rewritten = on; SELECT 1;` must show `rewritten parse tree` |
| Do our catalog queries work, and does the tree of AlloyDB fit the reader? | The tests of `connector-postgres` for the catalog, and the proof of ADR 3, against an empty AlloyDB. They write, so only on one made for it, never on a project with data. |
| Is anything of ours in the server's log? | `gcloud logging read 'resource.type="alloydb.googleapis.com/Instance" AND textPayload:"parse tree"' --project=P --limit=1 --freshness=1h` |
