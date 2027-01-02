#!/bin/bash
# prove.sh — runs the real app on a display of its own, uses it as a person would, and takes pictures of it.
#   scripts/prove.sh S0                  the proof of slice S0, how the app starts and ends, and the release
#   scripts/prove.sh S0 --no-release     while working: without the release, whose first build takes minutes
# The steps are tests in crates/desktop/tests/proof/, one file per slice, and life.rs and release.rs for all of them.
# The pictures go to target/proof/S0/.
# Linux only. Several runs at once do not disturb each other: each has its own display, folder and window manager.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

slice=${1:-} option=${2:-}
name=$(echo "$slice" | tr '[:upper:]' '[:lower:]')
if ! [[ $slice =~ ^S[0-9]+$ ]] || ! [ -f "crates/desktop/tests/proof/$name.rs" ]; then
  echo "Which slice? There is a proof for:" \
    "$(ls crates/desktop/tests/proof | sed -n 's/^s\([0-9]*\)\.rs$/S\1/p' | sort -V | xargs)"
  exit 2
fi
case $option in
  "") tests=("$name::" life:: release::) ;;
  --no-release) tests=("$name::" life::) ;;
  *) echo "Unknown option: $option"; exit 2 ;;
esac
for tool in Xvfb openbox xdotool xclip xprop import convert ibus-daemon dbus-daemon; do
  command -v "$tool" >/dev/null || { echo "STOPPED: $tool is missing. Run scripts/dev-env.sh ui"; exit 1; }
done

# Overrides what the caller has set: with one target folder for two worktrees, cargo runs the other one's code.
export CARGO_TARGET_DIR="$PWD/target"
work=$(mktemp -d "${TMPDIR:-/tmp}/tandem-prove.XXXXXX") || exit 1
mkdir "$work/pictures"
started=()
cleanup() {
  # Only what this run has started. The apps end with their tests.
  for pid in ${started[@]+"${started[@]}"}; do kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; done
  rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

proof=(cargo test --locked -p tandem-desktop --features driver --test proof)
typing=$CARGO_TARGET_DIR/proof/tandem-typing
if grep -q 'typing::' "crates/desktop/tests/proof/$name.rs"; then
  # On X11 a library loses letters of Vietnamese, and we do not ship the correction (question 8 in knowledge/README.md).
  # So whatever an input method writes is tried with this build. First, because the next one puts the real app in place.
  corrected=${TANDEM_DEV:-/opt/tandem-dev}/xim-ctext
  [ -d "$corrected" ] || { echo "STOPPED: $corrected is missing. Run scripts/dev-env.sh ui"; exit 1; }
  mkdir -p "$CARGO_TARGET_DIR/proof"
  cargo build --locked --config "paths=[\"$corrected\"]" -p tandem-desktop --features driver &&
    cp "$CARGO_TARGET_DIR/debug/tandem-desktop" "$typing" ||
    { echo "STOPPED: the app with the corrected library does not build."; exit 1; }
fi
"${proof[@]}" --no-run || { echo "STOPPED: the app or its proof does not build."; exit 1; }
# A file that main.rs does not name has no tests, and nothing would fail. Not through a pipe: `grep -q` leaves at the
# first hit, and then the program that still lists would count as failed.
listed=$("${proof[@]}" -- --ignored --list 2>/dev/null)
grep -q "^$name::.*: test$" <<<"$listed" ||
  { echo "STOPPED: no test of $name.rs is marked as ignored, or main.rs does not name the file."; exit 1; }
if [ -z "$option" ]; then
  # Built here and now, as people get it, and not whatever lies in the folder.
  cargo build --release --locked -p tandem-desktop || { echo "STOPPED: the release does not build."; exit 1; }
fi

# The server itself picks a number that is free and writes it down when it is ready.
Xvfb -displayfd 3 -screen 0 1440x900x24 -nolisten tcp 3>"$work/display" 2>"$work/xvfb.log" &
started+=($!)
for _ in $(seq 100); do [ -s "$work/display" ] && break; sleep 0.1; done
[ -s "$work/display" ] || { echo "STOPPED: no display."; cat "$work/xvfb.log"; exit 1; }
DISPLAY=:$(cat "$work/display")
export DISPLAY

# A window manager is necessary for sizes, for the keyboard and to close a window. This one adds nothing to the picture.
cat >"$work/openbox.xml" <<'XML'
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <theme><keepBorder>no</keepBorder></theme>
  <applications><application class="*">
    <decor>no</decor><focus>yes</focus><position force="yes"><x>0</x><y>0</y></position>
  </application></applications>
  <keyboard><keybind key="A-F4"><action name="Close"/></keybind></keyboard>
</openbox_config>
XML
openbox --sm-disable --config-file "$work/openbox.xml" >"$work/openbox.log" 2>&1 &
started+=($!)

TANDEM_PROOF_WORK=$work TANDEM_PROOF_PICTURES=$work/pictures \
  TANDEM_PROOF_RELEASE=$CARGO_TARGET_DIR/release/tandem-desktop TANDEM_PROOF_TYPING=$typing \
  "${proof[@]}" -- --ignored --nocapture --test-threads=1 "${tests[@]}"
result=$?

pictures=$CARGO_TARGET_DIR/proof/$slice
mkdir -p "$CARGO_TARGET_DIR/proof" && rm -rf "$pictures" && mv "$work/pictures" "$pictures"
echo "Pictures: $pictures"
if [ $result -ne 0 ]; then
  echo "$slice is NOT proven."
elif [ -n "$option" ]; then
  echo "$slice works. The RELEASE WAS NOT CHECKED, so this is not its proof."
else
  echo "$slice is proven."
fi
exit $result
