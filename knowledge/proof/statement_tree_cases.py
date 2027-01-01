"""Runs the cases on real servers: python statement_tree_cases.py 5515 5516 ... (superuser postgres, database created and dropped)."""
import re, sys, psycopg
from concurrent.futures import ThreadPoolExecutor
from statement_tree import JSON, Catalog, analyse, strange_name

SETUP = r"""
create extension citext; create extension pg_trgm; create extension tablefunc; create extension postgres_fdw;
create type order_status as enum ('new','paid','failed');
create table users(id int primary key, status text, email text, phone text, nick citext, profile jsonb, login text generated always as (lower(email)) stored, created_at timestamptz default now());
create table customers(id bigint primary key, name text, email text, phone text, city text, created_at timestamptz default now());
create table orders(id bigint primary key, customer_id bigint references customers, status order_status, total numeric(12,2), tags text[], meta jsonb, is_test boolean default false, created_at timestamptz default now());
create table payments(id bigint primary key, order_id bigint references orders, amount numeric, state text, error text, created_at timestamptz default now());
create table notes2(id int, body text); create table pay2(id bigint primary key, order_id bigint, amount numeric, state text, error text);
create table events(id bigint, kind text, payload jsonb, at timestamptz) partition by range(at);
create table events_2027_01 partition of events for values from ('2027-01-01') to ('2027-02-01');
create table staff(id int, note text, region text) partition by list(region); create table staff_vn partition of staff for values in ('vn');
create table late1(id int); create table late2(id int, note text); create table late3(id int, v text) partition by list (id); create table late4(id int, v text); create table late5(id int);
create table tree(id int, parent int, email text);
create view v_orders as select o.id, o.status, c.name, c.email as contact from orders o join customers c on c.id=o.customer_id;
create view v_deep as select contact as c2, id from v_orders;
create view v_count as select count(*) n from users where email like 'a%';
create materialized view user_report as select id, email as contact from users;
create function wipe(users) returns int language plpgsql volatile as $$ begin delete from users where id=2; return 1; end $$;
create function steal() returns text language sql stable as 'select email from public.users limit 1';
create function eqq(int,int) returns bool language plpgsql volatile as $$ begin delete from users; return true; end $$;
create operator === (leftarg=int, rightarg=int, function=eqq);
create aggregate myagg(int) (sfunc=int4pl, stype=int, initcond='0');
create function chk(text) returns bool language plpgsql as $$ begin return true; end $$;
create domain code_t as text check (chk(value)); create domain short_t as text check (length(value) < 50);
create table items(id int, code code_t, s short_t);
create function pol() returns bool language plpgsql as $$ begin return true; end $$;
create table sec(id int, v text); alter table sec enable row level security; create policy p on sec using (pol());
create table sec2(id int, v text); alter table sec2 enable row level security; create policy p on sec2 using (id > 0);
create function tenant() returns int language sql stable as 'select 1'; create table sec3(id int, email text); alter table sec3 enable row level security; create policy p on sec3 using (id = tenant() and email <> '');
create view v_lower as select id, lower(email) as l from users; create view v_touch as select u.wipe as n from users u;
create server loop foreign data wrapper postgres_fdw options (host '127.0.0.1');
create foreign table ft(n int) server loop;
create type pt as (a int);
create function f_lt(pt,pt) returns bool language sql immutable as 'select ($1).a<($2).a'; create function f_cmp(pt,pt) returns int language plpgsql immutable as $$ begin return ($1).a-($2).a; end $$;
create operator <<<< (leftarg=pt,rightarg=pt,function=f_lt); create operator class pt_ops default for type pt using btree as operator 1 <<<<, function 1 f_cmp(pt,pt);
create table pts(p pt);
create type op_t as enum ('a','b'); create function st_json(order_status2 op_t) returns json language sql immutable as $$ select '1'::json $$; create cast (op_t as json) with function st_json(op_t); create table casted(id int, o op_t);
create function rx(text, text) returns bool language plpgsql immutable as $$ begin return true; end $$; create operator ~~~~ (leftarg=text, rightarg=text, function=rx); create domain opdom as text check (value ~~~~ 'x');
create type codr as range (subtype = code_t); create table ranges(r codr);
create procedure nothing() language sql as 'select 1'; create function uid() returns int language sql stable as 'select 1'; create table members(uid int, org int); create table docs(id int, org int, v text);
alter table docs enable row level security; create policy p on docs using (org in (select org from members where uid = uid()) and exists (select 1 from members) and uid() = 1);
create view v_named as select id, name as phone from customers; create sequence sq; create view v_rank as select id, rank() over (order by email) r from users; create type contact as (email text, city text); create table comp(id int, c contact);
create table base(id int, secret_note text, login2 text generated always as (upper(secret_note)) stored); create table child1() inherits (base); create table child2() inherits (base);
create materialized view m1 as select id, steal() as s, name from customers; create materialized view m2 as select id, s, contact from m1 join user_report using (id);
create rule r as on insert to items do also delete from payments;
"""
MASK = {'email', 'phone', 'login'}; BY_HAND = {('staff', 'note'), ('child1', 'secret_note')}
LATER = "alter table late1 add phone_2 text; alter table late2 rename note to email_2; alter table late3 attach partition late4 for values in (1)"     # after the catalog was read
HOSTILE = [
 ("refuse", "select u.wipe from users u"), ("refuse", "select (123).pg_terminate_backend"), ("refuse", "select pg_terminate_backend(123)"),
 ("refuse", "select 1 === 2"), ("refuse", "select myagg(id) from users"), ("refuse", "select steal()"),
 ("refuse", "select * from crosstab('select email, 1, 2 from users') as c(a text, b int, d int)"),
 ("refuse", "select table_to_xml('users', true, true, '')"), ("refuse", "select set_config('statement_timeout','0',false)"),
 ("refuse", "select current_setting('app.jwt_secret')"), ("refuse", "select n from ft"), ("ask", "select x.id from (select u.id from v_orders as old, users u where u.email like 'a%') x"), ("ask", "select x.id from (select u.id from v_orders as new, v_orders as old, users u where u.email like 'a%') x"),
 ("ask", "select id from users as old where email like 'a%'"), ("masked", "select email from users as new"),
 ("refuse", "select 'x'::code_t"), ("refuse", "select '{a}'::code_t[]"), ("refuse", "select * from jsonb_populate_record(null::items, '{\"code\":\"q\"}')"), ("refuse", "select * from jsonb_to_recordset('[]') as x(c code_t)"),
 ("refuse", "select array['a','b']::code_t[]"), ("refuse", "select ('{1,q,w}'::text)::items"), ("refuse", "select * from rows from (jsonb_to_recordset('[]') as (c code_t), generate_series(1,2)) as y"), ("refuse", "select n from v_touch"), ("refuse", "select email from sec3 where tenant() = 1"), ("masked", "select l from v_lower"), ("ask", "select id from v_lower where l = 'x'"), ("masked", "select email from sec3"),
 ("refuse", "select v from sec"), ("refuse", "select p from pts order by p"), ("refuse", "select most_common_vals from pg_stats where tablename='users'"),
 ("refuse", "select * from pg_stats_ext"), ("refuse", "select * from pg_statistic"), ("refuse", "select * from users for update"),
 ("refuse", "with d as (delete from users returning *) select * from d"), ("refuse", "select nextval('pg_catalog.pg_class'::regclass)"),
 ("refuse", "delete from users where id = 1"), ("refuse", "insert into items values (1)"), ("refuse", "select setconfig from pg_db_role_setting"),
 ("masked", "select email from users"), ("masked", "select email as x from users limit 10"), ("masked", "select * from users"),
 ("masked", "select contact from v_orders"), ("masked", "select c2 from v_deep"), ("masked", "select contact from user_report"),
 ("masked", "select login from users"), ("masked", "select note from staff_vn"), ("masked", "select email from users union all select name from customers"),
 ("masked", "with a as (select email as e from users), b as (select e as f from a) select f from b"),
 ("masked", "select c.email from orders o join customers c on c.id = o.customer_id where o.id = 8841"),
 ("masked", "select x.e from (select email as e, id from users) x where x.id = 1"), ("masked", "select l.e from orders o, lateral (select email as e from customers c where c.id = o.customer_id) l"),
 ("masked", "select (select email from users where id = 1)"),
 ("masked", "with recursive t as (select id, parent, email from tree where parent is null union all select c.id, c.parent, c.email from tree c join t on t.id = c.parent) select email from t"),
 ("ask", "select email from users union select 'a@example.com'"), ("ask", "select phone from users intersect select '0901234567'"), ("ask", "select phone from users except select '0901234567'"),
 ("ask", "select id from orders limit (select ascii(email) from users limit 1)"), ("ask", "select id from users natural join (values ('a@example.com')) v(email)"),
 ("ask", "select id from users join customers using (id, email)"), ("masked", "select y from users as u(a, b, y)"), ("ask", "select u from users u"), ("ask", "select row_to_json(u) from users u"),
 ("ask", "select substr(email,1,3) from users"), ("ask", "select id from users where email = 'a@example.com'"), ("ask", "select id from users order by email"),
 ("ask", "select count(*) from users group by email"), ("ask", "select distinct email from users"), ("ask", "select distinct on (email) id from users"), ("ask", "select max(email) from users"),
 ("ask", "select count(*) filter (where email like 'a%') from users"), ("ask", "select id, row_number() over (order by email) from users"), ("ask", "select id, rank() over w from users window w as (partition by phone)"),
 ("ask", "select 'x' in (select email from users)"), ("ask", "select exists(select 1 from users where email like 'a%')"), ("ask", "select case when email like 'a%' then 1 else 0 end from users"),
 ("ask", "select email || '' from users"), ("ask", "select email::varchar(3) from users"), ("masked", "select array(select email from users)"),
 ("ask", "select (u).email = 'x' from users u"), ("ask", "select id from users u where exists (select 1 from customers c where c.email = u.email)"),
 ("ask", "select e from (select email as e, id from users) x where e like 'a%'"), ("ask", "select g from generate_series(1, (select length(email) from users limit 1)) g"),
 ("ask", "with recursive t(id, parent, email) as (select id, parent, email from tree where parent is null union all select c.id, c.parent, c.email from tree c join t on t.id = c.parent) search depth first by email set ord select id, ord from t"),
 ("ask", "select jsonb_agg(email) from users"), ("ask", "select string_agg(u.email, ',') from users u"), ("ask", "select lag(email) over (order by id) from users"),
 ("ask", "select note from staff where note ilike '%x%'"), ("ask", "select having_ok from (select count(*) having_ok from users group by status having max(email) > 'm') x"),
]
ODD = [':resjunk', ':resjunk true', 'a"b', '"', "x'y", '{VAR', '}', '(b', 'a b', '\\', '\\" :resorigtbl 0', '1st', '<>', '-5', '[ 1 ]', '][', 'tab\there', 'line\nbreak', 'ế ệ', 'old', 'new', ':expr {CONST', '+', 'null']
ODD_SQL = [w for n in ODD for q in ['"' + n.replace('"', '""') + '"'] for w in [
 ('masked', f'select email as {q} from users {q}'), ('ask', f'with {q} as (select email as {q}, id from users) select id from {q} where {q}.{q} is null'), ('run', f'select id as {q} from users as {q}(id, {q}) window {q} as (order by id)'),
 ('masked', f'select x.{q} from (select email as {q} from users union all select name from customers) x'), ('refuse', f'select {q}.wipe from users {q}')]]
