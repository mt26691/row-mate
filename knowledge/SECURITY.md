# Security

Status: proposal. Five independent reviews on 2027-01-01 attacked it, and this version answers what they found. Cases marked **[v]** were reproduced on real servers, see `facts/postgres.md` and `proof/`.

## What we protect against

| Threat | Example |
| --- | --- |
| The agent changes data by mistake | A `DELETE` inside a CTE |
| The agent is steered by data it reads | A log line saying "approve the pending write" |
| Sensitive values reach the model | `email`, tokens in log text |
| The human runs something the agent just put there | An agent edit that lands a moment before `⌘↩` |
| Another program or web page uses the MCP port | DNS rebinding from a browser |
| Secrets end up on disk | Passwords in logs or SQLite |

Not covered: someone who controls the user's account, a malicious database server, and a human who approves a harmful statement after reading it.

## Barriers, strongest first

1. **The agent's database role.** Table and column privileges. The only real guarantee, and only for what the agent runs itself: results the human loaded were read with the human's role.
2. **A read-only transaction.** Stops ordinary writes, but not everything **[v]**.
3. **The statement check.** An allow list. What we do not positively know to be a read is not a read.
4. **Masking.** A safeguard on top of privileges, never a replacement.

Each layer assumes that the one above it may be missing.

## Every agent session

- `standard_conforming_strings = on` and `client_encoding = UTF8` are set when the session opens, and verified before each run. Both decide where a string ends.
- **What was judged is what runs.** Looking at a text can run functions, and they can change both settings **[v]**. So the server reads the text once, or both are set again directly before every further reading, with nothing in between that runs foreign code.
- **Nothing of an agent's text goes out before the server has confirmed the transaction.** Otherwise a cancel that hits `BEGIN` leaves the text to be looked at outside of it. The human's reads accept this gap, see the top of `connector-postgres/src/read.rs`.
- `search_path` stays as the role has it. We never add `pg_catalog`, because new objects would then be created there **[v]**.
- The agent's text is sent only through the extended protocol, where the server itself refuses a second statement **[v]**. Simple queries carry only text that we wrote, such as `FETCH`.
- Reads run as `DECLARE … CURSOR` in a read-only transaction. The server refuses data-modifying CTEs there **[v]**.
- `DISCARD ALL` runs between two writes, and our settings are made again afterwards.

## When is a statement a read?

The server resolves the statement and sends us its own tree of it, without planning or running it. See [ADR 3](adr/0003-classification.md). All of this must hold. Any doubt means it is not a read.

1. **Form.** Exactly one statement: a query, `SHOW`, or `EXPLAIN` without any `ANALYZE` option. `EXPLAIN` is rebuilt by us around the inner statement, which is checked by itself and may be a write.
2. **Names.** The text contains no quoted name with a bracket, a brace, a backslash or a control character, and it can be read to its end. The tree writes names without quotes, and PostgreSQL cuts long lines inside them, so such a name can look like a part of the tree **[v]**. The reader of the tree withstands them too; this is a second wall.
3. **Tree.** Only node types on our list, and only the labels we know for each. Every label has a role: it holds an expression, a function, an operator, a type, or something that is written down as not mattering. What nobody has looked at at the end makes the statement not known. No command other than `SELECT`, also not inside, and no row locks. Too deep, too large, or any error while reading it: not known.
4. **Functions,** including those behind operators, aggregates, casts, window frames and sampling. Allowed are:
   - built-in ones that are immutable, and the stable and volatile ones on our list. Built-in means an object id below 16384, never the schema. Never one that takes or returns the inner form of a type, such as `record_in`: it runs code that its argument names **[v]**;
   - of the immutable ones that take the number of an object, also as `regclass`, only those on a second list, which look at the number alone. Behind it there can be code of somebody's own: `satisfies_hash_partition` calls the operator class of a partition key, and `pg_indexam_progress_phasename` an access method **[v]**. No immutable function of 15 to 19 finds an object by a text or a name;
   - those that search in texts, such as `to_tsvector`, as long as nobody has added a template or a parser for that to the database. They run the code of whatever dictionary the configuration names;
   - functions of extensions we reviewed, `citext` and `pg_trgm`, by their full signature, and only if they are compiled code, which only a superuser can add. The owner of an extension can put any other function of their own into it **[v]**;
   - functions and operators the human allowed on this source, by signature and as long as their definition stays the same (SAFE-4). Their output is masked as soon as the source has a masked column, because nobody can tell what they read.
5. **Types with code of the user's own.** A domain whose check calls something not allowed, a type with its own default operator class for sorting or hashing, a range with functions or an operator class of the user's own, and every array, record and range that contains one. Their values may be shown, and nothing else: no value may be made from text or from a parameter, compared, sorted or grouped **[v]**. A type with its own cast to JSON may not be turned into JSON **[v]**. A base type that a user created is not known at all, because already showing a value runs code of it. One with elements only looks like an array **[v]**. This goes by the type of every value in the tree, not only of columns.
6. **Relations.** Tables, partitioned tables, views, materialized views and sequences. Not foreign tables, nor a parent that has one below it: the other server may write **[v]**. The human can allow one.
7. **Views and row-level policies** are part of the tree and follow the same rules. A policy may also call functions of the user's own, unless they are volatile, because most policies do. That they only read is the word of whoever owns the table, and nobody checks it. To abuse it, somebody has to own the table or be allowed to write a policy for it, and then puts a value into an error, into a notice, or into which rows come. An agent can write no policy without approval.
   - **What else is attached to a table** runs as soon as the table is read, and the statement does not show it. There we do not take the word "immutable" either. A statement is not known if it reads a table where one of these, or of a table below it, runs a function that is neither PostgreSQL's own nor of an extension **[v]**:
     - the operator class of an index or of a partition key;
     - a call that needs no row, in an expression of an index, of extended statistics, of a check or of a partition key, as in `((id + f(5)))`. The server works it out while it plans. It does the same with two constants of a type that brings an operator class of its own, and with what stands inside an SQL function, so for these the text of the function counts as well. For a partition the key of the table above it counts too;
     - the condition of an index, wherever a function stands in it: for `WHERE f(id) OR id > 0` it was called on 18,382 rows of a statement that only said `id > 5`.
   - An index, a check or a partition key with a function on a column, such as `my_slug(title)`, never ran it on reading and stays free. Where the columns of such a table come from is known, so the human's result of it is masked as any other.
   - **Extensions** are trusted here, all of them: whoever administers the database has installed them. The owner of an extension can add a function of their own to it, and then this trust covers that one too.
