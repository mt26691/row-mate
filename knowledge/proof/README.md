# Proof for ADR 3 and 4

Shows that PostgreSQL's own statement tree is enough to decide whether an agent's statement is a read and which columns to mask. Not product code.

| File | Holds |
| --- | --- |
| `statement_tree.py` | The walker: what is not known, where output columns come from, which masked columns are used otherwise, what a write copies, what a value is compared with |
| `cases.json` | A small schema, 521 attacks, 98 everyday statements, and the expected answers. The tests of `connector-postgres` read it too. |
| `statement_tree_cases.py` | The lists of allowed functions and catalogs. Runs the cases. |
| `statement_tree_fuzz.py` | Random names. None may make a statement look safer than it does with plain names. |
| `statement_tree_compare.py` | Reads trees for the tests of `connector-postgres`, which compare them with their own |

Needs the servers from `scripts/dev-env.sh pg`, and the Python with `psycopg` that `scripts/dev-env.sh check` installs. Creates its own databases and the role `tree_agent`, and removes them.

```bash
~/.cache/tandem-dev/python/bin/python knowledge/proof/statement_tree_cases.py 5515 5516 5517 5518 5519
```

```bash
~/.cache/tandem-dev/python/bin/python knowledge/proof/statement_tree_fuzz.py 30 5515 5516 5517 5518 5519
```

`refuse` means not a read. `ask` means a masked column is used in another way than plain output. `masked` means it runs and values are replaced. `run` means it runs and nothing is masked.

The Rust version in `connector-postgres` must give the same answer for every case. A new way to attack it goes into `cases.json` first. `{n}` in a shape stands for each of the names of its group.

Every test run compares how both read the trees of all cases, and of a few random names. This compares random names for a minute on each server:

```bash
TANDEM_TREE_SECONDS=60 cargo test-one tandem-connector-postgres random_names -- --nocapture
```

## What it does not show

- The list of allowed functions goes by name. The product keeps signatures, for each version (T503).
- `SHOW`, `EXPLAIN` and session statements have no tree. They only appear here as refused (T504).
- Functions the human allowed (SAFE-4) are not in it.
- A mask that stays after a column was renamed (T314) is not in it: the proof reads masks by name.
- The values themselves. It says "search this for masked keys", not how (T302).