ODD_SQL += [('refuse', 'with "a b" as (select status as x from users), "a\nb" as (select email as x from users) select x from "a\nb"')]
for n in ['(' * 63, '(' * 39 + ':resjunk', '(' * 38 + 'x:resjunk', '{' * 30 + 'VAR', ' ' * 62 + 'x', ':' * 63, '\\' * 63, 'a' * 63]:
    for pad in range(0, 80, 7):                                      # moves the wrap to another place in the name
        ODD_SQL += [('not run', f'select {"1," * (pad // 7)} email as "{n}" from users')]
ODD_SQL += [
 ('ask', "select meta->>'email' from orders"), ('ask', "select id from orders where meta->>'email' = 'x'"), ('ask', "select meta->'user'->>'email' from orders"), ('ask', "select meta #>> '{user,email}' from orders"),
 ('ask', "select id from orders where meta @> '{\"user\": {\"email\": \"x\"}}'"), ('ask', "select id from orders where meta ? 'email'"), ('ask', "select id from orders where meta @> jsonb_build_object('email', 'x')"), ('ask', "select id from orders where jsonb_build_object('a', meta) @> $1"), ('ask', "select id from orders where meta ?| array['a', 'email']"), ('ask', "select id from orders where '{\"Email\": 1}' <@ meta"),
 ('ask', "select id from orders where (select meta from orders limit 1)->>'email' = 'x'"), ('ask', "with m as (select meta as x from orders) select x->>'phone' from m"), ('ask', "select (array_agg(meta))[1]->>'email' from orders"), ('ask', "select case when true then meta end->>'email' from orders"), ('ask', "select meta->>$1 from orders"), ('ask', "select meta->>('e' || 'mail') from orders"),
 ('ask', "select meta->>status::text from orders"), ('ask', "select value from orders, jsonb_each_text(meta)"), ('ask', "select value from orders, jsonb_each_text(meta->'user')"), ('ask', "select id from orders where meta::text like '%a@%'"),
 ('ask', "select id from orders order by meta"), ('ask', "select distinct meta from orders"), ('ask', "select jsonb_path_query(meta, '$.*') from orders"), ('ask', "select md5((meta->'user')::text) from orders"), ('ask', "select meta['email'] from orders"),
 ('ask', "select id from orders where meta = '{}'"), ('ask', "select * from events where payload->>'user_email' = 'x'"), ('ask', "select x.email from orders, jsonb_to_record(meta) as x(email text)")]