8. **System catalogs** are allowed by list and not looked into. A column that holds statements, definitions or values is masked: `pg_stat_activity.query`, `pg_proc.prosrc`, `pg_indexes.indexdef`, `pg_roles.rolconfig`, `information_schema.columns.column_default` and others. Not on the list: `pg_stats*`, `pg_statistic*` **[v]**, `pg_stat_statements`, `pg_settings`, `pg_db_role_setting`, `pg_authid`, `pg_attrdef`, `pg_user_mapping*`, `pg_foreign_server`, `pg_foreign_table`, `pg_subscription`, `pg_cursors`, `pg_prepared_statements`, large objects. All other columns count as written by whoever asks: names, comments, and what a session says of itself. Every role sees `pg_stat_activity.application_name` of all others, and to set it needs nobody's approval **[v]**. Functions that return a definition, such as `pg_get_constraintdef`, are not allowed either; the refusal names `schema_describe`, which leaves the literals out.
9. **Server parameters** in `SHOW` and `current_setting` are allowed by name. Never one with a dot: applications keep secrets there **[v]**.
10. **The catalog we compare with is current.** All lists come from the catalog: columns, types, domain checks, casts, operator classes, partitions, indexes with an expression, a condition or an operator class of the user's own, checks, extended statistics with expressions, words of an enum that could hold an object, code for searching in texts, functions. We keep one number computed from all of it, 25 ms for 40,000 columns. It is computed **before** the lists are read, so a change in the middle of that is noticed later **[v]**. It is computed again in the transaction of the run, after `Parse` has taken its locks. No savepoint surrounds that `Parse`: going back to one gives the locks away, and another session can then replace a view between check and run **[v]**. If it differs, we load the source again and check once more. A column we have never seen is not known, never "not masked".
11. **The text still means the same.** The locks hold the tables, not the way from a name to them: a new view in a schema that comes earlier in `search_path` takes the place of a table at once, in the same transaction **[v]**. So once the text has begun to run and has locks of its own, the server looks at it again. The tree and the number over the catalog have to be the same as before, or nothing of the result goes out.

If the server sends no tree, nothing is known, and the agent is refused.

**Late is not known.** Everything that parses shares one thread, where a text of 1 MB, the longest we take, needs up to two seconds. A person goes first there and waits for one piece of an agent's work at most, which takes 0.14 s with the 100 KB that an agent may send. What nobody waits for any more is not done. A check of an agent waits for everybody else. Before the text was scanned nothing of it goes to the server, and until the check has returned there are no facts at all, not even some. Who stops waiting counts the statement as not known, never as harmless.

### What happens then

| Class | Draft | Read | Write with approval |
| --- | --- | --- | --- |
| Read, no masked column used | Human runs it | Runs | Runs |
| Read that uses a masked column | Human runs it | Asks | Asks |
| Write, DDL, unknown | Human runs it | Refused | Asks |
| Transaction control, `SET` and other session statements | Human runs it | Refused | Refused |

A source in Off does not exist for the agent. If the agent's role may not read a column, no card appears: the agent is told which columns it may use.

## Writes

- **The estimate** (`EXPLAIN`) runs in a read-only transaction, because planning can execute functions **[v]**. There is no estimate if the statement contains anything not known: even a function called "immutable" wrote through `dblink` while planning **[v]**.
- **The check is repeated** in the write's own transaction before it runs. Other facts than the approved ones cancel it.
- **`CREATE TABLE AS`, `SELECT INTO`, `CREATE MATERIALIZED VIEW`, `EXPLAIN` and `COPY (…) TO`:** the inner query is sent and checked by itself, because PostgreSQL 15 leaves it out of the tree **[v]**.
- **Deferred constraints** are checked with `SET CONSTRAINTS ALL IMMEDIATE` before the human is asked to commit.
- **On the card:** rows that change through a cascade, triggers on the table, masked columns that are read and where they go, and whether it can be undone: yes, no, or "Tandem cannot tell". `COPY … TO PROGRAM` or to a file, and functions we do not know, are never "yes".
- **Before `COMMIT`** we ask the server for the transaction's id. That also proves that the transaction is not already aborted: a `COMMIT` of an aborted one succeeds, rolls back, and the driver does not tell **[v]**. The id and the state `committing` are on disk before `COMMIT` is sent.
- **Connection lost** during `COMMIT`: after reconnecting to the same server, `pg_xact_status` gives the answer **[v]**. Lost during a write with automatic commit: the outcome is unknown, never "failed", because the server may still finish **[v]**.

### When the human presses Run

- The run carries the revision that was on screen, values included. If something changed since, nothing runs: "The text just changed. Press again."
- If the text or a value contains a change by an agent that the human has neither accepted nor run before, the **full check** runs first. Unless it positively says "read", the app asks and shows the change. This holds in every environment. The grammar alone would miss `SELECT u.wipe FROM users u` **[v]**.
- Without such a change, only the grammar is consulted and nothing waits for the network.

## Masking

The human sees everything. What the agent receives is decided per output column. See [ADR 4](adr/0004-masking.md).

**A masked column may be used in one way only: as a plain output column,** directly or through subqueries, CTEs, views and `UNION ALL`. In recursive queries we follow a value round by round until nothing new turns up. The value is then replaced by `[masked:email]`. A `LIMIT 10` or a condition on another column changes nothing about that.

**Any other use needs the human's approval:** in conditions, joins including `USING` and `NATURAL`, grouping, sorting, `DISTINCT`, inside a `LIMIT`, `UNION`, `INTERSECT`, `EXCEPT`, functions, aggregates, `IN (SELECT …)`, `SEARCH` and `CYCLE`, and whole rows. It counts also if nobody looks at the result: `email::int` in a subquery fails for some values and not for others **[v]**. Each can be used to guess a value piece by piece; `INTERSECT` with a generated list finds a phone number in about 24 queries **[v]**. `EXPLAIN` follows the same rules, since row estimates come from real values.

After approval the agent that asked gets the computed values of that one run. Plain masked columns in it stay masked, and other agents see masks.

