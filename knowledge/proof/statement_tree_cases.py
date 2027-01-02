"""Runs the cases on real servers: python statement_tree_cases.py 5515 5516 ... (superuser postgres, database created and dropped).

The statements and the expected answers are in cases.json, which the tests of `connector-postgres` read too.
"""
import json, re, sys, psycopg
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from statement_tree import JSON, LABELS, SIMPLE, ROLES, Catalog, analyse, parse, strange_name, view_of
from statement_tree_attached import attached

CASES = json.loads(Path(__file__).with_name('cases.json').read_text('utf-8'))
def statements(groups):
    """[(expected, statement)]. A group has its statements written out, or every one of its names in every one of its shapes."""
    for g in groups:
        yield from map(tuple, g.get('cases', ()))
        yield from ((want, shape.replace('{n}', '"' + name.replace('"', '""') + '"')) for name in g.get('names', ()) for want, shape in g['shapes'])
by_statement = lambda key: {sql: want for want, sql in CASES[key]}
SETUP, DAILY, HOSTILE = '\n'.join(CASES['setup']), CASES['daily'], list(statements(CASES['hostile']))
MASK, BY_HAND = set(CASES['masked']['names']), set(map(tuple, CASES['masked']['by_hand']))
NEWER = {int(v): list(map(tuple, more)) for v, more in CASES['newer'].items()}        # syntax that only newer servers know, by their first version
FILLS = {sql: set(want) for sql, want in by_statement('fills').items()}               # which columns a write fills from a masked one, apart from those that are masked already
USES = {sql: set(want) for sql, want in by_statement('uses').items()}                 # which masked columns a write uses for more than copying them
PARAMS = {sql: set(want) for sql, want in by_statement('params').items()}             # which values an agent may see
GIVEN = [(want, sql, values) for want, sql, values in CASES['given']]                 # the same statement, and the values of its parameters as far as somebody has told us
HUMAN = by_statement('human')                                                         # what an agent sees of a result the human loaded, per column: v its value, - nothing
NAMES = by_statement('names')                                                         # whether the second wall stops a name
TEMPORARY = CASES['temporary']                                                        # tables of the session itself. Whoever sends a statement can have filled them
LATER = CASES['later']                                                                # what an administrator brings along one day, and the answers from then on
CHANGES = by_statement('changes')                                                     # what happens after the catalog was read, and whether it must be noticed
# Stable and volatile built-ins that only read, by name. An allow list: what is not here is not known. The product keeps signatures per version.
OK = re.compile(r"""(age|array_to_json|array_to_string|(col|obj|shobj)_description|concat|concat_ws|anytextcat|textanycat|current_(database|schema|schemas|user)
 |session_user|getpgusername|getdatabaseencoding|date|date_part|date_trunc|date_add|date_subtract|extract|make_timestamptz|now|statement_timestamp|transaction_timestamp|overlaps|in_range|interval_pl_timestamptz
 |(date|timestamp|timestamptz)_(cmp|eq|ge|gt|le|lt|ne|mi|pl)_(date|timestamp|timestamptz|interval)|time|timetz|timestamp|timestamptz|timezone|enum_(first|last|range)|format|format_type|generate_series|length|money|numeric
 |has_\w+_privilege|pg_has_role|jsonb?_build_(array|object)|jsonb?_populate_record(set)?|jsonb?_to_record(set)?|jsonb_path_\w+_tz|jsonb?_(object_)?agg(_strict|_unique|_unique_strict)?|row_to_json|to_jsonb?
 |mxid_age|oidvectortypes|quote_(literal|nullable)|regclass|row_security_active|to_(char|date|number|timestamp|reg\w+)
 |txid_current_if_assigned|txid_current_snapshot|version|xml_is_well_formed|pg_(backend_pid|basetype|client_encoding|collation_for|column_compression|column_size|conf_load_time|current_snapshot|current_xact_id_if_assigned
 |describe_object|get_function_identity_arguments|get_function_result|get_keywords|get_serial_sequence|get_userbyid|identify_object|is_other_temp_schema|my_temp_schema|postmaster_start_time|relation_filenode|timezone_names|typeof|\w+_is_visible)
 |pg_stat_get_(?!activity|backend_activity$|wal_receiver|subscription)\w+
 |random|random_normal|clock_timestamp|timeofday|gen_random_uuid|uuidv[47]|system|bernoulli|pg_(relation|total_relation|table|indexes|database|tablespace)_size|pg_blocking_pids|pg_is_in_recovery|pg_is_wal_replay_paused
 |pg_last_xact_replay_timestamp|pg_last_wal_(receive|replay)_lsn|pg_current_wal_lsn)""", re.X)
