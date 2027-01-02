#!/bin/bash
# dev-env.sh [check|pg|ui|all] — what the tests need on a Linux machine without a screen. Run as root, safe to repeat.
#   check  cargo-deny, for scripts/check.sh, and a Python with psycopg for knowledge/proof/, which our tests compare
#          with. It is never part of the app. Looks for the python3 that the fake gcloud needs as well, and for zsh, the
#          shell of every Mac, in which the commands are tried that people copy. Neither root nor Linux, if both are there.
#   pg  PostgreSQL 15 to 19 on 127.0.0.1:5515 to 5519, user postgres, no password. Throwaway data only. And one on 5520
#       on which a connection can fail in many ways, see dev-pg.sh.
#   ui  libraries and a virtual display for building, driving and photographing the app.
set -euo pipefail
D=${TANDEM_DEV:-/opt/tandem-dev}; HERE=$(cd "$(dirname "$0")" && pwd); WHAT=${1:-all}

if [ "$WHAT" = check ] || [ "$WHAT" = all ]; then
  # Not installed here: on a Mac it comes with Apple's command line tools, and that is the person's decision.
  python3 -c 'import fcntl, json, sqlite3' 2>/dev/null || { echo "python3 is missing: crates/testkit/google/gcloud.py needs it" >&2; exit 1; }
  command -v zsh >/dev/null || { [ "$(id -u)" = 0 ] && command -v apt-get >/dev/null && apt-get update -qq && apt-get install -y -qq zsh >/dev/null; } || { echo "zsh is missing: install it with the packages of your system" >&2; exit 1; }
  V=0.22.3; [ "$(cargo deny --version 2>/dev/null)" = "cargo-deny $V" ] || cargo install -q --locked "cargo-deny@$V"
  # crates/connector-postgres/src/tree/tests/python.rs knows this place too.
  V=3.3.11; PY=$HOME/.cache/tandem-dev/python
  [ "$("$PY/bin/python" -c 'import psycopg; print(psycopg.__version__, psycopg.pq.__impl__)' 2>/dev/null)" = "$V binary" ] || {
    python3 -m venv --clear "$PY"
    "$PY/bin/python" -m pip install -q --disable-pip-version-check "psycopg==$V" "psycopg-binary==$V"
  }
fi
[ "$WHAT" != check ] || exit 0

mkdir -p "$D"/{data,run}; chmod 755 "$D"

if [ "$WHAT" != ui ]; then
  id pgtest >/dev/null 2>&1 || useradd -r -d "$D" -s /bin/bash pgtest   # initdb refuses to run as root
  [ -x "$D/micromamba" ] || { curl -fsSL -o "$D/micromamba" https://github.com/mamba-org/micromamba-releases/releases/latest/download/micromamba-linux-64; chmod +x "$D/micromamba"; }
  for v in 15 16 17 18 19; do
    [ -x "$D/pg/envs/pg$v/bin/initdb" ] || "$D/micromamba" create -y -q -r "$D/pg" -n "pg$v" -c conda-forge --override-channels "postgresql=$v"
  done
  "$HERE/dev-pg.sh" up
fi

if [ "$WHAT" != pg ]; then
  P="xvfb openbox imagemagick xdotool xclip x11-utils mesa-vulkan-drivers libgtk-3-dev libwebkit2gtk-4.1-dev libxkbcommon-x11-dev libwayland-dev ibus ibus-unikey cmake clang"
  # shellcheck disable=SC2086
  dpkg -s $P >/dev/null 2>&1 || { apt-get update -qq; DEBIAN_FRONTEND=noninteractive apt-get install -y -qq $P >/dev/null; }
  # X11 input methods lose letters after characters like "ế" (knowledge/facts/gpui-kit.md). Fixed here for our own
  # tests only, in a copy outside the repository. Use it with:
  #   cargo ... --config 'paths=["/opt/tandem-dev/xim-ctext"]'
  if [ ! -d "$D/xim-ctext" ]; then
    curl -fsSL https://static.crates.io/crates/zed-xim-ctext/zed-xim-ctext-0.3.0.crate | tar -xz -C "$D"
    sed -i 's/(Some(0x25), Some(0x40)) => {}/(Some(0x25), Some(0x40)) => result.push_str(\&encoding_rs::mem::decode_latin1(iter.as_slice())),/' "$D/zed-xim-ctext-0.3.0/src/lib.rs"
    grep -q 'decode_latin1(iter.as_slice())' "$D/zed-xim-ctext-0.3.0/src/lib.rs"
    mv "$D/zed-xim-ctext-0.3.0" "$D/xim-ctext"
  fi
fi
