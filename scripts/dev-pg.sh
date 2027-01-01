#!/bin/bash
# dev-pg.sh up|down — start or stop the test servers that dev-env.sh installed.
D=${TANDEM_DEV:-/opt/tandem-dev}; chown pgtest "$D/data" "$D/run"
for v in 15 16 17 18 19; do
  B=$D/pg/envs/pg$v/bin
  if [ "${1:-up}" = down ]; then
    runuser -u pgtest -- "$B/pg_ctl" -D "$D/data/$v" -m fast -w stop >/dev/null 2>&1
  else
    [ -d "$D/data/$v" ] || runuser -u pgtest -- "$B/initdb" -D "$D/data/$v" -U postgres -A trust -E UTF8 --locale=C.UTF-8 >/dev/null 2>&1
    runuser -u pgtest -- "$B/pg_ctl" -D "$D/data/$v" status >/dev/null 2>&1 ||
      setsid runuser -u pgtest -- "$B/pg_ctl" -D "$D/data/$v" -o "-p 55$v -k $D/run -c listen_addresses=127.0.0.1 -c fsync=off" -l "$D/run/$v.log" -w start >/dev/null 2>&1 </dev/null
  fi &
done; wait
[ "${1:-up}" = down ] || for v in 15 16 17 18 19; do "$D/pg/envs/pg$v/bin/pg_isready" -h 127.0.0.1 -p "55$v" || exit 1; done
