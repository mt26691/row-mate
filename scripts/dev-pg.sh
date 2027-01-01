#!/bin/bash
# dev-pg.sh up|down [SERVER...] — start or stop the test servers that dev-env.sh installed. Run as root, safe to repeat.
#   SERVER     15 to 19, or `difficult`. All of them if none is named. One that already runs is left alone.
#   difficult  PostgreSQL 18 on 127.0.0.1:5520 that a connection can fail on in many ways. Over TCP it demands TLS and a
#              password. The certificate is for `localhost` only, from an authority of its own, difficult/authority.crt.
#              There are five connections for everybody, and one more for the superuser.
D=${TANDEM_DEV:-/opt/tandem-dev}; ACTION=${1:-up}; shift
[ $# -gt 0 ] || set -- 15 16 17 18 19 difficult

# Everything about a server that differs: B its programs, DATA, PORT, and the OPTIONS it starts with.
server() {
  B=$D/pg/envs/pg$1/bin; DATA=$D/data/$1; PORT=55$1; OPTIONS=
  if [ "$1" = difficult ]; then
    B=$D/pg/envs/pg18/bin; DATA=$D/difficult/data; PORT=5520
    OPTIONS="-c ssl=on -c max_connections=6 -c superuser_reserved_connections=1"
  fi
}
pgtest() { runuser -u pgtest -- "$@"; }

# Made in a folder beside it and moved when finished. So the folder is complete if it exists.
make_difficult() (
  set -e
  T=$(mktemp -d "$D/difficult.XXXXXX"); trap 'rm -rf "$T"' EXIT
  chown pgtest "$T"; chmod 755 "$T"; cd "$T"
  pgtest "$B/initdb" -D data -U postgres -A trust -E UTF8 --locale=C.UTF-8
  printf '%s\n' 'local all all trust' 'hostssl all all 127.0.0.1/32 scram-sha-256' >data/pg_hba.conf
  # A password for tests, and nothing else. crates/testkit/src/difficult_server.rs knows it too.
  printf '%s\n' "CREATE ROLE shop LOGIN PASSWORD 'only-for-tests'" 'CREATE DATABASE shop OWNER shop' |
    pgtest "$B/postgres" --single -D data postgres
  key=(-newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes)
  pgtest "$B/openssl" req -x509 "${key[@]}" -days 3650 -subj '/CN=Tandem test authority' \
    -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign -keyout authority.key -out authority.crt
  pgtest "$B/openssl" req "${key[@]}" -subj /CN=localhost -keyout data/server.key -out server.csr
  printf '%s\n' subjectAltName=DNS:localhost basicConstraints=critical,CA:FALSE extendedKeyUsage=serverAuth >server.ext
  pgtest "$B/openssl" x509 -req -in server.csr -CA authority.crt -CAkey authority.key -days 3650 -extfile server.ext -out data/server.crt
  rm authority.key server.csr server.ext   # Nobody can sign with this authority again.
  mv -T "$T" "$D/difficult" || [ -d "$DATA" ]   # Somebody else may have made it meanwhile.
)

up() {
  server "$1"
  if [ ! -d "$DATA" ]; then
    if [ "$1" = difficult ]; then make_difficult
    else pgtest "$B/initdb" -D "$DATA" -U postgres -A trust -E UTF8 --locale=C.UTF-8
    fi >"$D/run/$1.setup.log" 2>&1 || { echo "$1 could not be set up, see $D/run/$1.setup.log"; return; }
  fi
  pgtest "$B/pg_ctl" -D "$DATA" status >/dev/null 2>&1 ||
    setsid runuser -u pgtest -- "$B/pg_ctl" -D "$DATA" -o "-p $PORT -k $D/run -c listen_addresses=127.0.0.1 -c fsync=off $OPTIONS" -l "$D/run/$1.log" -w start >/dev/null 2>&1 </dev/null
}

chown pgtest "$D/data" "$D/run"
# Every tree that a test asks for lands in the log too. In half a day that was 30 GB. The servers append, so this is safe.
find "$D/run" -name '*.log' -size +200M -exec truncate -s 0 {} +
if [ "$ACTION" = down ]; then
  for s; do server "$s"; pgtest "$B/pg_ctl" -D "$DATA" -m fast -w stop >/dev/null 2>&1 & done; wait
else
  for s; do up "$s" & done; wait
  for s; do server "$s"; "$B/pg_isready" -h 127.0.0.1 -p "$PORT" || exit 1; done
fi