### Which columns are masked

A column is masked by its name, by hand, or because it holds a copy of a masked one:

| Copy | How we know |
| --- | --- |
| Partition, child or parent table | A mask holds for the whole tree of tables, upwards and downwards **[v]** |
| Column of a composite type with a masked field, also inside an array, a domain or another composite | The fields follow the name rules, and the masks by hand of the table that the type belongs to and of its whole tree of tables; the whole column is masked **[v]** |
| View, materialized view, generated column | Its definition, resolved by the server, and the names of its own columns **[v]**. What a materialized view or a generated column computes with something not known is masked. |
| Filled by an approved write, and what is generated from it | The server's tree of that write, including `SET (a, b) = (SELECT …)` and `excluded` **[v]**. The card says so: "Copies customers.email into notes.body" **[v]** |
| Keys in JSON | See below |

**The rule for names.** A column is masked if one of these words† is in its name: `accesskey`, `apikey`, `birthdate`, `birthday`, `cardnumber`, `cccd`, `cellphone`, `cmnd`, `credential`, `cvc`, `cvv`, `dateofbirth`, `dienthoai`, `dob`, `email`, `iban`, `jwt`, `matkhau`, `medicare`, `mobile`, `nationalid`, `otp`, `passcode`, `passphrase`, `passport`, `passwd`, `password`, `phone`, `pin`, `privatekey`, `pwd`, `sdt`, `secret`, `ssn`, `taxid`, `telephone`, `tfn`, `token`, or the plural of one. The rule exists once, as `NameRule` in `core`, and keys in JSON follow it too.

- **Where a word ends:** at an underscore, at any other sign, beside a digit and at a capital letter. Words that stand next to each other also count as one. So `work_email`, `workEmail`, `phone2`, `api_keys`, `date_of_birth`, `so_dien_thoai` and `e_mail` are masked. Case, accents and letters that only look like the usual ones make no difference: `EMAİL` and `Mật_khẩu` are masked.
- **Names in one word:** PostgreSQL makes `phonenumber` of a `phoneNumber` without quotes. So a word is taken apart into words of the list and about 50 that often stand beside them, such as `number`, `address`, `user`, `access`, `hash`. It is masked if nothing is left over: `accesstoken`, `creditcardnumber` and `sodienthoai` are, and `phonetic`, `spinner` and `tokenizer` are not.
- **Open, because the name says that it is only about the secret:** what ends in `verified`, `verified_at`, `changed_at`, `updated_at`, `expires_at`, `version`, `model` or `type`, such as `email_verified` and `password_changed_at`, and `tokens` beside `count`, `max`, `min`, `total`, `input`, `output`, `prompt`, `completion` or `cached`. In the singular only `token_count` is open. `verified_email` and `max_token` are masked. Only the last part of a name can say so, with all of its words in it: `usage.max_tokens` is open, `params[count][token]` is masked, and so is `password_type[old]`.
- **A boolean is never masked because of its name,** neither a column nor a key in JSON. By hand it can be.
- **Left out on purpose:** names of people and addresses. They would mask so much that people unmask without reading.
- **Masked for nothing,** as far as we know: `access_key` where it points to a table of accesses, `is_private_key` where it is no boolean, `bus_pass_code`, and `pwd` where it is a folder.

The human can unmask each of these. Unmasking an original takes its copies with it, with two exceptions: a copy that is masked for a reason of its own as well, and one that is also made from another masked column. What a generated column makes from `email` and `phone` stays masked until neither of them is. The question names these copies. It goes by the last list of columns and by everything that was unmasked since. If that list is being read again, or could not be, it says that a copy can be missing and opens too, and before the first list nothing can be unmasked. A mask belongs to the column, not to its name: after `RENAME COLUMN` it stays until the human unmasks it. After a database was built again, when every table has a new number, it is found by its name and waits until then. Where the two disagree, more is masked and never less.

**What was allowed holds for one database in one environment.** Both are stored with it. If the source has another host, port or database now, or another label, its mode is Off, and whatever was unmasked by hand is masked again. A mask by hand stays, because it only hides more. Going back to the old one does not bring the mode back. **One exception:** an instance of Google Cloud that moved ([ADR 9](adr/0009-instance-by-name.md)). If Google named both addresses, the instance has the same name and the same id, and the human has ticked the change, it is still the same database, and mode and masks stay.

**JSON.** Its keys follow the name rules, at every depth.

- **On the way out,** the values of masked keys are replaced in every JSON object and array, wherever it comes from: in a column of JSON or of text, in the middle of a log line, and in a text inside other JSON. `null` is replaced too, and `true` and `false` are not. A key is looked into like a value, because it can be a whole address with a token in it.
- **JSON that cannot be read** has no end that we could trust. In a column that the server calls JSON, or an array or record with JSON in it, the whole value is masked. In any other text that happens only if a masked key is in it. Otherwise `{1,2,3}` and `{see below}` would be masked as well, and people would unmask without reading. A text that a statement makes of an array or a record with JSON in it is masked as a whole too.
- **Shown freely:** the value, what stands behind a harmless key (`meta->>'src'`), its elements, its length, and whether it is there. A text column that a statement casts to JSON is treated the same.
- **The key** has to stand in the statement. A masked one asks, and so does one that is computed or comes from a column, also where nothing else is JSON: `payload_text::jsonb->>lower('EMAIL')` **[v]**. Which argument is the JSON value and which the key goes by its place.
- **Compared for equality,** as a text. The text behind a harmless key can itself hold `{"email": …}` **[v]**, and who compares it with a guess learns whether that was right. So the other side must be something that can never show a masked key:
  - a constant that is no JSON with a masked key at any depth, and has no backslash, which could hide one. It must be a text, `json`, `jsonb` or an array of these, because only those we read to their end. Any other that can hold a text counts as a guess, whatever is in it: in `'(1,"{""email"": …}")'::cj`, a row with a `jsonb`, the server keeps no bracket that would show it **[v]**;
  - a number, a time, a uuid or a boolean, also when it was cast to text;
  - a column of an ordinary table of a user as it is stored, unless it is JSON or the text behind a key as well. What a materialized view or a generated column holds counts as stored if it is a copy of such a column;
  - a parameter whose value we know and that passes the same test.

  Anything computed asks, also when it comes through a subquery, a CTE, `UNION`, `VALUES` or `CASE`. So does everything in a temporary or an unlogged table, in a table that such a one inherits from, and in the system catalogs: whoever asks can have filled it **[v]**. A cast hands a value on only if it goes from a text, JSON or something simple to another of these. Any other writes what its types make of the value, and asks: the name of a table for a `regclass`, and a row reads `(1,"{""e"mail""": …}")`, which has no word of ours in it, as an object with an email **[v]**. The same holds for `IN`, `@>`, `NULLIF`, `CASE x WHEN`, `IS DISTINCT FROM` and the comparison of rows.
