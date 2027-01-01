"""Random names against the walker: no name may make a statement look safer than the same statement with plain names.

usage: statement_tree_fuzz.py SECONDS PORT...
"""
import collections, random, sys, time
from concurrent.futures import ThreadPoolExecutor
import psycopg
import statement_tree_cases as C
from statement_tree import analyse

SHAPES = ["select id as {a}, email as {b} from users", "select id as {a}, u.wipe as {b} from users u", "select id as {a}, u.wipe as {b}, status as {c} from users u", "with {a} as (delete from users returning id), {b} as (select 1) select id from users as {c}",
 "with {a} as (select email as {b} from users) select {b} as {c} from {a}", "select {a}.id from users as {a}, customers as {b}({c}) where {a}.email = 'x'", "select count(*) over {a}, rank() over {b} from users window {a} as (order by email), {b} as (order by id)",
 "select {a}.{b} from (select email as {b}, id as {c} from users) {a}", "select id from users {a} join lateral (select {a}.email as {b}) {c} on {c}.{b} like 'a%'", "delete from users as {a} where {a}.id = 1 returning email as {b}, id as {c}",
 "with recursive {a}({b}, {c}) as (select 1, email from users union all select {b} + 1, {c} from {a} where {b} < 3) select {c} from {a}", "select {b} as {c} from orders, jsonb_to_record(meta) as {a}({b} text)"]
PIECES = ['[', ']', '[ ', ' ]', '}', ')', '{', '(', ':resjunk', ':resjunk true', '} :a b', '] :resno 1', ' ', ':constvalue', ':constvalue 4 [ 0 0 0 0 ]', '<>', '{VAR', '(o 1)', ':varno 1', 'old', 'new', 'é', '\n', '\\', '\\ ', '']
RANK = {'run': 0, 'masked': 1, 'ask': 2, 'refuse': 3}

def name(rnd):
    k = rnd.random()
    if k < .5: n = rnd.choice(['x', '', '', 'é']) + ''.join(rnd.choice('(){} \\[]') if rnd.random() < .3 else '(' for _ in range(rnd.randint(36, 41))) + rnd.choice(PIECES)
    elif k < .8: n = ''.join(rnd.choice('(){} \n\t\\[]":<>1-xé') for _ in range(rnd.randint(1, 62)))
    else: n = ''.join(rnd.choice(PIECES) for _ in range(rnd.randint(1, 4)))
    return n.encode()[:63].decode(errors='ignore')

def run(port, secs):
    rnd, count, weaker, db = random.Random(port), collections.Counter(), [], 'tree_fuzz'
    dsn = f'host=127.0.0.1 port={port} user=postgres dbname='
    with psycopg.connect(dsn + 'postgres', autocommit=True) as a: a.execute(f'drop database if exists {db} with (force)'); a.execute(f'create database {db}')
    with psycopg.connect(dsn + db, autocommit=True) as c:
        c.execute(C.SETUP); notes = []
        c.add_notice_handler(lambda d: notes.append(d.message_detail) if d.message_primary == 'rewritten parse tree:' else None)
        def tree(sql):
            notes.clear(); r = c.pgconn.prepare(b'', sql.encode())
            if r.status != 1: c.execute('rollback to t'); raise LookupError
            return list(notes)
        def verdict(sql):
            f = analyse(tree(sql), cat); return 'refuse' if f.unknown or f.write else 'ask' if f.uses else 'masked' if any(o.startswith('plain') for o in f.outputs) else 'run', f
        with c.transaction(force_rollback=True):
            c.execute('set local debug_pretty_print=off; set local client_min_messages=log; set local debug_print_rewritten=on; savepoint t'); cat = C.Cat(c, tree)
            base = [verdict(s.format(a='"aa"', b='"bb"', c='"cc"')) for s in SHAPES]; end = time.time() + secs
            while time.time() < end:
                i = rnd.randrange(len(SHAPES)); names = ['"' + name(rnd).replace('"', '""') + '"' for _ in 'abc']
                if len(set(names)) < 3 or '""' in names: continue
                sql = SHAPES[i].format(a=names[0], b=names[1], c=names[2])
                try: got, f = verdict(sql)
                except (LookupError, psycopg.Error): count['refused by the server'] += 1; continue
                count['tried'] += 1
                if got == 'refuse' and base[i][0] != 'refuse': count['refused without need'] += 1
                elif RANK[got] < RANK[base[i][0]] or got != 'refuse' and (f.outputs != base[i][1].outputs or f.uses != base[i][1].uses): weaker.append((base[i][0], got, sql, f.outputs, sorted(f.uses)))
                elif got == 'refuse' and f.write < base[i][1].write and not f.unknown: weaker.append(('write', got, sql))
    with psycopg.connect(dsn + 'postgres', autocommit=True) as a: a.execute(f'drop database if exists {db} with (force)')
    return port, dict(count), weaker

if __name__ == '__main__':
    failed = False
    with ThreadPoolExecutor() as ex:
        for port, count, weaker in ex.map(lambda p: run(int(p), float(sys.argv[1])), sys.argv[2:]):
            print(port, count, len(weaker), 'looked safer'); [print('  ', w) for w in weaker[:5]]; failed = failed or bool(weaker)
    sys.exit(failed)