# An immutable function of the server itself is fine, unless an argument is the number of an object: then it can run what somebody has put there.
# `satisfies_hash_partition` calls the operator class of a partition key, and `pg_indexam_progress_phasename` an access method. These only look at the number.
BY_NUMBER = set('''oideq oidne oidlt oidle oidgt oidge oidlarger oidsmaller oidvectoreq oidvectorne oidvectorlt oidvectorle oidvectorgt oidvectorge btoidcmp btoidvectorcmp hashoid hashoidextended hashoidvector
 hashoidvectorextended int8 oid8 min max nameconcatoid'''.split())
# These run the parser and the dictionaries of a search configuration, of which each can be changed. They are fine as long as all the code for that is the server's own.
SEARCH = set('to_tsvector to_tsquery plainto_tsquery phraseto_tsquery websearch_to_tsquery ts_headline json_to_tsvector jsonb_to_tsvector ts_lexize ts_parse ts_token_type'.split())
TO_JSON = {'to_json', 'to_jsonb', 'row_to_json', 'array_to_json'}
# Reviewed functions of extensions, by the whole signature. Whoever owns the database can add a function of his own to an extension, but only a superuser
# can create one in C, or one that is part of the server.
EXTENSIONS = {'citext': """citext(bpchar) citext(bool) citext(inet) citext_cmp(citext,citext) citext_eq(citext,citext) citext_ge(citext,citext) citext_gt(citext,citext) citext_hash(citext) citext_hash_extended(citext,int8)
 citext_larger(citext,citext) citext_le(citext,citext) citext_lt(citext,citext) citext_ne(citext,citext) citext_pattern_cmp(citext,citext) citext_pattern_ge(citext,citext) citext_pattern_gt(citext,citext) citext_pattern_le(citext,citext)
 citext_pattern_lt(citext,citext) citext_smaller(citext,citext) max(citext) min(citext) texticlike(citext,citext) texticlike(citext,text) texticnlike(citext,citext) texticnlike(citext,text) texticregexeq(citext,citext) texticregexeq(citext,text)
 texticregexne(citext,citext) texticregexne(citext,text)""".split(),
 'pg_trgm': """show_limit() show_trgm(text) similarity(text,text) similarity_dist(text,text) similarity_op(text,text) strict_word_similarity(text,text) strict_word_similarity_commutator_op(text,text) strict_word_similarity_dist_commutator_op(text,text)
 strict_word_similarity_dist_op(text,text) strict_word_similarity_op(text,text) word_similarity(text,text) word_similarity_commutator_op(text,text) word_similarity_dist_commutator_op(text,text) word_similarity_dist_op(text,text)
 word_similarity_op(text,text)""".split()}
# System catalogs that may be read, with the columns that are masked because they hold statements or values.
SYSTEM = {n: set() for n in """pg_class pg_attribute pg_type pg_namespace pg_enum pg_depend pg_description pg_sequence pg_inherits pg_locks pg_tables pg_database pg_extension pg_am pg_constraint pg_index pg_operator pg_cast pg_collation
 pg_range pg_sequences pg_partitioned_table pg_tablespace pg_available_extensions pg_timezone_names pg_stat_bgwriter pg_stat_checkpointer pg_stat_database pg_stat_database_conflicts pg_stat_wal pg_stat_io pg_stat_slru pg_stat_archiver
 pg_stat_replication_slots pg_stat_progress_analyze pg_stat_progress_cluster pg_stat_progress_copy pg_stat_progress_create_index pg_stat_progress_vacuum
 tables schemata table_constraints key_column_usage constraint_column_usage constraint_table_usage referential_constraints sequences table_privileges column_privileges role_table_grants view_table_usage view_column_usage element_types
 information_schema_catalog_name enabled_roles applicable_roles""".split()} | {f'pg_stat{io}_{who}_{what}': set() for io in ('', 'io') for who in ('all', 'user', 'sys') for what in ('tables', 'indexes', 'sequences')}