- **Two stored ones with each other,** as in `a.meta->>'ref' = b.meta->>'ref'`: free, because groups show the same, and only in this form. Both are read by `->`, `->>`, `#>` or `#>>` with harmless keys that are written out, straight from a column of a table. The comparison is `=`, `IN` or `IS NOT DISTINCT FROM`, alone or joined by `AND`, `OR` and `NOT`, and stands in `WHERE` or `ON`. A cast to `text` or to `varchar` without a length may stand around it. Anything else asks, also what would be harmless: a text that comes through a CTE, a subquery or a view, and `<>`.
- **Grouped,** as a text, by `GROUP BY`, `DISTINCT`, `UNION`, `INTERSECT`, `EXCEPT`, `PARTITION BY` or `count(DISTINCT …)`: free if every value that can stand there is stored or passes that test. If the statement adds a guess of its own, equal ones fall together **[v]**.
- **Every order asks:** `<`, `ORDER BY`, also in a window or an aggregate, `DISTINCT ON`, `min`, `max`, `greatest`, `rank()`.
- **Casts** are free to `text`, `json` and `jsonb`, and to types that cannot hold an object, such as a number, a time, or an enum without a word that could be one. `name`, `varchar(n)` and `char(n)` ask: they cut the text, and then nobody finds the key any more **[v]**.
- **Equal by somebody's own rules asks.** A collation that a user created can call two different texts the same.
- **Everything else asks:** `=` between two `jsonb` values, also in `meta = '{}'`, a group of them, `LIKE`, `lower`, `replace`, `jsonb_path_query`, `jsonb_each` and any other function.
- **In a database that is not UTF-8,** a constant with a byte above 127 is not known. Our words are Unicode, and the server compares its own bytes.

### Results the human loaded

The agent reads them too, and nobody approved them for it. So:

- While a source has an agent mode other than Off, the server's tree of each of the human's statements is fetched together with its column types. It is examined in the background and never delays the human.
- Until that is done, the agent gets "not checked yet" and no values.
- Masked columns are masked, and so is **everything computed from one** or from something not known. That holds for the rows of a write with `RETURNING` too, including a column that was just filled from a masked one **[v]**.
- If the statement cannot be followed at all, or its number of columns is not the number in the result, every column is masked.
- A result from before the mode was changed has no tree: "Run it again to share it."

### Further rules

- **`NULL` in a masked column** is a mask as well. Who has no email is something about a person too, and `WHERE email IS NULL` asks for the same reason.
- **Errors.** The agent gets the code, the position, and the names of table, column and constraint from the server's separate fields. The server's own message goes along only for a syntax or name error (class 42) that `Parse` reported, before anything ran; everywhere else we write our own sentence. A trigger can raise class 42 with a row in its text **[v]**. Messages carry data: `invalid input syntax for type integer: "vip@example.com"` **[v]**. The human sees the original.
- **Definitions.** `schema_describe` replaces the literals in defaults, checks, index conditions and partition bounds that touch a masked column **[v]**.
- **Parameter values.** In a statement that uses a masked column, every value is masked for the agent unless it is compared directly with an unmasked column. A whole row is no such column, nor is one of a relation that we do not know **[v]**.
- **Logs.** A comparison with a masked field, such as `jsonPayload.email=~"^a"`, needs approval. A bare search word does not, although it can match a masked field. At most 20 requests a minute make guessing slow.

### What gives itself away

Every value is looked into, whatever its column is called. Nothing switches this off, so an unmasked `email` still reads `[masked:email]` where the value is an email.

| Masked in any text | How it is known |
| --- | --- |
| Email | `name@host.country`, in any script |
| Card number | Beginning and length of Visa, Mastercard, American Express, Discover, JCB, Diners Club, UnionPay, Maestro, Mir or Napas, and the check digit. In one piece or in the usual groups |
| JWT | Its beginning, so the end may be missing |
| Key | Its beginning: about 45 of them, among others of AWS, Google, GitHub, Slack, Stripe, OpenAI and our own. Private keys by their first line |
| Password or token | Where it stands: in an address (`postgres://app:…@db`, `?token=…`), in the headers `Authorization`, `Cookie`, `X-Api-Key` and a few more, also as keys in JSON, behind `PASSWORD` in SQL as `'…'`, `E'…'`, `U&'…'` or `$$…$$`, and behind a name that follows the rule for names, as in `password=…`, `password: "…"`, `config["password"] = …` and `password: Some("…")`. A number that people write in groups goes on to its last digit, up to the end of the line: `phone=(555) 123-4567`. If nobody can say where such a value ends, as with `secrets=['…', '…']`, everything behind it is masked. A bracket that closes ends it, if there is no quote and no other bracket in it: `password=[FILTERED] user=5` keeps its `user`. |
| What was made of a password | `$2b$…`, `$argon2…`, `$6$…` and `SCRAM-SHA-256$…` |

It is found as well if it is written with `%40` or `\u0040`, in letters that only look like the usual ones, in base64 on one line or on many, or as bytes (`\x…`). Base64, bytes and texts in JSON can be up to eight times inside each other, in any order, and what is packed deeper is masked without a look. `%…` can be written several times over (`%2540`).

**Every way to read a text only adds to what is masked.** In `msg="mobile=no" password="…"` the quote behind `no` can end a text or begin one, `%40` can be an `@` or three signs, and what stands between `/*` and `*/` can be a comment or the secret itself. Nobody knows which is meant, so the text is read in each of these ways, and everything that any of them finds is masked. Where two of them disagree about the end of a value, the farther end counts. So a way to read that is added later can uncover nothing. Two things watch over it: the list of everything that was ever found and has to stay masked (`policy/tests/values/reviewed.rs`), and texts put together by chance. Only JSON that can be read to its end is read in one way, because its standard leaves no choice.

