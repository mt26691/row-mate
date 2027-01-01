# Proof for ADR 3 and 4

Shows that PostgreSQL's own statement tree is enough to decide whether an agent's statement is a read and which columns to mask. Not product code.

| File | Holds |
| --- | --- |
| `statement_tree.py` | The walker: what is not known, where output columns come from, which masked columns are used otherwise, what a write copies, what a value is compared with |
| `statement_tree_cases.py` | The lists of allowed functions and catalogs, a small schema, 507 attacks, 98 everyday statements, and the expected answers |
| `statement_tree_fuzz.py` | Random names. None may make a statement look safer than it does with plain names. |

Needs the servers from `scripts/dev-env.sh pg` and `psycopg` 3. Creates its own databases and the role `tree_agent`, and removes them.

```bash
python3 knowledge/proof/statement_tree_cases.py 5515 5516 5517 5518 5519
```

```bash
python3 knowledge/proof/statement_tree_fuzz.py 30 5515 5516 5517 5518 5519
```

`refuse` means not a read. `ask` means a masked column is used in another way than plain output. `masked` means it runs and values are replaced. `run` means it runs and nothing is masked.

The Rust version in `connector-postgres` must give the same answer for every case. A new way to attack it goes into the cases first.

## What it does not show

- The list of allowed functions goes by name. The product keeps signatures, for each version (T503).
- `SHOW`, `EXPLAIN` and session statements have no tree. They only appear here as refused (T504).
- Functions the human allowed (SAFE-4) are not in it.
- A mask that stays after a column was renamed (T314) is not in it: the proof reads masks by name.
- The values themselves. It says "search this for masked keys", not how (T302).