SYSTEM |= {'pg_class': {'relpartbound', 'reloptions'}, 'pg_index': {'indexprs', 'indpred'}, 'pg_constraint': {'conbin'}, 'pg_type': {'typdefault', 'typdefaultbin'}, 'pg_partitioned_table': {'partexprs'}, 'pg_attribute': {'attmissingval', 'attoptions', 'attfdwoptions'},
 'pg_proc': {'prosrc', 'probin', 'proargdefaults', 'prosqlbody', 'proconfig'}, 'pg_trigger': {'tgargs', 'tgqual'}, 'pg_indexes': {'indexdef'}, 'pg_views': {'definition'}, 'pg_matviews': {'definition'}, 'pg_stat_activity': {'query'}, 'pg_stat_replication': {'application_name'},
 'pg_roles': {'rolconfig', 'rolpassword'}, 'pg_policies': {'qual', 'with_check'}, 'pg_policy': {'polqual', 'polwithcheck'}, 'columns': {'column_default', 'generation_expression'}, 'check_constraints': {'check_clause'}, 'views': {'view_definition'}, 'domains': {'domain_default'}, 'routines': {'routine_definition'}, 'parameters': {'parameter_default'}, 'triggers': {'action_condition', 'action_statement'}}
# Everything the lists below are made of, as one number. Asked again in the transaction that holds the locks of the Parse. 25 ms for 40,000 columns.
# A row has a new place after each change, also if the same transaction changed it before.
PRINT = """select coalesce(sum(h), 0)::text from (
 select hashtextextended(concat('a', attrelid, ' ', attnum, ' ', a.xmin, a.ctid), 0) h from pg_attribute a join pg_class c on c.oid=attrelid where attrelid >= 16384 and attnum > 0 and relkind in ('r','p','v','m','f','c') and relpersistence <> 't'
 union all select hashtextextended(concat('n', c.oid, ' ', relname, ' ', nspname, ' ', relpersistence), 0) from pg_class c join pg_namespace n on n.oid=relnamespace where c.oid >= 16384 and relkind in ('r','p','v','m','f','S') and relpersistence <> 't'
 union all select hashtextextended(concat('i', inhrelid, ' ', inhparent, ' ', xmin, ctid), 0) from pg_inherits where inhrelid >= 16384
 union all select hashtextextended(concat('t', oid, ' ', xmin, ctid), 0) from pg_type where oid >= 16384 and typtype in ('b','d','r','m') and typelem = 0
 union all select hashtextextended(concat('k', oid, ' ', xmin, ctid), 0) from pg_constraint where (contypid <> 0 or contype = 'c') and oid >= 16384
 union all select hashtextextended(concat('c', oid, ' ', xmin, ctid), 0) from pg_cast where oid >= 16384
 union all select hashtextextended(concat('o', oid, ' ', xmin, ctid), 0) from pg_opclass where oid >= 16384
 union all select hashtextextended(concat('f', oid, ' ', xmin, ctid), 0) from pg_proc where oid >= 16384
 union all select hashtextextended(concat('d', oid, ' ', xmin, ctid), 0) from pg_attrdef where oid >= 16384
 union all select hashtextextended(concat('w', oid, ' ', xmin, ctid), 0) from pg_rewrite where oid >= 16384
 union all select hashtextextended(concat('x', indexrelid, ' ', xmin, ctid), 0) from pg_index where indexrelid >= 16384 and (16384 <= any (indclass::oid[]) or indexprs is not null or indpred is not null)
 union all select hashtextextended(concat('b', oid, ' ', xmin, ctid), 0) from pg_statistic_ext where stxexprs is not null
 union all select hashtextextended(concat('e', oid, ' ', xmin, ctid), 0) from pg_enum where oid >= 16384 and enumlabel ~ '[[{\\\\]'
 union all select hashtextextended(concat('s', oid, ' ', xmin, ctid), 0) from pg_ts_template where oid >= 16384
 union all select hashtextextended(concat('q', oid, ' ', xmin, ctid), 0) from pg_ts_parser where oid >= 16384) x"""

