# Decisions

One file per choice that is hard to reverse. All are **proposed** until the user accepts them at the Phase 0 gate.

| # | Decision |
| --- | --- |
| [1](0001-gpui-kit.md) | Build the interface with GPUI Kit, behind one module |
| [2](0002-text-ownership.md) | The editor owns the screen, `Workspace` owns the revisions |
| [3](0003-classification.md) | PostgreSQL itself tells us what a statement touches; what is not known is not a read |
| [4](0004-masking.md) | A masked column may only be a plain output column |
| [5](0005-reading-rows.md) | Humans read rows directly, agents through a cursor, both as text |
| [6](0006-sessions.md) | One session per human tab, separate sessions for the agent |
| [7](0007-composition-crate.md) | One extra crate that wires the app |
| [8](0008-bigquery-through-bq.md) | BigQuery through `bq`: one warm shell per source, values from its log, and a fallback that names what is lost |
| [9](0009-instance-by-name.md) | A source knows its instance by Google's own name, and that decides whether the password stays |