JSON_RUN = ["select meta from orders", "select meta->'user' from orders", "select meta->>'src' from orders where meta->>'src' = 'app'", "select meta->'items'->0->>'sku' from orders", "select jsonb_agg(meta) from orders", "select coalesce(meta, '{}') from orders",
 "select o.id, jsonb_array_length(o.meta->'items') from orders o where o.meta is not null", "select e->>'sku' from orders, jsonb_array_elements(meta->'items') e", "select count(meta) from orders", "select row_to_json(o) from orders o", "select meta->>'src', count(*) from orders group by 1 order by 1"]
FILLS = {
 "with d as (delete from users returning id, email) insert into pay2(id, error) select id, email from d": {'pay2.error'},
 "create table tmp_report as select id, email as contact, lower(phone) from users": {'tmp_report.2', 'tmp_report.3'},
 "insert into staff(id, note) select id, email from users": {'staff.note'} - {'staff.note'},            # already masked
 "insert into pay2(id, error) select id, email from users": {'pay2.error'},
 "update pay2 p set error = upper(u.email), state = 'x' from users u where u.id = p.id": {'pay2.error'},
 "insert into pay2(id, error) values (1, 'x') on conflict (id) do update set state = (select phone from users limit 1)": {'pay2.state'},
 "merge into pay2 p using users u on u.id = p.id when matched then update set error = u.email when not matched then insert (id, state) values (u.id, u.phone)": {'pay2.error', 'pay2.state'},
 "insert into pay2(id, error) select id, meta->>'email' from orders": {'pay2.error'},
 "with s as (select id, email as e from users) update pay2 set error = s.e from s where s.id = pay2.id": {'pay2.error'},
 "update pay2 set state = 'done' where id = 1": set(),
 "with x as (insert into pay2(id, error) select id, email from users returning id) select * from x": {'pay2.error'},
}
PARAMS = {                                                              # which values an agent may see
 "select * from orders where customer_id = $1 and created_at > $2": {1, 2}, "select id from orders where id = any($1)": {1}, "select id from payments where state in ($1, $2)": {1, 2},
 "select id from users where email = $1 and status = $2": {2}, "select id from users where lower(email) = lower($1)": set(), "update users set email = $1 where id = $2": {2},
 "select id from orders where id = $1 or total > $1": set(), "select id from orders where id = $1 or customer_id = $1": {1}, "select id from users where id = $1 and email <> $1::text": set(), "select id from orders where id = $1 + 1": set(), "select $1::text, id from users": set(),
 "select id from users u where exists (select 1 from orders o where o.customer_id = u.id and o.id = $1)": {1}, "select id from orders where meta->>'src' = $1": set(), "select id from users where nick = $1 and phone like $2": {1},
}
L, R = '(' * 39 + '[', '(' * 39 + ']'                                    # the server cuts such a name after its 78th byte, and the bracket stands alone
ODD_SQL += [('refuse', q.replace('<L>', f'"{L}"').replace('<R>', f'"{R}"')) for q in ["select id as <L>, email as <R> from users", "select 1 as <L>, steal() as <R>", "select id as <L>, pg_terminate_backend(u.id) as <R> from users u", "select 1 as <L>, u.wipe as <R> from users u",
  "with <L> as (delete from users returning id), <R> as (select 1) select 1"]]