class Cat(Catalog):
    def __init__(s, c, tree):
        """tree(sql) -> the trees of a statement. Used to judge the checks of domains and the definitions of materialized views."""
        g = lambda q, a=None: c.execute(q, a).fetchall(); s.print = g(PRINT)[0][0]                       # first, so that a change while we read is noticed later
        own_search = g("select exists (select from pg_ts_template where oid >= 16384) or exists (select from pg_ts_parser where oid >= 16384)")[0][0]
        def ok(oid, name, vol, ext, raw, kind, signature, compiled, leads):
            if oid >= 16384: return signature in EXTENSIONS.get(ext, ()) and (oid in own_parts if kind == 'a' else compiled)
            if raw: return name in ('system', 'bernoulli')                 # takes a type's inner form, such as record_in
            if vol == 'i' and name in SEARCH: return not own_search
            return not leads or name in BY_NUMBER if vol == 'i' else bool(OK.fullmatch(name))
        of = lambda cls, col: f"(select extname from pg_depend d join pg_extension e on e.oid=d.refobjid where d.classid='{cls}'::regclass and d.objid={col} and d.refclassid='pg_extension'::regclass and deptype='e')"
        found = g(f"""select oid, proname, provolatile::text, {of('pg_proc','p.oid')}, proargtypes::oid[] && array[2275,2281]::oid[], prokind::text, proname || '(' || array_to_string(array(select typname from unnest(proargtypes)
            with ordinality a(o, n) join pg_type t on t.oid = a.o order by n), ',') || ')', (select lanname from pg_language l where l.oid = prolang) in ('c', 'internal'),
            proargtypes::oid[] && array(select oid from pg_type where oid < 16384 and typname ~ '^(oid|oidvector|reg.*)$') from pg_proc p""")
        plain = {0} | {r[0] for r in found if r[0] >= 16384 and r[5] == 'f' and ok(*r)}
        own_parts = {o for o, parts in g("select aggfnoid::oid, array[aggtransfn, aggfinalfn, aggcombinefn, aggserialfn, aggdeserialfn, aggmtransfn, aggminvtransfn, aggmfinalfn]::oid[] from pg_aggregate where aggfnoid >= 16384") if set(parts) <= plain}        # an aggregate has no code of its own
        s.funcs = {r[0]: (r[1], ok(*r), r[2] != 'v') for r in found}
        s.opers = dict(g("select oid, oprcode::oid from pg_operator"))
        s.words, s.utf8 = tuple(MASK), g("select current_setting('server_encoding')")[0][0] == 'UTF8'
        s.domains = dict(g("select oid, typbasetype from pg_type where typbasetype <> 0")); s.simple = set(SIMPLE) | {o for o, in g("select oid from pg_type where typtype = 'e' and not exists (select from pg_enum where enumtypid = pg_type.oid and enumlabel ~ '[[{\\\\]')")}
        made_of = g("""select oid, typelem from pg_type where typcategory = 'A' and typelem <> 0 union all select oid, typbasetype from pg_type where typbasetype <> 0
            union all select rngtypid, rngsubtype from pg_range union all select rngmultitypid, rngtypid from pg_range""")
        while more := {o for o, part in made_of if part in s.simple} - s.simple: s.simple |= more
        # Types with code of the user's own, starting with every domain and taking back those whose check is fine.
        doms = g("select t.oid, format_type(typbasetype, typtypmod), array(select pg_get_constraintdef(k.oid) from pg_constraint k where contypid=t.oid and contype='c') from pg_type t where typtype='d' and t.oid >= 16384")
        mine = lambda cls, col: f"coalesce({of(cls, col)},'') <> all(%s)"; ext = [list(EXTENSIONS)]; known = [o for o, (_, fine, _) in s.funcs.items() if fine]
        fixed = {o for o, in g(f"select opcintype from pg_opclass o where opcdefault and opcmethod in (403, 405) and oid >= 16384 and {mine('pg_opclass', 'o.oid')} union select rngtypid from pg_range where rngcanonical::oid >= 16384 or rngsubdiff::oid >= 16384 or rngsubopc >= 16384 and {mine('pg_opclass', 'rngsubopc')}", ext * 2)}
        casts = {o for o, in g(f"select castsource from pg_cast where casttarget in (114,3802) and castfunc >= 16384 and castfunc::oid <> all(%s)", [known])}
        s.strange = {o for o, in g(f"select oid from pg_type t where typtype='b' and oid >= 16384 and not exists (select from pg_type of_it where of_it.typarray = t.oid) and {mine('pg_type', 't.oid')}", ext)}
        def grow(own):
            own = set(own)
            while True:                                                 # arrays, composites, ranges, multiranges and domains over them
                more = {o for o, in g("select t.oid from pg_type t where typelem = any(%s) and typcategory='A' or typbasetype = any(%s) or exists (select 1 from pg_attribute a where a.attrelid=t.typrelid and t.typrelid<>0 and a.atttypid = any(%s) and not attisdropped) or exists (select 1 from pg_range r where t.oid in (r.rngtypid, r.rngmultitypid) and r.rngsubtype = any(%s)) or exists (select 1 from pg_range r where t.oid = r.rngmultitypid and r.rngtypid = any(%s))", [list(own)] * 5)}
                if more <= own: return own
                own |= more
        s.cast = grow(casts); s.strange = grow(s.strange)           # showing an array or a row shows what is in it
        bad, s.rels = {o for o, _, _ in doms}, {}
        while True:
            s.own = grow(fixed | s.strange | bad)
            fine = {o for o, base, checks in doms if o in bad and not any(analyse(tree(f"select ({re.fullmatch(r'CHECK (.*?)( NOT VALID)?', x, re.S)[1]}) from (select null::{base}) as d(value)"), s).unknown for x in checks)}
            if not fine: break
            bad -= fine
        # Tables and what is masked in them: by name, by hand, and as a copy.
        foreign = {o for o, in g("with recursive k(root, rel) as (select inhparent, inhrelid from pg_inherits union select k.root, i.inhrelid from k join pg_inherits i on i.inhparent=k.rel) select root from k join pg_class c on c.oid=k.rel where c.relkind='f'")}
        s.attached = attached(g, {o for o, name, vol, _, _, _, _, _, leads in found if o < 16384 and vol == 'i' and (own_search if name in SEARCH else leads and name not in BY_NUMBER)})
        s.filled = {o for o, in g("with recursive k(root, rel) as (select oid, oid from pg_class where relkind in ('r','p') union select k.root, i.inhrelid from k join pg_inherits i on i.inhparent=k.rel) select root from k join pg_class c on c.oid=k.rel where c.relpersistence <> 'p' or c.relkind = 'f'")}
        cols = {}
        for o, a, n, t in g("select attrelid, attnum, attname, atttypid from pg_attribute where attnum > 0 and not attisdropped"): cols.setdefault(o, {})[a] = (n, t)
        hot = lambda n: bool(set(n.lower().split('_')) & MASK)
        kin = g("select inhrelid, inhparent from pg_inherits"); kin += [(b, a) for a, b in kin]
        tables = dict(g("select oid, relname from pg_class"))
        by_hand = {(o, n) for o, n in g("select attrelid, attname from pg_attribute where attnum > 0") if (tables.get(o), n) in BY_HAND}
        while more := {(b, n) for o, n in by_hand for a, b in kin if a == o} - by_hand: by_hand |= more                    # for the whole tree of tables
        holds = {t for t, rel in g("select oid, typrelid from pg_type where typrelid <> 0 and typtype='c'") if any(hot(n) or (rel, n) in by_hand for n, _ in cols.get(rel, {}).values())}
        holds, s.jsons = grow(holds), grow(JSON)                        # also inside domains, arrays and other composite types
        names, mats = {}, []
        for o, n, ns, k in g("select c.oid, relname, nspname, relkind::text from pg_class c join pg_namespace n on n.oid=relnamespace where relkind in ('r','p','v','m','f','S')"):
            names[o] = n; at = {v[0]: a for a, v in cols.get(o, {}).items()}
            if o < 16384:
                known = ns in ('pg_catalog', 'information_schema') and n in SYSTEM and (ns == 'pg_catalog') == n.startswith('pg_')
                s.rels[o] = (n, known, {at[x]: f'{n}.{x}' for x in SYSTEM.get(n, ()) if x in at}, None); continue
            s.rels[o] = (n, k != 'f' and o not in foreign, {a: f'{n}.{x}' for a, (x, t) in cols.get(o, {}).items() if hot(x) or (n, x) in BY_HAND or t in holds}, set(cols.get(o, {}))); mats += [o] * (k == 'm')
        s.json = {o: {a: (n, 'json') for a, (n, t) in v.items() if t in s.jsons} for o, v in cols.items() if o >= 16384}; s.generated, s.computed = {}, {}
        for o, to, fr in g("""select d.adrelid, d.adnum::int, p.refobjsubid from pg_attrdef d join pg_attribute a on a.attrelid=d.adrelid and a.attnum=d.adnum and a.attgenerated<>'' join pg_depend p on p.classid='pg_attrdef'::regclass and p.objid=d.oid
            and p.refclassid='pg_class'::regclass and p.refobjid=d.adrelid and p.refobjsubid<>d.adnum and p.refobjsubid>0"""): s.generated.setdefault(o, []).append((to, fr))
        # A column can have the row of a table as its type. What that holds, a query of the table says.
        rows = []
        for t, name in g("""select t.oid, c.oid::regclass::text from pg_type t join pg_class c on c.oid = t.typrelid and c.relkind <> 'c'
            where c.oid >= 16384 or exists (select from pg_attribute a where a.attrelid >= 16384 and a.atttypid in (t.oid, t.typarray))"""):
            try: rows.append((t, tree(f'select * from {name}')))
            except LookupError: rows.append((t, []))
        # Columns that the server computes: generated ones and those of materialized views. Their expressions are judged like a statement.
        made = [(o, sorted(cols[o]), c.execute("select pg_get_viewdef(%s::oid)", (o,)).fetchone()[0].rstrip(';')) for o in mats]
        made += [(o, list(at), f"select {sql} from only {rel}") for o, at, sql, rel in g("""select adrelid, array_agg(adnum::int order by adnum), string_agg('(' || pg_get_expr(adbin, adrelid) || ')', ', ' order by adnum), adrelid::regclass::text
            from pg_attrdef join pg_attribute on attrelid=adrelid and attnum=adnum where attgenerated <> '' group by adrelid""")]
        while True:                                                     # a mask holds for the whole tree of tables and for what is generated from it
            before = sum(len(r[2]) for r in s.rels.values()) + sum(map(len, s.json.values())) + sum(map(len, s.computed.values()))
            for a, b in kin:
                if a in s.rels and b in s.rels:
                    at = {v[0]: x for x, v in cols[b].items()}
                    for x, m in list(s.rels[a][2].items()):
                        if cols[a][x][0] in at: s.rels[b][2].setdefault(at[cols[a][x][0]], m)
            for o, at, sql in made:
                f = analyse(tree(sql), s); s.computed.setdefault(o, set()).update(at[i - 1] for i in f.guessed if i <= len(at))
                for a, x in zip(at, f.outputs or ['odd'] * len(at)):
                    kind = x.split()[0]; name = cols[o][a][0]
                    if kind in ('plain', 'made', 'odd'): s.rels[o][2].setdefault(a, f'{names[o]}.{name}')
                    elif kind == 'part': s.json[o][a] = (name, 'part')
            shown = {t: analyse(trees, s).outputs or ['odd'] for t, trees in rows}
            has = lambda *kinds: grow({t for t, all in shown.items() if any(x.split()[0] in kinds for x in all)})
            masked, with_json = has('plain', 'made', 'odd'), has('json', 'part'); s.jsons |= with_json
            for o, r in s.rels.items():
                for a, (n, t) in cols.get(o, {}).items() if o >= 16384 else ():
                    if t in masked: r[2].setdefault(a, f'{names[o]}.{n}')
                    elif t in with_json: s.json[o].setdefault(a, (n, 'json'))
            if before == sum(len(r[2]) for r in s.rels.values()) + sum(map(len, s.json.values())) + sum(map(len, s.computed.values())): break
    def changed(s, c):
        """True if anything that the lists are made of is different from when they were made."""
        return c.execute(PRINT).fetchone()[0] != s.print