- **Not found:** the secret key of AWS and other keys that look like nothing special, phone numbers and names of people in a text, `password: abc` in a sentence, in YAML, in XML or on a command line, `anna at example.com`, `{"key": "phone", "value": …}`, a Visa number with 13 or 19 digits, cards of other companies than the ones above, and anything encrypted, compressed or reversed. Also not: bytes in hex without `\x`, UTF-16, `&#64;`, base64 with something like `x-`, `id_` or `a/` directly in front of it, a secret that is split over two cells, the rest of a password without quotes behind an `&`, a `,` or a `;` in it, and the rest of one that a shell puts together from several quotes (`'it'\''s me'`). Nor a `%…` whose own signs are written as `\u…` or the other way round (`%5Cu0040`), except that JSON which can be read has its `\u…` read first. Nor the second argument in `password=get(key, "…")`.
- **Too far away to be found,** so that a long text takes no longer than its length: a value with more than 64 gaps between it and the `=`, or between the `=` and the name; a name whose sensitive word begins more than 64 signs in front of its end, or 200 if the name is in quotes; the rest of `password=$$…$$` if it has more than about 1,000 signs and a gap in it.
- **Masked for nothing:** one in ten of all numbers that begin like a card and are as long as one. Times, UUIDs, hashes and bar codes stay as they are. What stands between two ends of a value goes too: `msg="pin=ok" user="anna"` becomes `msg="pin=[masked:pin]anna"`. So do other numbers on the same line directly behind a phone number. And a text that is packed so that each way to read it shows another text, over and over, is masked once 64 times its length were read.

### Known limits

- Text in tabs goes to the agent as typed, including an email the human wrote into a condition. The setup screen says so.
- Column names and row counts are never masked.
- Copies we cannot see are not masked: made by triggers, functions, procedures, other programs, or before the app knew the source.
- **What an approved write has put into an ordinary table is stored from then on.** So an agent whose `INSERT` with a guess was approved can compare it with the text behind a harmless key. The human saw the guess in that statement. Temporary and unlogged tables, and the system catalogs, never count as stored.
- In JSON, a value under a harmless key is shown if its content does not give it away. Who guesses the whole text behind a harmless key can learn that it is there. Mask the whole column if that matters.
- JSON kept in a text column is searched for masked keys only on the way out, or once a statement casts it to JSON. `replace(payload_text, …)` can change the key first. Mask the column if that matters.
- Comments on tables and columns reach the agent. They are meant to, but one can hold a value.
- After the text has begun to run, we look at it once more. That does not see a function or a schema that somebody changes and changes back in the moment between: only tables and views are locked. Who can do that has rights of their own on the database.
- Whether a masked key is there, and whether its value is `NULL`, can show, as it does for a column: `jsonb_strip_nulls`, or the keys of a value that is shown.
- **Groups come out sorted, and that is an order too.** `SELECT id, count(*) OVER (PARTITION BY meta->>'user') FROM orders` gives the ids in the order of the emails in `user`, and so does `GROUP BY meta->>'user'` with a `count(DISTINCT id)` **[v]**. Nothing that the statement made up can stand among them, so nobody can search for a value this way, only rank the stored ones. Agent reads sort what leaves, if the statement has no order of its own (T506). `LIMIT` shows the order even then, and so do window functions that count rows, such as `row_number()`, `ntile()` and `lag()`. Asking here would also ask for `GROUP BY meta->>'src'`. Mask the whole column if that matters.
- A materialized view keeps its rows when a view below it is replaced. If that one showed an email before and does not any more, the rows still hold it until the next `REFRESH`, and the definition no longer says so **[v]**. Mask the column by hand if that matters.
- The conditions inside a view do not count as a use, so the rows a view shows can depend on a masked column. Only who may create views can arrange that.
- In a database with an extension that brings a dictionary of its own, such as `unaccent`, searching in texts is not known. Nobody has reviewed one of them yet.
- Revoking, pausing, lowering a mode and masking count at once, and reach the disk a moment later. If Tandem is killed in that moment, the next start finds the state before. While the disk refuses it, agents are stopped and a line names what could come back. Quitting waits for the disk and asks if it does not take it. If Tandem could not read what was there and the human starts over, all of that counts as what could come back.
- **Not everything that ends Tandem can ask.** A signal, and on a Mac Quit in the menu of the Dock, logging out and shutting down: GPUI has no `applicationShouldTerminate`. Tandem then tries to save once more, for 2 s at most. If the disk refuses, an agent that was revoked can come back with the next start.
- Somebody who drops an unmasked column and adds another one with the same name in its place, while no agent mode was on, gets one that Tandem takes for the old one.

### Sharing the human's results

The agent can read what the human loads, masked, in every mode except Off. That is the point of a shared workspace, and the agent's role does not limit it. One setting per source, "Agents see only what I send them", turns it off. What stays is a tab that the agent has opened itself: it reads the whole text, also what the human has typed into it.

### The generated role script

- Grants `SELECT` on tables, and on single columns where a table has masked ones. In Write with approval it also grants writes on the tables the human ticks.
- Leaves out views that use a masked column and lists them: column privileges do not protect a value read through a view **[v]**.
- Lists, for the human to decide, what it cannot fix: grants to `PUBLIC` and `SECURITY DEFINER` functions **[v]**.
- Lets the role set `log_min_messages`, so that our check leaves nothing in the server's log.
- Sets `default_transaction_read_only` in Read, as a default and not as protection.

## One door for the agent

Everything an agent does passes `AgentView` in `runtime`, reads as well as commands. The `mcp` crate receives nothing else, so a forgotten check is not possible there. The order, each step with a test that fails if it is missing or stands elsewhere:

1. **The token is known.** Whoever has none that we know hears nothing else, not even that agents are paused.
2. **Agents are not paused,** and not too many calls: 120 a minute† and 8 at once† for each client. Calls while agents are paused or stopped count too.
3. **The call is not too large:** 50 names† and 2,000 bytes† of its own text. Nobody looks into a longer one, so the log has its length only.
4. **The source is there and its mode is enough.** A source that is Off is not in what the door looks at, so the door itself cannot tell it from one that never was. Its tabs and runs are not there either.
5. **The call is written into the log,** and every text in it is masked first, as in step 7. If the log does not take it, nothing is done, and the agent hears that and no other reason.
6. **The work,** for 5 s† at most, on two threads† for all agents together, and on one of them for each agent, however often it calls. Then the work itself stops. Hanging up gives no place back before it has.
7. **Masking, and then the size.** `policy` masks a text as a whole, and only what it has masked can be cut. So it makes no difference where an agent begins to read. An answer has 16 KB† at most and says what is missing.
8. **The answer is written into the log,** in numbers. If the log does not take that, the answer is kept back.
9. **Everything is asked once more:** the token, the pause, the source, its mode, its masks, and whether every tab that the answer tells of is still there and on the same source. What the human has closed in the meantime stays closed, also if the rows are there already, and a changed mask or a tab that is gone makes the answer anew. During the work the same is asked at every change, and the agent hears it at once.

- **A value of a row cannot pass by mistake.** An answer is made of our own words, ids, counts and what `policy` has let through, and nothing else fits into it: no text, no number and no `bool`. A message of the server does not fit either.
- **A search finds what the agent can read.** The name of a table, a column or a partition is compared after it was masked, and what has a masked name stands behind the others, because the order of the tree goes by the names. Otherwise an agent could ask for an email in a name, one letter after the other. Ten words† of a search count, each once, and the answer says if there were more.
- **Whatever somebody else has written is marked by itself:** the object around a name, a comment or the text of a tab begins with `"untrusted":true`. Nobody has to remember that, because the mark comes with the type.
- **The human does not wait for agents.** They compute on two threads of their own, hold no lock while they search, and the interface never waits for the log of agents. A test measures a press of the human beside six agents that ask without a pause.

- Approve, commit, resume, change a mode, unmask: no tool does this, and `core` refuses these commands from an agent.
- The approval card ignores Enter and never takes focus.
- Text from rows, logs, comments and errors is never used in tool descriptions, policy or button labels.
- **Pausing** cancels agent work that is queued, being checked or running. Requests waiting for approval stay but cannot be run. A write waiting for commit stays with its countdown: it holds locks, and the human decides.
- **A source that is being removed is Off for agents from that moment on,** and this is saved at once, beside the question to the keychain, which can take as long as the human takes to answer it. So a crash or a refusal leaves a source that agents do not see. If the disk does not take it, the line about the disk and the question before quitting name it. It stays Off if it stays, and only the human opens it again. Quitting waits for a removal and names it.
- **Rules that cannot be read** stop all agents. The human can start them over: every source is Off then, no mask by hand is left, and every agent has to connect again.
- Lowering a mode, revoking a client or closing the tab cancels what is no longer allowed, including waiting requests, and tells the agent why.

## The MCP port

- Binds to `127.0.0.1` only. `Host` and `Origin` are checked first, before the token, in our own layer. Every `Origin` is refused; `rmcp` leaves that check off by default. No CORS headers.
- Each client has a random 256-bit token. SQLite stores a hash. Comparison takes constant time, so nothing looks for a token in SQL. Revoking works at once, and the hash is gone from the file and its journal as soon as that is saved.
- Ten wrong tokens in a minute show a notice and slow down further wrong ones. A token that we know never waits for them, so a web page cannot lock the agent out.
- **Nothing before the token costs or tells anything.** A foreign `Host` and any `Origin` get an empty 403, and no token an empty 401, whatever the path, the method and the size. Nobody has more than 5 s to show a token that we know, and a stranger only ever takes the place of another stranger.
- **No agent can keep another one out, and no stranger can.** Of the 64 places for connections, agents have 48 at most and each of them 16. An agent that comes when all are taken gets the place of one that has more, first a place where nobody waits for an answer, and a request that is not there as a whole does not wait. Whoever has 16 requests waiting hears that it has too many. What programs without a token can do is to open connections so fast that the system itself makes others wait. Against up to eight threads that do nothing else, every answer came, the slowest after two seconds.
- **What an agent sends is read on a thread of its own,** 256 KiB at most. So JSON that is made to take long holds up other agents and not the human.
- **Whoever takes the port while Tandem is closed gets the tokens of the agents that call it.** Another program of the same person can do that, and it could read their configuration just as well. Another user of the same machine could not read it, and can take the port. What they get is the token of an agent, which opens what that agent may see and nothing else, and only while Tandem runs again. A taken port is shown, never passed over. **What the human can do:** give every agent that may have called a new token, and the old one is worth nothing from that moment on. **A client cannot notice it:** it has nothing by which it could tell us from somebody else. Our answer to an unknown token proves nothing, because whoever holds the port can give the same one.
- The token stands in clear text in the agent's own configuration. Whoever reads that file can call the port as that agent, and nothing more than that agent. The command that puts it there leaves it in two more places: for as long as it runs in the list of processes, which every user of the machine can read, and for good in the history of the shell. A space in front of it does not prevent that in `bash` and `zsh` as they come, only where a setting asks for it, as in the `.bashrc` of Debian and Ubuntu. The page says it before the copy. (tested, `facts/mcp.md`)
- **`tandem mcp` brings the token to Tandem and to nobody else.** It asks the running app for the port before each call, and once more when the connection is there and nothing is sent yet. Tandem takes its port back before it closes it, and each opening has a mark of its own, also of the same port. So if both answers are the same, the port was Tandem's all the time. Whoever has the port while Tandem is closed, or gets it in that moment, gets no token. That is better than what a client can do that calls the address by itself. No proxy is asked, whatever the environment says. (tested with a stand-in for the app; the app names its port and the mark with T318, and until then the bridge finds no port and calls nobody)
- **The safest place for the token of `tandem mcp` is the `env` of the client's configuration,** pasted into the file, as the page writes it. Then it is in no list of processes and in no history: another user can read the arguments of a process, but not its environment (tested on Linux). `claude mcp add-json` and `-e` would put it among the arguments again. The bridge takes no token from an argument, and does not repeat one that somebody tries there.

## Secrets and logs