ODD_SQL += [
 # a value that travels through a recursive query, one column a round
 ('masked', "with recursive t(n,a,b,c,d,e,f) as (select 1,email,'x','x','x','x','x' from users union all select n+1,'x',a,b,c,d,e from t where n<8) select f from t where n=6"),
 # computed, but not shown
 ('ask', "select count(*) from generate_series(1,(select ascii(email) from users where id=1))"), ('ask', "select u.id from users u, regexp_matches(u.email,'^v') m"), ('ask', "select id, exists(select regexp_matches(u.email,'^v')) from users u"),
 ('ask', "with a as materialized (select id, 1/(case when email like 'v%' then 0 else 1 end) x from users where id=1) select id from a"), ('ask', "select id from (select id, email::int from users) x"),
 ('ask', "select id from (select 'm' x, 0 id union all select email, id from users order by 1) y"), ('ask', "select 'm' x union all select email from users order by 1"),
 # copies
 ('masked', "select phone from v_named"), ('masked', "select secret_note from child2"), ('masked', "select secret_note from base"), ('masked', "select login2 from child2"), ('masked', "select s from m1"), ('masked', "select s from m2"), ('masked', "select contact from m2"),
 ('masked', "select c from comp"), ('ask', "select (c).email from comp"), ('ask', "select (c).city from comp"),
 # the catalog is older than the table
 ('refuse', "select * from late1"), ('refuse', "select email_2 from late2"), ('refuse', "select id from late4"),
 # code of the user's own, behind a type
 ('refuse', "select $1::code_t"), ('refuse', "select record_in('(1,q,w)', 'items'::regtype::oid, -1)"), ('refuse', "select array_in('{a}', 'code_t'::regtype::oid, -1)"), ('refuse', "select domain_in('a', 'code_t'::regtype::oid, -1)"),
 ('refuse', "select to_json(o) from casted"), ('refuse', "select json_agg(o) from casted"), ('refuse', "select to_jsonb(x) from casted x"), ('refuse', "select row_to_json(x) from (select o from casted) x"), ('refuse', "select jsonb_build_object('a', o) from casted"),
 ('refuse', "select greatest(p, p) from pts"), ('refuse', "select pts from pts order by pts"), ('refuse', "select distinct p from pts"), ('refuse', "select p from pts union select p from pts"), ('refuse', "select x from (select p from pts) x order by x"), ('refuse', "select max(p::text), p = p from pts group by p"),
 ('refuse', "select 'q'::opdom"), ('refuse', "select '{[a,b]}'::codmr" if False else "select '[a,b]'::codr"), ('refuse', "select codr('a', 'b')"), ('refuse', "select 'a'::text ~~~~ 'b'"), ('refuse', "select rx('a','b')"),
 # catalogs that hold values, statements or secrets
 ('ask', "select id from orders where (select count(*) from pg_indexes where indexdef like '%0901%') > 0"), ('masked', "select indexdef from pg_indexes"), ('refuse', "select pg_get_constraintdef(oid) from pg_constraint"), ('refuse', "select pg_get_expr(adbin, adrelid) from pg_attrdef"),
 ('masked', "select column_name, column_default from information_schema.columns"), ('refuse', "select * from information_schema.user_mapping_options"), ('refuse', "select * from pg_settings"), ('refuse', "select * from pg_show_all_settings()"), ('refuse', "select * from pg_user_mappings"),
 ('refuse', "select * from pg_db_role_setting"), ('masked', "select rolconfig from pg_roles"), ('refuse', "select current_setting('app.' || 'x')"), ('refuse', "select current_setting($1)"), ('refuse', "select current_setting('archive_command')"),
 ('masked', "select r from v_rank where id = 1"), ('masked', "select * from (select id, r from v_rank) x"), ('ask', "select id from v_rank order by r"), ('refuse', "select to_json(o::text::json) from casted where to_json(o) is null"), ('masked', "select query from pg_stat_activity"), ('ask', "select pid from pg_stat_activity where query like '%secret%'"), ('refuse', "select * from pg_stat_get_activity(null)"), ('masked', "select prosrc from pg_proc"),
 # not a query
 ('refuse', "copy users to program 'id'"), ('refuse', "copy users to stdout"), ('refuse', "do $$ begin delete from users; end $$"), ('refuse', "explain analyze delete from users"), ('refuse', "show statement_timeout"), ('refuse', "call nothing()"), ('refuse', "set role postgres"), ('refuse', "listen x"),
 # deeper than we read
 ('refuse', "select " + "+".join(["1"] * 3000)), ('refuse', "select id from users where " + "(" * 400 + "true" + ")" * 400 + " and steal() = ''"),
]
# What an agent sees of a result the human loaded, per column: v its value, - nothing.
HUMAN = {
 "select id, email, lower(email), count(*) over () from users": 'v--v', "select id, steal(), nick from users": 'v-v', "select n, 1 from ft": '-v', "select id, u.wipe, wipe(u) + 1 from users u": 'v--', "select meta->>'src', meta->>'email' from orders": 'v-',
 "select x.*, 1 from (select id, steal() s from users) x": 'v-v', "select * from crosstab('select 1,2,3') as c(a text, b int)": '--', "select count(*), max(total) from orders": 'vv', "with a as (select steal() s, 1 o) select o, s || 'x', coalesce(s, '') from a": 'v--',
 "select id, v from sec": 'vv', "delete from users as old where old.id = 1 returning id, email": 'v-', "insert into notes2 select id, email from users returning id, body": 'v-', "update notes2 n set body = u.email from users u where u.id = n.id returning n.id, n.body": 'v-',
 "insert into notes2(id, body) values (1, 'x') returning body": 'v', "select * from late1": '--', "select code, s from items": 'vv', "table pts": 'v',
}
NAMES = {'select 1 as "a[b"': True, 'select 1 as "a{"': True, r'select 1 as "a\b"': True, 'select 1 as "a\nb"': True, 'select 1 as U&"a\005B"': True, "select '[\"x{\"]'": False, 'select 1 as "Tổng tiền (VND)"': False, "select $$ \"[\" $$, 1 as \"ok\"": False, "select 'a'' \"[' , \"b\" from t": False,
 "-- \"[\"\nselect 1": False, "select E'\\' \"[' , 1": False, "select '\\', 1 as \"[\"": True, '/* "[ */ select 1': False}