def hear(c, notes):
    """Collects the trees that the server prints for a statement itself. A function that runs while the server looks at the statement can have its own
    printed, which have a context, and can raise a notice that looks like one, which comes from another routine."""
    itself = ('LOG', 'rewritten parse tree:', 'elog_node_display', None)
    c.add_notice_handler(lambda d: notes.append(d.message_detail) if (d.severity_nonlocalized, d.message_primary, d.source_function, d.context) == itself else None)

def server(c):
    """tree(sql) -> [the tree of a statement], inside of an open transaction. Empty if nobody can vouch for it."""
    notes = []; hear(c, notes)
    def tree(sql):
        # No savepoint around this: going back to it would give away the locks that the Parse took.
        c.execute("set local debug_pretty_print=off; set local client_min_messages=log; set local debug_print_rewritten=on"); notes.clear()
        r = c.pgconn.prepare(b"", sql.encode()); got = list(notes)
        if r.status != 1: raise LookupError(r.error_message.decode().split('\n')[0])
        # Such a function can also change how the tree is written. It runs before the tree is printed, so what it did still shows.
        as_set = c.execute("set local debug_print_rewritten=off; select current_setting('debug_pretty_print'), current_setting('client_encoding')", prepare=False)
        as_set = as_set.nextset() and as_set.fetchone() == ('off', 'UTF8')
        c.execute("set local client_min_messages=notice; set local client_encoding='UTF8'")
        return got if as_set else []
    return tree

