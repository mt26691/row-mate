# 7. One extra crate that wires the app

Proposed, 2027-01-01.

**Situation.** `app` and `mcp` must not depend on each other or on a concrete connector. Some code still has to create all of them and connect them.

**Decision.** Add `desktop`, which holds `main`, builds every part and passes each one what it needs. It contains no behaviour. `cli` stays separate and links none of them.

**Rejected.**
- *Put `main` in `app`.* `app` would depend on everything and the rule would exist on paper only.
- *Load connectors at run time.* A plugin system, which the brief excludes.

**Cost.** One more crate, and adding a connector means one line there.