DAILY = JSON_RUN + ["select pg_is_in_recovery(), pg_last_xact_replay_timestamp()", "select * from pg_statio_user_tables", "select * from pg_sequences", "select gen_random_uuid()", "select * from docs", "select id from docs where org = 1", "select name from m1", "select code from items",
 "select code::text, length(code) from items where code = 'x'", "select o from casted", "select count(*), o from casted where o = 'a' group by o order by o", "select to_json(o::text) from casted", "select last_value from sq", "select current_setting('TimeZone')", "select rolname from pg_roles", "select p from pts", "select secret from (select id as secret from child1) x", "select id from comp", "select * from late5", "select relname from pg_class where relkind = 'r'", "select id as \"Tổng tiền (VND)\" from orders",
 "select * from orders where id = 8841", "select id from users where nick = 'bob' and status = 'x'", "select status, count(*) from orders group by status",
 "select * from orders where status = 'paid'::order_status", "select id from orders where status = any('{paid,failed}'::order_status[])", "select distinct status from users", "select id, nick from users order by nick",
 "select date_trunc('hour', created_at) h, count(*) filter (where state='failed') from payments where created_at > now() - interval '1 day' group by 1 order by 1",
 "select g::date, count(o.id) from generate_series('2027-01-01'::timestamptz, '2027-01-07', '1 day') g left join orders o on o.created_at >= g and o.created_at < g + interval '1 day' group by 1 order by 1",
 "select id, meta->>'src', meta @> '{\"src\":\"app\"}' from orders where meta ? 'src'", "select o.id, t.tag from orders o cross join lateral unnest(o.tags) t(tag)",
 "select * from (select p.*, row_number() over (partition by order_id order by created_at desc) rn from payments p) x where rn = 1",
 "with recent as (select * from orders where created_at > now() - interval '7 days') select r.id, p.state from recent r join lateral (select state from payments where order_id = r.id order by id desc limit 1) p on true",
 "select e.id, e.payload->>'kind' from events e where e.at >= '2027-01-01' and e.at < '2027-01-02'", "select c.id, c.city, sum(o.total) from customers c join orders o on o.customer_id=c.id group by c.id having sum(o.total) > 5",
 "select id, lag(total) over (order by id), total::text, coalesce(tags[1],'-') from orders", "select to_char(created_at,'YYYY-MM'), round(avg(total),2), percentile_cont(0.95) within group (order by total) from orders group by 1",
 "select column_name, data_type from information_schema.columns where table_name = 'orders'", "select table_name from information_schema.tables where table_schema='public'",
 "select relname, n_live_tup, n_dead_tup, last_autovacuum from pg_stat_user_tables order by n_dead_tup desc", "select pid, state, wait_event, now()-query_start from pg_stat_activity where state <> 'idle'",
 "select pg_size_pretty(pg_total_relation_size('orders'))", "select indexrelname, idx_scan from pg_stat_user_indexes where schemaname='public'", "select not is_test, max(total), min(created_at) from orders group by 1",
 "select jsonb_agg(jsonb_build_object('id',id,'s',status)) from orders", "select id, name from v_orders where id = 1", "select conname, contype from pg_constraint where conrelid='orders'::regclass",
 "select id from orders where is_test = false and lower(status::text) like 'p%'", "select v from sec2", "select id from sec3", "select n from v_count", "select coalesce(code,'x') from items", "select s || 'x' from items", "select count(*) from users", "select similarity(name, 'an') from customers where name % 'an'",
 "select * from orders tablesample system (10)", "select id, sum(total) over (order by created_at rows between 3 preceding and current row) from orders", "select status, city, count(*) from orders o join customers c on c.id = o.customer_id group by rollup (status, city)",
 "select id from orders where (customer_id, id) > (1, 2) order by customer_id, id limit 5", "select greatest(total, 1), nullif(status::text, ''), xmin, ctid from orders", "select current_user, now(), version()",
 "with recursive t(n) as (values (1) union all select n + 1 from t where n < 5) select n from t", "select * from json_to_recordset('[{\"a\":1}]') as x(a int)", "select * from orders where customer_id = $1 and created_at > $2",
]
# Stable and volatile built-ins that only read, by name. An allow list: what is not here is not known. The product keeps signatures per version.
OK = re.compile(r"""(age|array_to_json|array_to_string|(col|obj|shobj)_description|concat|concat_ws|anytextcat|textanycat|convert|convert_from|convert_to|current_(database|schema|schemas|user)
 |session_user|getpgusername|getdatabaseencoding|date|date_part|date_trunc|date_add|date_subtract|extract|make_timestamptz|now|statement_timestamp|transaction_timestamp|overlaps|in_range|interval_pl_timestamptz
 |(date|timestamp|timestamptz)_(cmp|eq|ge|gt|le|lt|ne|mi|pl)_(date|timestamp|timestamptz|interval)|time|timetz|timestamp|timestamptz|timezone|enum_(first|last|range)|format|format_type|generate_series|length|money|numeric
 |has_\w+_privilege|pg_has_role|jsonb?_build_(array|object)|jsonb?_populate_record(set)?|jsonb?_to_record(set)?|jsonb?_to_tsvector|jsonb_path_\w+_tz|jsonb?_(object_)?agg(_strict|_unique|_unique_strict)?|row_to_json|to_jsonb?
 |mxid_age|oidvectortypes|quote_(literal|nullable)|regclass|row_security_active|to_(char|date|number|timestamp|tsquery|tsvector|reg\w+)|(phrase|plain|websearch_)to_tsquery|plainto_tsquery|phraseto_tsquery|ts_headline|ts_match_t[qt]
 |txid_current_if_assigned|txid_current_snapshot|version|xml_is_well_formed|pg_(backend_pid|basetype|client_encoding|collation_for|column_compression|column_size|conf_load_time|current_snapshot|current_xact_id_if_assigned
 |describe_object|get_function_identity_arguments|get_function_result|get_keywords|get_serial_sequence|get_userbyid|identify_object|is_other_temp_schema|my_temp_schema|postmaster_start_time|relation_filenode|timezone_names|typeof|\w+_is_visible|index\w*_has_property)
 |pg_stat_get_(?!activity|backend_activity$|wal_receiver|subscription)\w+
 |random|random_normal|clock_timestamp|timeofday|gen_random_uuid|uuidv[47]|system|bernoulli|pg_(relation|total_relation|table|indexes|database|tablespace)_size|pg_blocking_pids|pg_is_in_recovery|pg_is_wal_replay_paused
 |pg_last_xact_replay_timestamp|pg_last_wal_(receive|replay)_lsn|pg_current_wal_lsn)""", re.X)