def write(v):
    """A tree that was read, as the server writes it."""
    if isinstance(v, list): return '(' + ' '.join(map(write, v)) + ')'
    if not isinstance(v, dict): return v
    values = {k: f"{x} [ {' '.join(map(str, v['bytes']))} ]" if k == 'constvalue' and 'bytes' in v else write(x) for k, x in v.items() if k not in ('', 'bytes')}
    return '{' + v[''] + ''.join(f' :{k} {x}' for k, x in values.items()) + '}'

def planted(trees, own):
    """Puts something unknown into each label of each kind of node, once for every place that such a node has in one of the trees."""
    call, seen = {'': 'FUNCEXPR', 'funcid': '999999', 'funcresulttype': '23', 'args': '<>'}, set()
    for text in trees:
        tree = parse(text); below = [((), q) for q in tree]
        while below:
            place, n = below.pop(); kind = n['']
            if kind == 'RANGETBLENTRY' and n['rtekind'] == '1' and 0 < view_of(n) < 16384: continue                # nobody looks into a view of the server
            for label, v in list(n.items()):
                if label in ('', 'bytes'): continue
                here = (kind, n.get('rtekind'), n.get('subLinkType'), n.get('relkind'), label, *place)
                below += [((kind, label), x) for x in (v if isinstance(v, list) else [v]) if isinstance(x, dict)]
                if here in seen: continue
                seen.add(here); role = LABELS[kind][label]
                others = {'function': ['999999'], 'operator': ['999999'], 'makes': [own]}.get(role, [])
                if isinstance(v, list): others = [['o', x] for x in others]
                for other in [call, [call], *others]: n[label] = other; yield here, role, write(tree)
                n[label] = v

