"""Which tables run code of somebody's own as soon as they are read, because of what is attached to them.

While it plans, the server works out every call that needs no row, in all expressions of a table: of its indexes, its extended statistics, its checks and its
partition key. Before, it writes simple SQL functions into the expression, so what stands inside them runs too. The condition of an index can also be tried on
each row that an index has found, although the statement does not name it. An operator class runs when the server looks into the index or picks a partition.

PostgreSQL wants only immutable functions in most of these places, but that is the word of whoever wrote the function.
"""
import re
from statement_tree import NotUnderstood, lst, num, parse_expression

CALLS = {'FUNCEXPR', 'OPEXPR', 'DISTINCTEXPR', 'NULLIFEXPR', 'SCALARARRAYOPEXPR'}
NAMED = re.compile(r':(funcid|opno|\w*type|\w*typeid) (\d+)')
# The operators that a word brings along, and the words.
SILENT = {'=', '<>', '<', '>', '<=', '>=', '~', '!~', '~~', '!~~', '~~*', '!~~*'}
WORDS = {'in', 'between', 'like', 'ilike', 'similar', 'case', 'nullif', 'distinct'}
small = lambda s: re.sub('[A-Z]', lambda m: m[0].lower(), s)               # as the server does it with names in UTF-8

class Own:
    """What is somebody's own: neither of the server nor of an extension. We trust what an administrator has installed."""
    def __init__(s, g, leads):
        """leads: the functions of the server that run what somebody has put behind a number."""
        theirs = lambda cls, oid: f"exists (select from pg_depend d where d.classid = '{cls}'::regclass and d.objid = {oid} and d.refclassid = 'pg_extension'::regclass and d.deptype = 'e')"
        s.functions = {o for o, in g(f"select oid from pg_proc p where oid >= 16384 and not {theirs('pg_proc', 'p.oid')}")} | leads
        s.operators = {o: f for o, f in g("select oid, oprcode::oid from pg_operator")}
        # Types whose values run such code: to be compared, to be read or written, or to be made from a text.
        ordered = {o for o, in g(f"""select opcintype from pg_opclass o where opcdefault and opcmethod in (403, 405) and oid >= 16384 and not {theirs('pg_opclass', 'o.oid')}
            union select rngtypid from pg_range where not {theirs('pg_type', 'rngtypid')} and (rngcanonical::oid >= 16384 or rngsubdiff::oid >= 16384 or rngsubopc >= 16384)
            union select oid from pg_type t where typtype = 'b' and oid >= 16384 and not {theirs('pg_type', 't.oid')} and not exists (select from pg_type of_it where of_it.typarray = t.oid)""")}
        checked = {o for o, in g("select contypid from pg_constraint where contype = 'c' and contypid >= 16384")}
        holds = g("""select oid, typelem from pg_type where typcategory = 'A' and typelem <> 0 union all select oid, typbasetype from pg_type where typbasetype <> 0
            union all select rngtypid, rngsubtype from pg_range union all select rngmultitypid, rngtypid from pg_range
            union all select t.oid, a.atttypid from pg_type t join pg_attribute a on a.attrelid = t.typrelid where t.typrelid <> 0 and a.attnum > 0 and not a.attisdropped""")
        def grow(types):
            while more := {o for o, part in holds if part in types} - types: types |= more
            return types
        s.ordered = grow(ordered); s.types = grow(s.ordered | checked)
        # An SQL function that the server can write into an expression, and in which something of this stands.
        names = {n for n, in g("select proname from pg_proc where oid = any(%s) union select typname from pg_type where oid = any(%s)", [list(s.functions), list(s.types)])}
        odd = {small(n) for n in names if not re.fullmatch(r'[A-Za-z0-9_$]+', n)}; plain = {small(n) for n in names} - odd
        signs = {n for n, f in g("select oprname, oprcode::oid from pg_operator") if f in s.functions}
        s.sql, s.hiding = set(), set()
        for o, body in g("select p.oid, coalesce(pg_get_function_sqlbody(p.oid), prosrc) from pg_proc p join pg_language l on l.oid = prolang where lanname = 'sql'"):
            s.sql.add(o); body = small(body); words = set(re.split(r'[^a-z0-9_$]+', body))
            if words & plain or any('"' in n or n in body for n in odd) or 'u&"' in body or any(n in body for n in signs) or signs & SILENT and words & WORDS: s.hiding.add(o)

