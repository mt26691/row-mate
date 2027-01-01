#!/bin/bash
# worktree.sh — one folder per task, with its own branch and its own target folder that is already warm. Linux only.
#   worktree.sh T105 [BRANCH]   s1/T105 in ../wt/T105, from BRANCH or else from the branch of the main checkout
#   worktree.sh rm T105         removes the folder and the branch, unless work would be lost
#   worktree.sh seed [BRANCH]   only builds the outside crates again, if something changed
# TANDEM_WORKTREES is the folder for all of them, if it is not ../wt beside the main checkout.
#
# The outside crates are compiled once, in the seed `.seed/target`, and every worktree gets hard links to them.
# Our own crates are never in it: the same crate in two worktrees has the same file name, and cargo would run the
# other one's code.
set -euo pipefail
# What the caller has set must not end up in a seed that others use.
unset CARGO_TARGET_DIR RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTUP_TOOLCHAIN

die() { echo "STOPPED: $*" >&2; exit 1; }
usage() { sed -n '3,6s/^# *//p' "$0" >&2; exit 2; }

MAIN=$(git -C "$(dirname "$0")" worktree list --porcelain | sed -n '1s/^worktree //p')
WT=$(realpath -m "${TANDEM_WORKTREES:-$MAIN/../wt}"); SEED=$WT/.seed
cd "$MAIN"

# What the commands in .cargo/config.toml and scripts/check.sh need. Add a line here when a command that engineers
# use often compiles outside crates in a new worktree. The seed notices the change by itself.
compile() {
  cargo build --locked "$@" --workspace &&
    cargo test --locked "$@" --workspace --no-run &&
    cargo clippy --locked "$@" --workspace --all-targets &&
    cargo test --locked "$@" -p tandem-desktop --features driver --test proof --no-run &&
    cargo clippy --locked "$@" -p tandem-desktop --all-targets --features driver
}

# Brings the seed up to date with a commit. Cargo decides what has to be compiled again.
seed() {
  local src=$SEED/src units=$SEED/units key start=$SECONDS
  rm -rf "$src"; mkdir "$src"
  git archive "$1" Cargo.toml Cargo.lock rust-toolchain.toml .cargo crates | tar -x -C "$src"
  cd "$src"
  key=$({ rustc -vV; cargo -V; declare -f compile
    find . -name 'Cargo.*' -o -name rust-toolchain.toml -o -path './.cargo/*' | sort | xargs sha256sum; } | sha256sum)
  if [ "$key" != "$(cat "$SEED/key" 2>/dev/null)" ]; then
    echo "The seed does not fit Cargo.lock, the toolchain, a profile or a feature. Compiling outside crates, see $SEED/log"
    rm -f "$SEED/key"
    # Empty sources: only the manifests decide about outside crates, and a seed must not wait for our code to compile.
    find crates -name '*.rs' | while read -r file; do echo 'fn main() {}' >"$file"; done
    CARGO_TARGET_DIR=$SEED/target CARGO_BUILD_WARNINGS=allow compile --message-format=json-render-diagnostics \
      >"$SEED/messages" 2>"$SEED/log" || { tail -n 30 "$SEED/log" >&2; die "the outside crates do not compile"; }
    # Keep only what cargo named as an outside crate just now. The rest is ours, or from an older Cargo.lock.
    cd "$SEED/target/debug"
    grep -v '"package_id":"path+' "$SEED/messages" | grep -oE 'build/[^/"]+/[0-9a-f]{16}/' | sort -u >"$units" ||
      die "cargo named no outside crate in $SEED/messages"
    find . -mindepth 1 -maxdepth 1 ! -name build -exec rm -rf {} +
    find build -mindepth 2 -maxdepth 2 -printf '%p/\n' | sort | comm -23 - "$units" | xargs -r rm -rf
    find build -mindepth 1 -maxdepth 1 -empty -delete
    rm -f "$SEED/messages" "$units"
    echo "$key" >"$SEED/key"
    echo "The seed is ready after $((SECONDS - start)) s."
  fi
  rm -rf "$src"; cd "$MAIN"
}

