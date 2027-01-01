#!/bin/bash
# check.sh — everything that must hold before a merge. There is no CI, so nothing else catches it.
# Stops at the first fault, and the last line names it. The full output of each step is in target/check/.
# Run `scripts/dev-env.sh check` and `pg` once before. Must work with bash 3.2, the one on a Mac.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
# Overrides what the caller has set: with one target folder for two worktrees, cargo runs the other one's code.
export CARGO_TARGET_DIR="$PWD/target" CARGO_TERM_COLOR=never
# They can switch lints off, or take another compiler.
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_RUSTFLAGS RUSTDOCFLAGS RUSTUP_TOOLCHAIN CLIPPY_CONF_DIR
LOGS=target/check; mkdir -p "$LOGS"; rm -f "$LOGS"/*.log
SKIPPED=

# step NAME FAULT COMMAND... — FAULT matches the line of the output that says what is wrong.
step() {
  local name=$1 fault=$2 start=$SECONDS log=$LOGS/$1.log line place; shift 2
  printf '%-11s' "$name"
  if "$@" >"$log" 2>&1 </dev/null; then printf 'ok      %4d s\n' $((SECONDS - start)); return; fi
  printf 'FAILED  %4d s\n\n' $((SECONDS - start))
  grep -vE '^ +(Compiling|Checking|Downloading|Downloaded|Finished|Running|Doc-tests) |^test .* ok$' "$log" | head -n 60
  line=$(grep -m1 -E "$fault" "$log" || grep -m1 -E '^error' "$log" || tail -n 1 "$log")
  # Where it is: a place in our code, the crate that cargo-deny rejects, or an entry of deny.toml.
  place=$(grep -m1 -oE -- '--> [^ ]+:[0-9]+:[0-9]+$|├ [^ ]+ v[0-9][^ ]*$' "$log" || grep -m1 -oE 'RUSTSEC-[0-9-]+' "$log")
  printf '\nSTOPPED at %s: %s\n' "$name" "$(echo "$line${place:+ (${place#* })}" | sed "s|$PWD/||g")"
  exit 1
}

# Builds into a second file, so that a check never changes the repository.
design() {
  node design/build.mjs "$LOGS/mockups.html" || return 1
  cmp -s "$LOGS/mockups.html" design/mockups.html && return
  echo "design/mockups.html is older than its sources, run: node design/build.mjs"; return 1
}

# The database of known problems comes from GitHub. Without it there is no answer, and that is not a pass.
advisories() {
  if cargo deny fetch db >"$LOGS/fetch.log" 2>&1; then
    step advisories '^error' cargo deny --locked check advisories
  else
    printf '%-11sSKIPPED, the advisory database could not be fetched, see %s\n' advisories "$LOGS/fetch.log"
    SKIPPED=yes
  fi
}

command -v cargo-deny >/dev/null || { echo "STOPPED: cargo-deny is missing. Run scripts/dev-env.sh check"; exit 1; }

step format '^Diff in' cargo fmt --all --check
step design '^contrast|^[A-Za-z]*Error' design
# Before everything that needs the dependency tree, because cargo says best what is wrong with the tree itself.
step crates '^error' cargo fetch --locked
step licences '^error' cargo deny --locked check licenses sources
advisories
# The same features as in the steps below, see .cargo/config.toml. Otherwise outside crates compile twice.
step graph '^`.*`' cargo test-one tandem-testkit --locked --test dependencies
# Tests that never run and files that are never compiled. Nothing below would notice them.
step sources '^`.*`' cargo test-one tandem-testkit --locked --test sources
# This variable also covers the warnings of cargo itself, which `-D warnings` does not.
step clippy '^(warning|error)' env CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --locked
# The proofs are behind a feature that the steps above leave out.
step proofs '^(warning|error)' env CARGO_BUILD_WARNINGS=deny cargo clippy -p tandem-desktop --all-targets --features driver --locked
step tests '^test .* FAILED$|^error' cargo test --workspace --locked

if [ -n "$SKIPPED" ]; then
  echo "INCOMPLETE after $SECONDS s: outside crates were not checked for known vulnerabilities. The rest passed."
  exit 2   # Not a fault, but not a pass either.
fi
echo "Everything passed in $SECONDS s."
