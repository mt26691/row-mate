# Proof for ADR 3 and 4

Shows that PostgreSQL's own statement tree is enough to decide whether an agent's statement is a read and which columns to mask. Not product code.

| File | Holds |
| --- | --- |
| `statement_tree.py` | The walker: what is not known, where output columns come from, which masked columns are used otherwise, what a write copies, what a value is compared with |
| `cases.json` | A small schema, 896 attacks, 145 everyday statements, and the expected answers. The run prints these numbers. The attacks are 617 that are written out, 228 that come of names put into shapes, 28 for newer servers, 18 with tables of the session and 5 after an administrator brought something; 62 of them stand beside an attack and have to run freely. The tests of `connector-postgres` read it too. |
| `statement_tree_attached.py` | Which tables run code of somebody's own when they are read, because of an index, a check, statistics or a partition key |
| `statement_tree_cases.py` | The lists of allowed functions and catalogs. Runs the cases. |
| `statement_tree_fuzz.py` | Random names. None may make a statement look safer than it does with plain names. |
| `statement_tree_compare.py` | Reads and judges trees for the tests of `connector-postgres`, which compare that with what they find |

Needs the servers from `scripts/dev-env.sh pg`, and the Python with `psycopg` that `scripts/dev-env.sh check` installs. Creates its own databases and the role `tree_agent`, and removes them.

```bash
~/.cache/tandem-dev/python/bin/python knowledge/proof/statement_tree_cases.py 5515 5516 5517 5518 5519
```

```bash
~/.cache/tandem-dev/python/bin/python knowledge/proof/statement_tree_fuzz.py 30 5515 5516 5517 5518 5519
```

Besides the cases it puts something unknown into every label of every tree that is known, and each has to be noticed.

`refuse` means not a read. `ask` means a masked column is used in another way than plain output. `masked` means it runs and values are replaced. `run` means it runs and nothing is masked.

The Rust version in `connector-postgres` must give the same answer for every case. A new way to attack it goes into `cases.json` first. `{n}` in a shape stands for each of the names of its group. `temporary` needs tables of the session itself, so its cases come late and with a catalog of their own. `later` is what a superuser adds to the database one day, and what is refused from then on.

Every test run compares how both read and judge the trees of all cases, of a few random names, and of a few trees with parts of others in them. This does it for a minute on each server:

```bash
TANDEM_TREE_SECONDS=60 cargo test-one tandem-connector-postgres python:: -- --nocapture
```

Whether a statement gives something away is asked of the server itself: two databases are alike except for what is masked, and everything that runs freely has to look the same in both. This goes on for half an hour with new statements, and prints each one that does not:

```bash
TANDEM_PG=15,19 TANDEM_TREE_SECONDS=1800 cargo test-one tandem-connector-postgres twins:: -- --nocapture
```

Each line says `VALUE` or `order`. `VALUE` is always a leak. `order` means that the same comes out for other masked values which sort alike: either the statement sorts by them, which is a leak, or it shows in which order the server gave out its groups, a known limit in `../SECURITY.md`. A grouping below `lead`, `row_number` or `array_agg` is mostly the second. On 2027-01-02 it made 1.6 million statements on 15 and 19 in an hour. 71,552 of them ran freely and met masked values, and two differed, both by the order of groups.

One grammar statement in eight joins two sources by the texts behind their keys, often a stored one with a guess. On 2027-01-02, 69,869 such pairs in 20 minutes on 15 and 19 looked the same in both databases without any masking, and none of the 11,297 statements that ran freely showed a masked value; one differed by the order of groups. Whether this test would notice was tried with the rules taken out: a temporary table that counts as stored shows 84 times in a minute, and two texts compared whatever they hold some 400 times. Without the rule that both texts come straight from a table, nothing shows: guesses are followed by another rule, and this one is a second wall. Both holes of the third review show as soon as their rule is gone, in 45 seconds on 15 and on 19: a guess inside of a row or an array of a domain 15 times, and one that another session gives itself as a name 43 times. With the rules in place, and both kinds of guesses in the grammar, an hour on two cores made 233,488 statements on 15 and 19. 8,349 of them ran freely and met masked values, and none differed.

## What it does not show

- The list of allowed functions of the server goes by name. The product keeps signatures, for each version (T503). Those of extensions have theirs already.
- `SHOW`, `EXPLAIN` and session statements have no tree. They only appear here as refused (T504).
- Functions the human allowed (SAFE-4) are not in it.
- A mask that stays after a column was renamed (T314) is not in it: the proof reads masks by name.
- The values themselves. It says "search this for masked keys", not how (T302).