# One worktree must never see what a build in another one writes. Only libraries are safe to link: rustc writes them
# under another name and renames. Cargo, build scripts and some linkers write into the file that is there.
# The folder gets its name last: cargo must not find one that still shares files because this was killed in between.
warm() {
  cp -al "$SEED/target" "$1/target.new"
  cd "$SEED/target"
  find . -type f ! -name 'lib*-????????????????.rlib' ! -name 'lib*-????????????????.rmeta' -print0 |
    xargs -0 cp -a --parents --remove-destination -t "$1/target.new"
  mv "$1/target.new" "$1/target"
  cd "$MAIN"
}

task() {
  [[ ${1:-} =~ ^T[0-9]{3,4}$ ]] || usage
  ID=$1; BRANCH=s$((10#${ID:1} / 100))/$ID; DIR=$WT/$ID
}

# Sets COMMIT. Never falls back to main: a task that starts there misses the work of its slice.
base() {
  local name=${1:-}
  if [ -z "$name" ]; then
    name=$(git symbolic-ref -q --short HEAD) || die "the main checkout is on no branch. Name the branch of the slice."
    [ "$name" != main ] || die "the main checkout is on main. Name the branch of the slice, or main if you mean it."
  fi
  COMMIT=$(git rev-parse -q --verify "$name^{commit}") || die "there is no branch $name"
  FROM="$name, $(git log -1 --format='%h %s' "$COMMIT")"
}

# One run at a time. The others wait here, also while the first one compiles the seed.
lock() {
  command -v flock >/dev/null || die "flock is missing. This script runs on Linux only."
  mkdir -p "$SEED"; exec 9>"$SEED/lock"
  flock -n 9 || { echo "Another run of this script is at work. Waiting for it."; flock 9; }
}

create() {
  task "$1"; base "${2:-}"; lock
  [ ! -e "$DIR" ] || git worktree list --porcelain | grep -qxF "worktree $DIR" ||
    die "$DIR exists and is no worktree. A run that was killed can leave one. Look at it and delete it yourself."
  [ ! -d "$DIR/target.new" ] || die "$DIR is not finished, because its run was killed. Remove it: worktree.sh rm $ID"
  [ ! -e "$DIR" ] || die "$DIR exists"
  ! git show-ref -q --verify "refs/heads/$BRANCH" || die "the branch $BRANCH exists"
  seed "$COMMIT"
  trap 'cd "$MAIN"; git worktree remove --force "$DIR" || :; git branch -qD "$BRANCH" || :; echo "STOPPED: $ID was not created" >&2' EXIT
  git worktree add -q -b "$BRANCH" "$DIR" "$COMMIT"
  warm "$DIR"
  trap - EXIT
  echo "$DIR is ready, on $BRANCH from $FROM"
}

remove() {
  local heads=HEAD lost
  task "$1"
  git worktree list --porcelain | grep -qxF "worktree $DIR" || die "$DIR is not a worktree"
  rm -rf "$DIR/target.new"   # From a run that was killed.
  lost=$(git -C "$DIR" status --porcelain --untracked-files=normal)
  [ -z "$lost" ] || die "$DIR has changes that are not committed:"$'\n'"$lost"
  ! git show-ref -q --verify "refs/heads/$BRANCH" || heads="HEAD $BRANCH"
  # shellcheck disable=SC2086
  lost=$(git -C "$DIR" log --oneline $heads --not --exclude="$BRANCH" --branches --remotes)
  [ -z "$lost" ] || die "these commits of $ID are in no other branch:"$'\n'"$lost"
  git worktree remove "$DIR"
  [ "$heads" = HEAD ] || git branch -D "$BRANCH"
  echo "Removed $DIR"
}

case ${1:-} in
  rm) [ $# = 2 ] || usage; remove "$2";;
  seed) [ $# -le 2 ] || usage; base "${2:-}"; lock; seed "$COMMIT"; echo "The seed fits $FROM";;
  *) [ $# = 1 ] || [ $# = 2 ] || usage; create "$@";;
esac