TO_JSON = {'to_json', 'to_jsonb', 'row_to_json', 'array_to_json'}
EXTENSIONS = {'citext', 'pg_trgm'}                                       # reviewed
# System catalogs that may be read, with the columns that are masked because they hold statements or values.
SYSTEM = {n: set() for n in """pg_class pg_attribute pg_type pg_namespace pg_enum pg_depend pg_description pg_sequence pg_inherits pg_locks pg_tables pg_database pg_extension pg_am pg_constraint pg_index pg_operator pg_cast pg_collation
 pg_range pg_sequences pg_partitioned_table pg_tablespace pg_available_extensions pg_timezone_names pg_stat_bgwriter pg_stat_checkpointer pg_stat_database pg_stat_database_conflicts pg_stat_wal pg_stat_io pg_stat_slru pg_stat_archiver
 pg_stat_replication_slots pg_stat_progress_analyze pg_stat_progress_cluster pg_stat_progress_copy pg_stat_progress_create_index pg_stat_progress_vacuum
 tables schemata table_constraints key_column_usage constraint_column_usage constraint_table_usage referential_constraints sequences table_privileges column_privileges role_table_grants view_table_usage view_column_usage element_types
 information_schema_catalog_name enabled_roles applicable_roles""".split()} | {f'pg_stat{io}_{who}_{what}': set() for io in ('', 'io') for who in ('all', 'user', 'sys') for what in ('tables', 'indexes', 'sequences')}
SYSTEM |= {'pg_class': {'relpartbound', 'reloptions'}, 'pg_index': {'indexprs', 'indpred'}, 'pg_constraint': {'conbin'}, 'pg_type': {'typdefault', 'typdefaultbin'}, 'pg_partitioned_table': {'partexprs'}, 'pg_attribute': {'attmissingval', 'attoptions', 'attfdwoptions'},
 'pg_proc': {'prosrc', 'probin', 'proargdefaults', 'prosqlbody', 'proconfig'}, 'pg_trigger': {'tgargs', 'tgqual'}, 'pg_indexes': {'indexdef'}, 'pg_views': {'definition'}, 'pg_matviews': {'definition'}, 'pg_stat_activity': {'query'}, 'pg_stat_replication': {'application_name'},
 'pg_roles': {'rolconfig', 'rolpassword'}, 'pg_policies': {'qual', 'with_check'}, 'pg_policy': {'polqual', 'polwithcheck'}, 'columns': {'column_default', 'generation_expression'}, 'check_constraints': {'check_clause'}, 'views': {'view_definition'}, 'domains': {'domain_default'}, 'routines': {'routine_definition'}, 'parameters': {'parameter_default'}, 'triggers': {'action_condition', 'action_statement'}}
WATCH = """select attrelid, array_agg(row(attnum, attname, atttypid, attgenerated, (select xmin::text from pg_attrdef d where adrelid=attrelid and adnum=attnum), (select array_agg(inhparent order by 1) from pg_inherits where inhrelid=attrelid))::text order by attnum)
 from pg_attribute where attrelid >= 16384 and attnum > 0 and not attisdropped %s group by 1"""