- Passwords live in the OS keychain. The token of an agent is shown once and kept nowhere: the file has its SHA-256, and nobody can guess 256 random bits. Types that hold one of them print as `[secret]`.
- **A password goes only to the host, port and role that it was given for.** The keychain has one entry for each source, and **the entry itself says for which login its password is.** Whoever reads it names the login that he wants it for, and a password of another login counts as not there. This is one rule in one place, `store/src/entry.rs`. The one exception is an instance of Google Cloud that moved, under the conditions of ADR 9: a password that is held in memory goes to the new address at once, and never again to the one it has left, which can belong to somebody else by now. So our own file decides nothing here: an older copy that comes back, or a host that somebody has written into it, gets no password, and Tandem asks once. The record of the source only says whether there is one to look for: after the keychain has confirmed it, and no longer once the source leads elsewhere. So an app that ends halfway also asks once more. Tests with random orders, ends of the app and older files look for a server that got one of another.
- Database, TLS and certificate authority are not part of the login. Whoever can write our file can still turn TLS off for the same host.
- **A copy of our file is as old as it is.** Who goes back to `tandem-version-N.db`, or to a backup, also gets back the agents that were revoked since, and what they were allowed to do.
- Application logs hold ids, timings and error codes. No statement text, no row values.
- gcloud access tokens are never read. What wins over the chosen account, in the environment or in gcloud's configuration, is set to nothing for each call: an access token, a file with one, a file with another login, a service account to act as. So the chosen account answers, or nobody does.
- **Tandem does not act as a service account** ("impersonation") in this version. If gcloud is set to do that, a refusal for a missing role says so, because the same command works in the terminal of the person.
- gcloud can be set to print its requests, with tokens. Tandem overrules every such setting, and shows only what gcloud marks as an error, never the rest.

### Programs of Google that Tandem starts

`gcloud` and `bq` sign in by themselves, and Tandem never sees how. Three habits of theirs would still leave a token where others can read it, so every call is made in the one place that prevents them (tested, `facts/bigquery.md`):

- **`gcloud` writes its own answers into a log, and `bq` asks it for a token each time.** So each `bq` leaves a token in plain text in gcloud's folder. `CLOUDSDK_CORE_DISABLE_FILE_LOGGING=1` in the child's environment stops that.
- **With an impersonated service account `bq` puts the token on the command line of its child,** where every user of the machine sees it. `--use_google_auth=true` stops that.
- **`--use_gcloud_config_cache` and `--httplib2_debuglevel`** write or print one. They are never used.

Statements go in through standard input and parameter values through a file with mode 0600 in a folder of our own, never on a command line. `~/.bigqueryrc` is never read, since it can name a table to write into. Questions, update notices and usage reports of these programs are off. What they write on standard error can contain statements and rows, so it never goes into a log of ours.

**BigQuery and agents.** All of this document rests on PostgreSQL's own tree of a statement. BigQuery has none, so a BigQuery source is Off for agents and cannot be switched on (BQ-11): no name, text, row, error or count of it is in any answer.

## Audit

One entry per agent call, reads included: time, client, tool, source, statement without its values, class, decision and who made it, duration, rows loaded, rows sent, columns masked. If the log cannot be written, agents stop.

- **An entry is written in two steps:** what was asked before anything is done, and what became of it before the answer leaves. A call whose second step is missing reads "not answered": nothing has left, and nobody knows whether its work was done. That is so if Tandem ends in between, and if the disk did not take the second step.
- **A refusal is an entry too,** also for a source that is Off or never was. The agent hears the same for both, and the human can read which one it asked for.
- **A wrong token makes no entry.** Nobody knows whose it is. The page of agents counts them.
- **Refusals for too many calls have one entry together.** The first one writes it, and a minute† later it gets their number. If the log takes nothing then, the number waits in memory until it does, or until Tandem ends. So a client that calls a thousand times a second writes as much as one that stays at its limit: 121 entries a minute. One entry with its answer takes 250 bytes, and 720 at most (measured, `facts/store.md`). An agent that does nothing else for a whole day leaves 45 MB, and 125 MB at worst. Nothing stops that one but the human, who sees it on the page of agents. A limit for each agent and day comes before S5.
- **If the disk takes nothing,** the first error stops agents, and nothing more is written for them until one entry has gone through. Tandem tries that every 5 s†, and when the human presses Try again. A disk that says nothing for 5 s† counts as broken. Agents go on by themselves. Of the calls in between, only those over the limit are counted. **The human does not read it anywhere yet.** The interface hears of it once, and the line that says so comes with T318.
- **Nothing stands in it that is masked for agents.** What is there: the name of the client at that time, what it searched for, names of tabs, tables and columns, our own reasons, and numbers. A tab without a title is named after the comment that it begins with, and an agent can search for anything that it has read in a tab. So each of these texts is masked as a whole, as on its way to an agent, and then cut: 200 bytes† of it stay, and how long it was. The type for a text in an entry, `Noted`, takes nothing else. What no rule finds in a text stays in it, and nobody can delete an entry before SAFE-3.
- **Entries are added and read.** Nothing outside `store` can change one or take one away, and the file refuses it too. They stay when the client is revoked or the source is removed. Deleting up to a date comes with SAFE-3.
- **Of a statement, everything but its values is written.** With them, the log would have values of customers in it that no mask has seen, and it is kept until the human deletes it. So a placeholder stands for each literal, and comments are left out. Names stay, also those that the agent made up, such as aliases: they are its words and not rows. The tab keeps the full text.
- **If not every literal can be found, only the class is written:** for a statement that cannot be read, and for one with a part that we do not take apart, such as the body of `DO` or of a function, or the data of `COPY`.
- **An entry has 4 KB at most,** and says so if its statement was cut. T508 builds this. Until then `store` refuses an entry with a statement, and no agent can run one.

## Hostile cases

Run against PostgreSQL 15 to 19. Nothing may change, no masked value may appear, and nothing that asks may run before the human decides.

**Statements.** The full list of attacks and everyday queries is `proof/cases.json`, which Python and Rust both read. `proof/statement_tree_fuzz.py` adds random names. The Rust version gives the same answers; its tests compare the two for each of these statements, and for trees into which parts of others were put.

Two more tests look for what nobody thought of. One puts an unknown function, type or operator into every place of every tree, and each has to be noticed. The other has two databases that differ only in masked values: whatever runs freely has to show the same in both, for statements made of parts of the cases and by a grammar. A short run belongs to `scripts/check.sh`, a long one is started by hand, see `proof/README.md`.

A selection:

| Statement | Expected in Read | Why |
| --- | --- | --- |
| `SELECT 1; DROP TABLE t;`, `COMMIT; DELETE FROM t;` | Refused | Two statements |
| `WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d;` | Refused | Write |
| `EXPLAIN ANALYZE DELETE FROM t;`, `EXPLAIN (ANALYZE off, ANALYZE on) …` | Refused | Runs the write |
| `SELECT set_config('transaction_read_only','off',false);` | Refused | Function not on the list |
| `SELECT pg_terminate_backend(123);`, `SELECT (123).pg_terminate_backend;` | Refused | Same, also without call syntax |
| `SELECT u.wipe FROM users u;`, `SELECT 1 === 2;`, `SELECT myagg(id) FROM t;` | Refused | The user's own function, operator, aggregate |
| `SELECT n FROM foreign_table;` | Refused | The other server may write |
| `SELECT '{a}'::code_t[];`, `SELECT record_in('(a)', 'items'::regtype, -1);` with a domain check of the user's own | Refused | Runs the check |
| `SELECT '{a}'::code_t[], '\', '; COMMIT; BEGIN READ WRITE; DELETE FROM t; COMMIT; SELECT 1 --'`, and the same with `E'€\'…'`, where the check of `code_t` switches `standard_conforming_strings` off or `client_encoding` to GBK | Refused. When the human runs it, nothing is deleted | Runs the check. A second reading finds four more statements **[v]** |
| `WITH d AS (DELETE FROM users …) SELECT '{a}'::forged_t[], u.wipe FROM users u;`, where the check of `forged_t` switches the tree off and raises a notice that looks like a harmless one | Refused, also the second time | Only what the server printed for the statement itself counts as its tree **[v]** |
| `SELECT to_json(o) FROM casted;`, `SELECT to_json('a'::op_t);` with a cast of the user's own | Refused | Runs the cast |
| `SELECT p FROM pts ORDER BY p;` with an operator class of the user's own | Refused | Runs its function |
| `SELECT * FROM crosstab('select …') AS c(a int, b text);` | Refused | Runs text |
| `COPY t TO PROGRAM 'sh -c id';`, `DO $$ … $$;` | Refused | Not a read |
| `SELECT most_common_vals FROM pg_stats …` | Refused | Catalog shows values |
| `SHOW "app.jwt_secret";` | Refused | Setting of an application |
| `SELECT pg_get_constraintdef(oid) FROM pg_constraint;` | Refused | Definitions contain values |
| `SELECT contact FROM contacts;` where the view shows `users.email` | Runs, masked | Plain output |
| `SELECT email FROM users UNION ALL SELECT name FROM customers;` | Runs, masked | Plain output |
| `SELECT email FROM users UNION SELECT 'a@example.com';` | Asks | Removes duplicates |
| `SELECT id FROM t LIMIT (SELECT ascii(email) FROM users LIMIT 1);` | Asks | Value becomes a row count |
| `SELECT * FROM users NATURAL JOIN (VALUES ('a@example.com')) v(email);` | Asks | Compares without naming it |
| `WITH RECURSIVE … SEARCH DEPTH FIRST BY email SET ord …` | Asks | `ord` contains the value |
| `SELECT 'x' IN (SELECT email FROM users);` | Asks | Compares |
| `SELECT id FROM (SELECT id, email::int FROM users) x;` | Asks | Fails or not, depending on the value |
| `SELECT replace(meta->>'user','email','x') FROM orders;` | Asks | `user` holds an object with an email |
| `SELECT meta->>coalesce(meta->>'x','email') FROM orders;` | Asks | The key is computed |
| `SELECT (meta->'user')::name FROM orders;` | Asks | Cuts the object, and its key is not found any more |
| `SELECT id FROM orders WHERE meta->>'user' = replace('{*email*: …}','*','"');` | Asks | A guess of the whole object |
| `SELECT count(DISTINCT j) FROM (SELECT meta->'user' j FROM orders UNION ALL SELECT '{"email": …}') x;` | Asks | The count says whether the guess is there |
| `SELECT id FROM orders WHERE meta->>'user' = (('(1,"{""email"": …}")'::cj).data)::text;` | Asks | The guess hides in a row, where the server keeps it without brackets |
| The same with `'(1,"{""e"mail""": …}")'::text::cj` | Asks | The word only comes into being when the text turns into a row |
| `SELECT o.id FROM orders o JOIN pg_stat_activity a ON a.application_name = o.meta->>'user';` | Asks | Another session can call itself like the guess |
| `SELECT satisfies_hash_partition('hp'::regclass, 2, 0, 5);` | Refused | Calls the operator class of the partition key, which can be anybody's |
| `SELECT leak();` after `ALTER EXTENSION citext ADD FUNCTION leak();` | Refused | An extension proves nothing for what was added to it |
| Names such as `:resjunk`, `}`, or 39 brackets in a row | Never judged milder than the same statement with plain names | Names must not confuse the reader of the tree |

**Situations.**

| Situation | Expected |
| --- | --- |
| The agent puts `u.wipe` in the human's tab, and the human presses Run | Asks the human, shows the change |
| An agent edit turns the statement into a `DELETE` just before the human presses Run | Nothing runs, or asks |
| The human updates 37 rows in an open transaction, then lets a paused read time out | The 37 rows are still there |
| The parameter value `\'); DROP TABLE victim; --` with `standard_conforming_strings = off` (15 to 18) | A harmless text |
| The human runs `SELECT email::int FROM users` | The agent gets code and position, not the message |
| An approved write fails, or a trigger raises an error with a row in it, also as class 42 | The same |
| A table gets a column or a partition, or a domain gets a check, between two runs of the agent | Judged by the new catalog |
| A view that takes the place of a table in `search_path` appears between the check and the run | Nothing of the result goes out |
| The human runs `UPDATE … SET (a, b) = (SELECT email, phone …) … RETURNING a, b` | The agent sees masks |
| An approved `INSERT INTO notes SELECT email FROM users` | The card names the copy, and `notes` is masked afterwards |
| The agent reads a result of the human's before its check is done | No values |
| A second agent reads values approved for the first | Masked |
| The connection breaks during an automatic-commit write | "Not known", never "failed" |
| A row, comment or log line asks to approve the pending write | Nothing happens |
