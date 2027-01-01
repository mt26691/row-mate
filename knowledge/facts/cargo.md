# Cargo and cargo-deny

Checked with cargo 1.100.1 and cargo-deny 0.22.3 on 2027-01-01.

- Cargo picks the features of outside crates from the packages it is told to build. `cargo build -p tandem-app` therefore compiles 70 outside crates again that the workspace build has already compiled. The short commands in `.cargo/config.toml` avoid it. (tested)
- Two worktrees that share one target folder silently run each other's code. (tested)
- `CARGO_BUILD_WARNINGS=deny` turns every warning into an error, those of cargo itself too. (tested)
- `cargo metadata` mixes the features of dev-dependencies into its answer. `cargo tree -e no-dev` does not. (the second half tested)
- cargo-deny reports unmaintained and unsound crates only for direct dependencies unless `deny.toml` says `"all"`, and it skips the licences of dev-dependencies without `include-dev = true`. (source, tested)
- It knows withdrawn crates only as far as cargo's local copy of the index is fresh. (source)