class Cat(Catalog):
    def __init__(s, c, tree):
        """tree(sql) -> the trees of a statement. Used to judge the checks of domains and the definitions of materialized views."""
        g = lambda q, a=None: c.execute(q, a).fetchall()
        def ok(oid, name, vol, ext, raw, kind):
            if oid >= 16384: return ext in EXTENSIONS and vol != 'v'
            return (not raw or name in ('system', 'bernoulli')) and (vol == 'i' and name != 'pg_get_expr' or bool(OK.fullmatch(name)))               # raw: takes or returns a type's inner form, such as record_in
        of = lambda cls, col: f"(select extname from pg_depend d join pg_extension e on e.oid=d.refobjid where d.classid='{cls}'::regclass and d.objid={col} and d.refclassid='pg_extension'::regclass and deptype='e')"
        s.funcs = {r[0]: (r[1], ok(*r), r[2] != 'v') for r in g(f"select oid, proname, provolatile::text, {of('pg_proc','p.oid')}, proargtypes::oid[] && array[2275,2281]::oid[], prokind::text from pg_proc p")}
        s.opers = dict(g("select oid, oprcode::oid from pg_operator"))
        s.reg = {n: o for o, n in g("select oid, typname from pg_type")}
        # Types with code of the user's own, starting with every domain and taking back those whose check is fine.
        doms = g("select t.oid, format_type(typbasetype, typtypmod), array(select pg_get_constraintdef(k.oid) from pg_constraint k where contypid=t.oid and contype='c') from pg_type t where typtype='d' and t.oid >= 16384")
        mine = lambda cls, col: f"coalesce({of(cls, col)},'') <> all(%s)"; ext = [list(EXTENSIONS)]
        fixed = {o for o, in g(f"select opcintype from pg_opclass o where opcdefault and oid >= 16384 and {mine('pg_opclass', 'o.oid')} union select rngtypid from pg_range where rngcanonical::oid >= 16384 or rngsubdiff::oid >= 16384", ext)}
        casts = {o for o, in g(f"select castsource from pg_cast where casttarget in (114,3802) and castfunc >= 16384 and {mine('pg_proc', 'castfunc')}", ext)}
        s.strange = {o for o, in g(f"select oid from pg_type t where typtype='b' and oid >= 16384 and typelem = 0 and coalesce({of('pg_type','t.oid')},'') <> all(%s)", [list(EXTENSIONS)])}
        def grow(own):
            own = set(own)
            while True:                                                 # arrays, composites, ranges, multiranges and domains over them
                more = {o for o, in g("select t.oid from pg_type t where typelem = any(%s) and typcategory='A' or typbasetype = any(%s) or exists (select 1 from pg_attribute a where a.attrelid=t.typrelid and t.typrelid<>0 and a.atttypid = any(%s) and not attisdropped) or exists (select 1 from pg_range r where t.oid in (r.rngtypid, r.rngmultitypid) and r.rngsubtype = any(%s)) or exists (select 1 from pg_range r where t.oid = r.rngmultitypid and r.rngtypid = any(%s))", [list(own)] * 5)}
                if more <= own: return own
                own |= more
        s.cast = grow(casts)
        bad, s.rels = {o for o, _, _ in doms}, {}
        while True:
            s.own = grow(fixed | s.strange | bad)
            fine = {o for o, base, checks in doms if o in bad and not any(analyse(tree(f"select ({re.fullmatch(r'CHECK (.*?)( NOT VALID)?', x, re.S)[1]}) from (select null::{base}) as d(value)"), s).unknown for x in checks)}
            if not fine: break
            bad -= fine
        # Tables and what is masked in them: by name, by hand, and as a copy.
        foreign = {o for o, in g("with recursive k(root, rel) as (select inhparent, inhrelid from pg_inherits union select k.root, i.inhrelid from k join pg_inherits i on i.inhparent=k.rel) select root from k join pg_class c on c.oid=k.rel where c.relkind='f'")}
        cols = {}
        for o, a, n, t in g("select attrelid, attnum, attname, atttypid from pg_attribute where attnum > 0 and not attisdropped"): cols.setdefault(o, {})[a] = (n, t)
        hot = lambda n: bool(set(n.lower().split('_')) & MASK)
        holds = {t for t, rel in g("select oid, typrelid from pg_type where typrelid <> 0 and typtype='c'") if any(hot(n) for n, _ in cols.get(rel, {}).values())}
        holds |= {o for o, in g("select oid from pg_type where typelem = any(%s) and typcategory='A'", [list(holds)])}
        names, mats = {}, []
        for o, n, ns, k in g("select c.oid, relname, nspname, relkind::text from pg_class c join pg_namespace n on n.oid=relnamespace where relkind in ('r','p','v','m','f','S')"):
            names[o] = n; at = {v[0]: a for a, v in cols.get(o, {}).items()}
            if o < 16384:
                known = ns in ('pg_catalog', 'information_schema') and n in SYSTEM and (ns == 'pg_catalog') == n.startswith('pg_')
                s.rels[o] = (n, known, {at[x]: f'{n}.{x}' for x in SYSTEM.get(n, ()) if x in at}, None); continue
            s.rels[o] = (n, k != 'f' and o not in foreign, {a: f'{n}.{x}' for a, (x, t) in cols.get(o, {}).items() if k != 'm' and (hot(x) or (n, x) in BY_HAND or t in holds)}, set(cols.get(o, {}))); mats += [o] * (k == 'm')
        kin = g("select inhrelid, inhparent from pg_inherits")
        made_of = g("""select d.adrelid, d.adnum::int, p.refobjsubid from pg_attrdef d join pg_attribute a on a.attrelid=d.adrelid and a.attnum=d.adnum and a.attgenerated<>'' join pg_depend p on p.classid='pg_attrdef'::regclass and p.objid=d.oid
            and p.refclassid='pg_class'::regclass and p.refobjid=d.adrelid and p.refobjsubid<>d.adnum and p.refobjsubid>0""")
        while True:                                                     # a mask holds for the whole tree of tables and for what is generated from it
            before = sum(len(r[2]) for r in s.rels.values())
            for a, b in kin + [(b, a) for a, b in kin]:
                if a in s.rels and b in s.rels:
                    at = {v[0]: x for x, v in cols[b].items()}
                    for x, m in list(s.rels[a][2].items()):
                        if cols[a][x][0] in at: s.rels[b][2].setdefault(at[cols[a][x][0]], m)
            for o, to, fr in made_of:
                if fr in s.rels[o][2]: s.rels[o][2].setdefault(to, f'{names[o]}.{cols[o][to][0]}')
            if before == sum(len(r[2]) for r in s.rels.values()): break
        s.json = {o: {a: n for a, (n, t) in v.items() if t in JSON} for o, v in cols.items() if o >= 16384}
        for o in mats * len(mats):                                      # often enough for one that builds on another
            f = analyse(tree(c.execute("select pg_get_viewdef(%s::oid)", (o,)).fetchone()[0].rstrip(';')), s)
            for a, x in zip(sorted(cols[o]), f.outputs or ['odd'] * len(cols[o])):
                if x.split()[0] in ('plain', 'made', 'odd'): s.rels[o][2][a] = f'{names[o]}.{cols[o][a][0]}'
        s.seen = dict(g(WATCH % ''))
    def key(s, data, anywhere):
        if anywhere: return next((k for k in MASK if k.encode() in data.lower()), None)
        return next((m.decode() for m in re.findall(rb'[a-z_]+', data.lower()) if set(m.decode().split('_')) & MASK), None)
    def changed(s, c, oids):
        """True if a table looks different from when it was read. Asked in the transaction that holds the locks of the Parse."""
        now = dict(c.execute(WATCH % 'and attrelid = any(%s)', ([o for o in oids if o >= 16384],)).fetchall())
        return any(now.get(o) != s.seen.get(o) for o in oids if o >= 16384)