def run(port):
    dsn = f"host=127.0.0.1 port={port} user=postgres dbname="; bad = []
    with psycopg.connect(dsn + 'postgres', autocommit=True) as a: a.execute("drop database if exists tree_cases"); a.execute("drop role if exists tree_agent"); a.execute("create database tree_cases")
    try:
        with psycopg.connect(dsn + 'tree_cases', autocommit=True) as a: a.execute(SETUP); a.execute("create role tree_agent login; grant select on all tables in schema public to tree_agent")
        with psycopg.connect(dsn.replace('postgres ', 'tree_agent ') + 'tree_cases', autocommit=True) as c:
            tree = server(c)
            judged = []
            def facts(cat, sql, given=()):
                with c.transaction(force_rollback=True):
                    c.execute("set transaction read only")
                    copy = re.match(r'create table (\w+) as (.*)', sql, re.S)                    # PostgreSQL 15 does not show the inner query, so it is asked by itself
                    try: judged.append(tree(copy[2] if copy else sql)); f = analyse(judged[-1], cat, given)
                    except LookupError as e: return None, str(e)
                    assert not cat.changed(c)
                    if copy: f.write = True; f.fills = {(copy[1], i + 1, x, x.split()[0]) for i, x in enumerate(f.outputs or []) if x.split()[0] in ('plain', 'made', 'part', 'odd')}
                return f, 'refuse' if f.unknown or f.write else 'ask' if f.uses else 'masked' if any(o.startswith('plain') for o in f.outputs) else 'run'
            with c.transaction(force_rollback=True): cat = Cat(c, tree)
            for want, sql in HOSTILE + [("run", q) for q in DAILY] + [x for v, more in NEWER.items() if port - 5500 >= v for x in more]:
                f, got = facts(cat, sql)
                if got != want and not (want == 'not run' and got != 'run'): bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            missed = {(here, role) for here, role, text in planted([trees[0] for trees in judged if len(trees) == 1 and not analyse(trees, cat).unknown], str(max(cat.own))) if not analyse([text], cat).unknown}
            bad += [('unknown', 'known', f'{here} {role}', 'something unknown was put there')  for here, role in sorted(missed, key=str)]
            for want, sql, values in GIVEN:
                f, got = facts(cat, sql, values)
                if got != want: bad.append((want, got, f'{sql} with {values}', f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            name = lambda rel, att: f'{rel}.{att}' if isinstance(rel, str) else f"{cat.rels[rel][0]}.{c.execute('select attname from pg_attribute where attrelid=%s and attnum=%s', (rel, att)).fetchone()[0]}"
            for sql, want in FILLS.items():
                f, _ = facts(cat, sql); got = {name(r, a) for r, a, *_ in f.fills if isinstance(r, str) or a not in cat.rels[r][2]} if f else None
                if got != want: bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            for sql, want in USES.items():
                f, _ = facts(cat, sql); got = f and f.uses
                if got != want: bad.append((want, got, sql, f and sorted(f.unknown)))
            for sql, want in HUMAN.items():
                f, _ = facts(cat, sql); got = ''.join('v' if o.split()[0] in ('clean', 'json', 'part') else '-' for o in f.outputs) if f and f.outputs is not None else None
                if got != want: bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            for sql, want in NAMES.items():
                if strange_name(sql) != want: bad.append((want, not want, sql, 'name'))
            for sql, want in PARAMS.items():
                f, _ = facts(cat, sql); got = {i for i, used in f.params.items() if 'other' not in used and all(cat.rels[r][1] and a and a not in cat.rels[r][2] for r, a in used)}         # 0 is the whole row
                if got != want: bad.append((want, got, sql, f.params))
            with psycopg.connect(dsn + 'tree_cases', autocommit=True) as a:
                for table in TEMPORARY['owned']: a.execute(f'alter table {table} owner to tree_agent')
            for sql in TEMPORARY['setup']: c.execute(sql)
            with c.transaction(force_rollback=True): filled = Cat(c, tree)
            for want, sql in TEMPORARY['cases']:
                f, got = facts(filled, sql)
                if got != want: bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            c.execute('discard temp')
            with psycopg.connect(dsn + 'tree_cases', autocommit=True) as a:
                for sql in LATER['setup']: a.execute(sql)
            with c.transaction(force_rollback=True): later = Cat(c, tree)
            for want, sql in LATER['cases']:
                f, got = facts(later, sql)
                if got != want: bad.append((want, got, sql, f and (sorted(f.unknown), sorted(f.uses), f.outputs)))
            with psycopg.connect(dsn + 'tree_cases', autocommit=True) as a:
                for sql, want in CHANGES.items():
                    cat.print = c.execute(PRINT).fetchone()[0]; a.execute(sql)
                    if cat.changed(c) != want: bad.append((want, not want, sql, 'noticed'))
            with c.transaction(force_rollback=True), psycopg.connect(dsn + 'tree_cases', autocommit=True) as a:
                tree("select s from v_late"); a.execute("set lock_timeout = '200ms'")                          # what was checked stays as it is until the transaction ends
                for sql in ("alter table late add x int", "create or replace view v_late as select id, name as s from customers"):
                    try: a.execute(sql); bad.append(('wait', 'went through', sql, 'locks of the Parse'))
                    except psycopg.errors.LockNotAvailable: pass
            with c.transaction(force_rollback=True):
                good = tree("select id from orders where status = 'paid'")[0].replace('\n', ' ')                                   # a tree that is a little different from what we know
                for a, b in ((' :jointree', ' :someNewClause 1 :jointree'), (' :jointree', ' :someNewClause {NEWNODE :x 1} :jointree'), (' :cteList <>', ' :cteList ({NEWNODE :x 1})'), ('{OPEXPR', '{OPEXPR2'), (' :hasSubLinks', ' :hasSubLinks true :hasSubLinks'), (')}', ')')):
                    if a not in good or not analyse([good.replace(a, b, 1)], cat).unknown: bad.append(('unknown', 'known', a, b))
                if analyse([good], cat).unknown or not analyse([], cat).unknown: bad.append(('known', 'unknown', 'the same tree', 'unchanged'))
                f = analyse(tree("select * from late"), cat)
                if not f.unknown or f.outputs[2].split()[0] != 'odd': bad.append(('unknown', f.outputs, 'select * from late', 'a column nobody has seen'))
    finally:
        with psycopg.connect(dsn + 'postgres', autocommit=True) as a: a.execute("drop database if exists tree_cases with (force)"); a.execute("drop role if exists tree_agent")
    return port, bad

if __name__ == '__main__':
    written = list(statements({'cases': g.get('cases', ())} for g in CASES['hostile']))
    attacks = {'written out': written, 'names in shapes': HOSTILE[len(written):], 'for newer servers': [x for more in NEWER.values() for x in more], 'with tables of the session': TEMPORARY['cases'], 'after an administrator brought something': LATER['cases']}
    print('attacks:', ', '.join(f'{len(some)} {what}' for what, some in attacks.items()) + ';', sum(want == 'run' for some in attacks.values() for want, _ in some), 'of them have to run freely')
    assert all(role == 'inside' or role in ROLES for labels in LABELS.values() for role in labels.values())
    with ThreadPoolExecutor(5) as ex:
        for port, bad in ex.map(run, [int(p) for p in sys.argv[1:]]):
            print(port, sum(map(len, attacks.values())), 'attacks and', len(DAILY), 'daily queries,', len(bad), 'different')
            for b in bad: print('   want %s got %s: %s\n      %s' % b)