def waits(n, own, virtual):
    """Whether the server cannot work this out before it has a row. Everything that is not here counts as worked out."""
    one = lambda x: isinstance(x, dict) and waits(x, own, virtual)
    some = lambda xs: any(map(one, lst(xs)))
    kind = n['']
    if kind == 'VAR': return not virtual or num(n['varattno']) not in virtual | {0}        # the server replaces a virtual column with what computes it
    if kind in ('RELABELTYPE', 'COLLATEEXPR', 'COERCEVIAIO', 'ARRAYCOERCEEXPR', 'COERCETODOMAIN'): return one(n['arg'])
    if kind == 'FIELDSELECT': return n['arg'][''] == 'VAR' and one(n['arg'])
    if kind == 'COALESCEEXPR': return some(lst(n['args'])[:1])                             # the first that is not NULL ends it
    if kind == 'ARRAYEXPR': return some(n['elements'])
    if kind in ('ROWEXPR', 'MINMAXEXPR'): return some(n['args'])
    if kind in CALLS:                                                                      # with a NULL among its arguments most are NULL, and an SQL function can leave arguments out
        return called(n, own) not in own.sql and some(n['args']) and all(one(x) or x[''] == 'CONST' and x['constisnull'] == 'false' for x in lst(n['args']))
    return False

def called(n, own): return num(n['funcid']) if n[''] == 'FUNCEXPR' else own.operators.get(num(n['opno']), 0)

def runs(text, on_rows, own, virtual):
    """Whether this expression makes the server run code of somebody's own. `on_rows` if it can be tried on rows."""
    named = [(what, int(number)) for what, number in NAMED.findall(text)]
    if not any((number if what == 'funcid' else own.operators.get(number)) in own.functions if what in ('funcid', 'opno') else number in own.types for what, number in named) and '{ROWCOMPAREEXPR ' not in text: return False
    try: tree = parse_expression(text)
    except (NotUnderstood, RecursionError): return True
    below = tree if isinstance(tree, list) else [tree]
    while below:
        n = below.pop(); below += [x for v in n.values() for x in (v if isinstance(v, list) else [v]) if isinstance(x, dict)]
        if n[''] in CALLS and (f := called(n, own)) in own.functions and (on_rows or f in own.hiding or not any(isinstance(x, dict) and waits(x, own, virtual) for x in lst(n['args']))): return True
        if n[''] == 'ROWCOMPAREEXPR' and any(own.operators.get(num(o), 0) in own.functions for o in n['opnos'][1:]): return True
        if any(num(v) in own.types for label, v in n.items() if label.endswith(('type', 'typeid'))) and not waits(n, own, virtual): return True
    return False

def attached(g, leads):
    """All tables that run code of somebody's own when they are read."""
    own = Own(g, leads); direct, keys, virtual = set(), set(), {}
    for table, at in g("select attrelid, attnum from pg_attribute where attgenerated = 'v'"): virtual.setdefault(table, set()).add(at)
    for table, what, text in g("""select indrelid, 'rows', indpred::text from pg_index where indpred is not null union all select indrelid, '', indexprs::text from pg_index where indexprs is not null
            union all select partrelid, 'key', partexprs::text from pg_partitioned_table where partexprs is not null union all select conrelid, '', conbin::text from pg_constraint where contype = 'c' and conrelid <> 0
            union all select stxrelid, '', stxexprs::text from pg_statistic_ext where stxexprs is not null"""):
        if table >= 16384 and runs(text, what == 'rows', own, virtual.get(table, set())): (keys if what == 'key' else direct).add(table)
    for table, in g("""with code(class, function) as (select o.oid, amproc::oid from pg_opclass o join pg_amproc on amprocfamily = o.opcfamily where o.oid >= 16384
              union all select o.oid, r.oprcode from pg_opclass o join pg_amop on amopfamily = o.opcfamily join pg_operator r on r.oid = amopopr where o.oid >= 16384), own(class) as (select class from code where function = any(%s))
            select indrelid from pg_index where indclass::oid[] && array(select class from own) union select partrelid from pg_partitioned_table where partclass::oid[] && array(select class from own)
            union select partrelid from pg_partitioned_table join pg_attribute on attrelid = partrelid and attnum = any(partattrs::int2[]) where atttypid = any(%s)""", [list(own.functions), list(own.ordered)]): direct.add(table)
    kin = g("select inhrelid, inhparent from pg_inherits")
    while more := {child for child, parent in kin if parent in keys} - keys: keys |= more             # whoever reads a partition can have its bounds checked
    all = direct | keys
    while more := {parent for child, parent in kin if child in all} - all: all |= more
    return all