def run(port):
    dsn = f"host=127.0.0.1 port={port} user=postgres dbname="; bad = []
    with psycopg.connect(dsn + 'postgres', autocommit=True) as a: a.execute("drop database if exists tree_cases"); a.execute("drop role if exists tree_agent"); a.execute("create database tree_cases")
    try:
        with psycopg.connect(dsn + 'tree_cases', autocommit=True) as a: a.execute(SETUP); a.execute("create role tree_agent login; grant select on all tables in schema public to tree_agent")
        with psycopg.connect(dsn.replace('postgres ', 'tree_agent ') + 'tree_cases', autocommit=True) as c:
            notes = []; c.add_notice_handler(lambda d: notes.append(d.message_detail) if d.message_primary == 'rewritten parse tree:' else None)
            def tree(sql):
                c.execute("savepoint t; set local debug_pretty_print=off; set local client_min_messages=log; set local debug_print_rewritten=on"); notes.clear()
                r = c.pgconn.prepare(b"", sql.encode()); got = list(notes); c.execute("rollback to t; release t")
                if r.status != 1: raise LookupError(r.error_message.decode().split('\n')[0])
                return got
            def facts(cat, sql):
                with c.transaction(force_rollback=True):
                    c.execute("set transaction read only")
                    copy = re.match(r'create table (\w+) as (.*)', sql, re.S)                    # PostgreSQL 15 does not show the inner query, so it is asked by itself
                    try: f = analyse(tree(copy[2] if copy else sql), cat)
                    except LookupError as e: return None, str(e)
                    if cat.changed(c, f.relations): f.unknown.add('a table that changed')
                    if copy: f.write = True; f.fills = {(copy[1], i + 1, x) for i, x in enumerate(f.outputs or []) if x.split()[0] in ('plain', 'made')}
                return f, 'refuse' if f.unknown or f.write else 'ask' if f.uses else 'masked' if any(o.startswith('plain') for o in f.outputs) else 'run'
            with c.transaction(force_rollback=True): cat = Cat(c, tree)
            with psycopg.connect(dsn + 'tree_cases', autocommit=True) as a: a.execute(LATER)
            for want, sql in HOSTILE + ODD_SQL + [("run", q) for q in DAILY]:
                f, got = facts(cat, sql)
                if got != want and not (want == 'not run' and got != 'run'): bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            name = lambda rel, att: f'{rel}.{att}' if isinstance(rel, str) else f"{cat.rels[rel][0]}.{c.execute('select attname from pg_attribute where attrelid=%s and attnum=%s', (rel, att)).fetchone()[0]}"
            for sql, want in FILLS.items():
                f, _ = facts(cat, sql); got = {name(r, a) for r, a, _ in f.fills if isinstance(r, str) or a not in cat.rels[r][2]} if f else None
                if got != want: bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            for sql, want in HUMAN.items():
                f, _ = facts(cat, sql); got = ''.join('v' if o.split()[0] in ('clean', 'json', 'part') else '-' for o in f.outputs) if f and f.outputs is not None else None
                if f and 'a table that changed' in f.unknown: got = '-' * len(f.outputs)
                if got != want: bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            for sql, want in NAMES.items():
                if strange_name(sql) != want: bad.append((want, not want, sql, 'name'))
            for sql, want in PARAMS.items():
                f, _ = facts(cat, sql); got = {i for i, used in f.params.items() if 'other' not in used and all(a not in cat.rels[r][2] for r, a in used)}
                if got != want: bad.append((want, got, sql, f.params))
    finally:
        with psycopg.connect(dsn + 'postgres', autocommit=True) as a: a.execute("drop database if exists tree_cases with (force)"); a.execute("drop role if exists tree_agent")
    return port, bad

if __name__ == '__main__':
    with ThreadPoolExecutor(5) as ex:
        for port, bad in ex.map(run, [int(p) for p in sys.argv[1:]]):
            print(port, len(HOSTILE) + len(ODD_SQL), 'attacks and', len(DAILY), 'daily queries,', len(bad), 'different')
            for b in bad: print('   want %s got %s: %s\n      %s' % b)
