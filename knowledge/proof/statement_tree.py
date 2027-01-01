"""Proof for ADR 3 and 4: PostgreSQL's own resolved statement tree decides what a statement touches.

Given the text that the server sends for `debug_print_rewritten`, and facts about the objects in it, report
  unknown   what we cannot vouch for (then the statement is not a read)
  write     it changes something
  uses      masked columns used in any other way than as a plain output
  outputs   per result column: clean, plain (masked column), made (computed from one), json or part (JSON, mask its keys), odd (from something unknown)
  fills     for a write: which columns receive a masked value, or something made from it
  params    which columns each parameter value is compared with
Not product code. The Rust version must agree with it on every case in statement_tree_cases.py.

Three habits to keep in the port: every lookup that fails means "not known", never "fine"; a walk that goes too deep or too long
ends as "not known"; and nothing is decided by a name that the statement can choose.
"""
import re

class NotUnderstood(Exception): pass

# ---- reading ---------------------------------------------------------------------------------------------------------
# Same rules as pg_strtok: only blanks, ( ) { } end a token, and a backslash protects the next character. Quotes mean nothing.
TOKEN = re.compile(r'[ \n\t]*([(){}]|(?:[^ \n\t(){}\\]|\\.)+)', re.S)
DEPTH, WORK = 200, 400_000

def parse(text):
    """Nodes become dicts with key '' for the type, lists become lists, everything else strings."""
    # The server wraps lines at 78 bytes, at a blank if there is one. Without one it cuts through a name, and what follows could pass for anything.
    if any(len(line.encode()) >= 78 and b' ' not in line.encode()[1:] for line in text.split('\n')): raise NotUnderstood('a name too long to read')
    toks, at, end = [], 0, len(text.rstrip(' \n\t'))
    while at < end:
        m = TOKEN.match(text, at)
        if not m: raise NotUnderstood('token')
        toks.append(m[1]); at = m.end()
    i = 0
    def take():
        nonlocal i
        if i >= len(toks): raise NotUnderstood('end')
        i += 1; return toks[i - 1]
    def value(depth):
        if depth > DEPTH: raise NotUnderstood('too deep')
        t = take()
        if t == '{':
            node = {'': take()}
            while (key := take()) != '}':
                # A label is followed by exactly one value. So a name such as ":resjunk" that the agent chose cannot pass for a label.
                if not re.fullmatch(r':[A-Za-z_]+', key) or key[1:] in node: raise NotUnderstood('label')
                node[key[1:]] = value(depth + 1)
                if key == ':constvalue' and node['constvalue'] != '<>':                     # the only place with [ 1 2 3 ]
                    if take() != '[': raise NotUnderstood('constant')
                    data = []
                    while (b := take()) != ']':
                        if not re.fullmatch(r'-?\d{1,3}', b): raise NotUnderstood('constant')
                        data.append(int(b) & 255)
                    node['bytes'] = bytes(data)
            return node
        if t == '(':
            out = []
            while toks[i:i + 1] != [')']: out.append(value(depth + 1))
            take(); return out
        if t in (')', '}'): raise NotUnderstood('bracket')
        return t
    tree = value(0)
    if i != len(toks) or not isinstance(tree, list): raise NotUnderstood('rest')
    return tree

def strange_name(sql):
    """A second wall, on the text itself: a quoted name with a character that has a meaning in the tree."""
    for m in re.finditer(r"""[eE]'(?:[^'\\]|\\.|'')*'|'(?:[^']|'')*'|\$(\w*)\$.*?\$\1\$|--[^\n]*|/\*.*?\*/|([uU]&)?"((?:[^"]|"")*)\"""", sql, re.S):
        if m[3] is not None and (m[2] or re.search(r'[\[\]{}\\\x00-\x1f]', m[3])): return True
    return False

# ---- what we know ----------------------------------------------------------------------------------------------------
NODES = set('''QUERY RANGETBLENTRY ALIAS RTEPERMISSIONINFO FROMEXPR JOINEXPR RANGETBLREF RANGETBLFUNCTION TARGETENTRY VAR CONST PARAM
 FUNCEXPR NAMEDARGEXPR OPEXPR DISTINCTEXPR NULLIFEXPR SCALARARRAYOPEXPR BOOLEXPR SUBLINK AGGREF GROUPINGFUNC GROUPINGSET WINDOWFUNC
 WINDOWCLAUSE SORTGROUPCLAUSE RELABELTYPE COERCEVIAIO ARRAYCOERCEEXPR COLLATEEXPR CASEEXPR CASEWHEN CASETESTEXPR CASE WHEN ARRAYEXPR ARRAY ROWEXPR ROW
 ROWCOMPAREEXPR ROWCOMPARE COALESCEEXPR COALESCE MINMAXEXPR MINMAX SQLVALUEFUNCTION NULLTEST BOOLEANTEST SUBSCRIPTINGREF FIELDSELECT
 CONVERTROWTYPEEXPR COMMONTABLEEXPR SETOPERATIONSTMT CTESEARCHCLAUSE CTECYCLECLAUSE COERCETODOMAIN COERCETODOMAINVALUE TABLESAMPLECLAUSE
 JSONFORMAT JSONRETURNING JSONVALUEEXPR JSONCONSTRUCTOREXPR JSONISPREDICATE JSONEXPR JSONBEHAVIOR TABLEFUNC JSONTABLEPATH JSONTABLEPATHSCAN JSONTABLEPATHSPEC JSONTABLESIBLINGJOIN
 WITHCHECKOPTION MERGEACTION ONCONFLICTEXPR INFERENCEELEM NEXTVALUEEXPR RETURNINGEXPR'''.split())
STRUCTURE = {'TARGETENTRY', 'RANGETBLFUNCTION', 'RELABELTYPE'}                               # pass a value on and do nothing with it
CHOOSES = {'CASEEXPR', 'CASEWHEN', 'CASE', 'WHEN', 'COALESCEEXPR', 'COALESCE', 'ARRAYEXPR', 'ARRAY', 'ROWEXPR', 'ROW', 'NAMEDARGEXPR', 'COLLATEEXPR', 'RETURNINGEXPR'}
READ_KINDS = {'r', 'p', 'm', 'v', 'S'}
SETTINGS = {b'timezone', b'datestyle', b'search_path', b'statement_timeout', b'lock_timeout', b'work_mem', b'server_version', b'server_version_num', b'transaction_isolation', b'default_transaction_read_only', b'max_connections', b'server_encoding', b'client_encoding'}
TYPE = ('vartype', 'consttype', 'paramtype', 'funcresulttype', 'opresulttype', 'resulttype', 'aggtype', 'wintype', 'casetype', 'coalescetype', 'minmaxtype', 'array_typeid', 'row_typeid', 'refrestype')

# Built-in functions over JSON, operators included. Everything else that gets a JSON value may read any key of it.
JSON = {114, 3802, 199, 3807}
BY_KEY = {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('object_field', 'object_field_text', 'extract_path', 'extract_path_text', 'exists', 'exists_any', 'exists_all', 'contains', 'contained', 'delete')}
WHOLE = {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('array_element', 'array_element_text', 'array_elements', 'array_elements_text', 'agg', 'build_object', 'build_array', 'strip_nulls', 'pretty', 'concat', 'object_agg')} | {'to_json', 'to_jsonb', 'row_to_json', 'array_agg'}
NO_VALUE = {'json_typeof', 'jsonb_typeof', 'json_array_length', 'jsonb_array_length', 'json_object_keys', 'jsonb_object_keys', 'count'}

lst = lambda v: v if isinstance(v, list) else []
num = lambda v: int(v) if isinstance(v, str) and re.fullmatch(r'-?\d+', v) else 0
blank = lambda name: re.sub(r'\\[ \n\t]', r'\\ ', name)          # the wrapping also happens inside names, so a blank and a line break look the same
ODD, OWN, CAST = ('something unknown', 'odd'), ('a type', 'own'), ('a type', 'cast')
STAY = ('json', 'part', 'odd', 'own', 'cast')                            # kinds that computing does not change

class Columns(dict):
    """{attno: taint} of one source, and what holds for every other column of it."""
    def __init__(self, known=(), rest=frozenset()): super().__init__(known); self.rest = set(rest)
    def at(self, att): return self.get(att, self.rest)
    def all(self): return set().union(*(v for a, v in self.items() if a > 0)) if any(a > 0 for a in self) else set(self.rest)

class Facts:
    def __init__(self):
        self.unknown, self.uses, self.outputs, self.relations, self.write, self.fills, self.params = set(), set(), None, set(), False, set(), {}

class Catalog:
    """What the walker asks. Filled by statement_tree_cases.py from the same transaction that holds the locks of the Parse."""
    funcs = {}        # oid: (name, harmless, declared stable or immutable)
    opers = {}        # oid: oid of its function
    rels = {}         # oid: (name, harmless, {attno: masked name}, set of all attnos or None for a system catalog judged by our list)
    json = {}         # rel oid: {attno: column name}, for json and jsonb
    own = set()       # types that bring code of the user's own: a domain's check, a default operator class; and every type that contains one
    cast = set()      # the same for a cast to JSON, which to_json() and its relatives look up
    strange = set()   # base types that do not come from PostgreSQL or a reviewed extension: even showing a value runs unknown code
    def key(self, data, anywhere): return None        # the first masked key name in the bytes of a constant

# ---- walking ---------------------------------------------------------------------------------------------------------
# A taint is a set of (column, kind). plain: the value itself. made: something computed from it. json: a JSON value that may hold masked
# keys. part: the text behind a JSON key that is not masked. odd: the result of something unknown. own: of a type with code of the user's own.
# cast: of a type that has its own cast to JSON.
class Walk:
    def __init__(self, cat): self.cat, self.f, self.policy, self.quiet, self.seen, self.last, self.work = cat, Facts(), False, 0, set(), {}, 0

    def unknown(self, what): self.f.unknown.add(what); return False
    def func(self, oid):
        name, ok, steady = self.cat.funcs.get(oid, (f'function {oid}', False, False))
        if name == 'current_setting' and oid < 16384: return True                       # by the name of the setting, see `value`
        return ok or self.policy and steady or self.unknown(f'function {name}')
    def oper(self, oid): return self.func(self.cat.opers.get(oid, -1))

    def type_of(self, n):
        if not isinstance(n, dict): return 0
        if n[''] == 'TARGETENTRY': return self.type_of(n['expr'])
        if n[''] == 'SUBLINK' and n['subLinkType'] in ('4', '6'):
            first = [t for t in lst(n['subselect'].get('targetList')) if t['resjunk'] != 'true']; return self.type_of(first[0]) if first else 0
        return next((num(n[k]) for k in TYPE if k in n), 0)

    def code(self, n):
        """Checks one node by itself. False if anything in it is not known."""
        t, ok = n[''], True
        if t not in NODES: ok = self.unknown(f'syntax {t}')
        for key in ('funcid', 'aggfnoid', 'winfnoid', 'startInRangeFunc', 'endInRangeFunc', 'tsmhandler'):
            if num(n.get(key)): ok &= self.func(num(n[key]))
        for key in ('opno', 'eqop', 'sortop'):
            if num(n.get(key)): ok &= self.oper(num(n[key]))
        if t in ('ROWCOMPAREEXPR', 'ROWCOMPARE'):
            for o in lst(n.get('opnos'))[1:]: ok &= self.oper(num(o))
        # Turning something into a type with code of the user's own runs that code. What else may be done with its values is in `expr`.
        makes = [n.get(k) for k in ('consttype', 'paramtype', 'funcresulttype', 'typid')]
        if t == 'RANGETBLFUNCTION': makes += lst(n.get('funccoltypes')) + lst(n.get('coltypes'))
        if t not in ('RELABELTYPE', 'FIELDSELECT'): makes.append(n.get('resulttype'))
        if any(num(str(o)) in self.cat.own for o in makes): ok = self.unknown('a type with code of its own')
        if t == 'VAR' and num(n['vartype']) in self.cat.strange: ok = self.unknown('a type we do not know')
        if t == 'NEXTVALUEEXPR': ok = self.unknown('sequence')
        if t == 'QUERY':
            if n.get('commandType') != '1': self.f.write = True
            if n.get('rowMarks') not in ('<>', None) or n.get('hasForUpdate') == 'true': ok = self.unknown('row lock')
            if n.get('utilityStmt') not in ('<>', None): ok = self.unknown('utility statement')
        return bool(ok)

    made = staticmethod(lambda taint: {(c, k if k in STAY else 'made') for c, k in taint})
    def use(self, taint):
        if not self.quiet: self.f.uses |= {c + '.*' if k == 'json' else c for c, k in taint if k in ('plain', 'made', 'json')}

    def expr(self, n, scopes):
        """Taint of the value of an expression."""
        if isinstance(n, list): return set().union(*(self.expr(x, scopes) for x in n)) if n else set()
        if not isinstance(n, dict): return set()
        self.work += 1
        if self.work > WORK: raise NotUnderstood('too much')
        ok = self.code(n); out = self.value(n, scopes)
        # Computing something from a masked value is a use, also when nobody looks at the result: it can fail, or return no row.
        if n[''] not in STRUCTURE | {'VAR', 'SUBLINK'}: self.use({(c, k) for c, k in out if k == 'made'})
        if OWN in out and n[''] not in STRUCTURE | CHOOSES | {'VAR', 'SUBLINK', 'NULLTEST', 'FIELDSELECT'}: self.unknown('a type with code of its own')     # comparing, sorting, JSON
        if CAST in out and n[''] not in STRUCTURE | CHOOSES and (self.type_of(n) in JSON or n[''].startswith('JSON')): self.unknown('a type with its own cast to JSON')
        if n[''] == 'VAR': out = out | ({OWN} if self.type_of(n) in self.cat.own else set()) | ({CAST} if self.type_of(n) in self.cat.cast else set())
        elif n[''] in ('RELABELTYPE', 'NULLTEST', 'FIELDSELECT'): out = out - {OWN}
        elif n[''] in ('COERCEVIAIO', 'OPEXPR', 'SCALARARRAYOPEXPR'): out = out - {CAST}
        if not ok: out = out | {ODD}
        self.last[id(n)] = out
        return out

    def value(self, n, scopes):
        t = n['']
        if t == 'VAR': return self.var(n, scopes)
        if t in ('OPEXPR', 'SCALARARRAYOPEXPR'): self.compared(n, scopes)
        if t == 'PARAM' and n.get('paramkind') == '0' and id(n) not in self.seen: self.f.params.setdefault(num(n['paramid']), set()).add('other')
        if t in ('CONST', 'PARAM', 'CASETESTEXPR', 'COERCETODOMAINVALUE'): return set()
        if t == 'SUBLINK':
            sub = self.query(n['subselect'], scopes); out = set().union(*sub.values()) if sub else set()
            test = self.expr(n.get('testexpr'), scopes)
            if n['subLinkType'] == '0': return set()                         # EXISTS: only whether there is a row
            if n['subLinkType'] in ('4', '6'): return out                    # scalar or array subquery
            out = self.made(out | test); self.use(out)
            if OWN in out: self.unknown('a type with code of its own')
            return out
        kids = [self.expr(v, scopes) for k, v in n.items() if k and isinstance(v, (dict, list))]
        out = set().union(*kids) if kids else set()
        if t == 'WINDOWFUNC': out |= scopes[-1]['window'].get(n['winref'], set())                  # rank() shows the order of what it sorts by
        if t == 'FUNCEXPR' and self.cat.funcs.get(num(n['funcid']), ('',))[0] == 'current_setting' and num(n['funcid']) < 16384:
            a = n['args'][0]
            if a[''] != 'CONST' or a.get('bytes', b'')[4:].lower() not in SETTINGS: self.unknown('a setting'); out |= {ODD}
        if t in STRUCTURE: return out
        return self.made(out) if t in CHOOSES else self.through(n, self.made(out))

    def through(self, n, out):
        """What a function or operator makes of JSON values."""
        inside = {c for c, k in out if k in ('json', 'part')}
        if not inside: return out
        oid = num(n.get('funcid')) or num(n.get('aggfnoid')) or num(n.get('winfnoid')) or self.cat.opers.get(num(n.get('opno')), 0)
        name = self.cat.funcs.get(oid, ('',))[0] if 0 < oid < 16384 else ''
        rest = {(c, k) for c, k in out if k not in ('json', 'part')}; typ = self.type_of(n)
        if n[''] == 'NULLTEST' or name in NO_VALUE: return rest
        if name in BY_KEY:
            for a in self.flat(n['args']):
                if any(k in ('json', 'part') for _, k in self.last.get(id(a), ())): continue           # the JSON value itself
                if a[''] != 'CONST': return rest | {(c + '.*', 'made') for c in inside}                # the key is only known while it runs
                found = self.cat.key(a.get('bytes', b''), num(a['consttype']) in JSON)                 # jsonb stores keys and values without a gap
                if found: return rest | {(f'{c}.{found}', 'made') for c in inside}
            return rest | {(c, 'json' if typ in JSON else 'part') for c in inside}
        if name in WHOLE or typ in JSON and n[''] == 'COERCEVIAIO': return out
        return rest | {(c, k) for c, k in out if k == 'part'} | {(c + '.*', 'made') for c, k in out if k == 'json'}
    def flat(self, v):
        for x in lst(v):
            while isinstance(x, dict) and x[''] == 'RELABELTYPE': x = x['arg']
            if isinstance(x, dict) and x[''] in ('ARRAYEXPR', 'ARRAY'): yield from self.flat(x.get('elements'))
            elif isinstance(x, dict): yield x

    def compared(self, n, scopes):
        """Remembers a value that is compared directly with one column."""
        args = lst(n.get('args'))
        if len(args) != 2 or n[''] == 'OPEXPR' and num(n.get('opresulttype')) != 16: return
        for a, b in (args, args[::-1]):
            while isinstance(a, dict) and a[''] == 'RELABELTYPE': a = a['arg']
            if not isinstance(a, dict) or a[''] != 'VAR' or num(a['vartype']) in JSON or num(a['varlevelsup']) >= len(scopes): continue
            rels = scopes[-1 - num(a['varlevelsup'])]['rel']; rel = rels[num(a['varno']) - 1] if 0 < num(a['varno']) <= len(rels) else 0
            if rel:
                for x in self.flat([b]):
                    if x[''] == 'PARAM' and x['paramkind'] == '0': self.seen.add(id(x)); self.f.params.setdefault(num(x['paramid']), set()).add((rel, num(a['varattno'])))

    def var(self, n, scopes):
        up, rt, att = num(n['varlevelsup']), num(n['varno']), num(n['varattno'])
        if up >= len(scopes) or not 1 <= rt <= len(scopes[-1 - up]['rt']): self.unknown('a column from nowhere'); return {ODD}
        q = scopes[-1 - up]; cols = q['rt'][rt - 1]
        if callable(cols): cols = q['rt'][rt - 1] = cols()
        if att == 0: out = self.made(cols.all()); self.use({(c, k) for c, k in out if k == 'made'}); return out       # whole row
        return cols.at(att)

    def query(self, n, outer):
        """Returns {resno: taint} and records every use that is not a plain output."""
        self.code(n); scope = {'rt': [], 'rel': [], 'cte': {}, 'window': {}}; scopes = outer + [scope]
        names = [blank(c['ctename']) for c in lst(n.get('cteList'))]
        if len(set(names)) < len(names): self.unknown('names of CTEs that look the same')
        for c, name in zip(lst(n.get('cteList')), names):
            self.code(c); scope['cte'][name] = {}
            while True:                                                    # a recursive one sees what is known so far, until nothing new turns up
                old = scope['cte'][name]; new = self.query(c['ctequery'], scopes)
                scope['cte'][name] = {k: old.get(k, set()) | new.get(k, set()) for k in old | new}
                if c.get('cterecursive') != 'true' or scope['cte'][name] == old: break
        conflict = n.get('onConflict') if isinstance(n.get('onConflict'), dict) else {}
        for i, r in enumerate(lst(n.get('rtable'))):
            scope['rel'].append(num(r.get('relid')) if r['rtekind'] == '0' else 0)
            scope['rt'].append(self.source(r, scopes, excluded=i + 1 == num(conflict.get('exclRelIndex'))))
        was, self.policy = self.policy, True; self.quiet += 1              # row-level security belongs to the table, not to the statement
        for r in lst(n.get('rtable')): self.expr(r.get('securityQuals'), scopes)
        self.policy = was; self.quiet -= 1
        if isinstance(n.get('jointree'), dict): self.joins(n['jointree'], scopes)
        refs = set()
        for key in ('groupClause', 'distinctClause', 'sortClause', 'windowClause', 'groupingSets'):
            for c in self.nodes(n.get(key)):
                self.code(c)
                if num(c.get('tleSortGroupRef')): refs.add(num(c['tleSortGroupRef']))
                for k in ('startOffset', 'endOffset'): self.use(self.expr(c.get(k), scopes))
        for w in lst(n.get('windowClause')):
            by = {num(c['tleSortGroupRef']) for k in ('partitionClause', 'orderClause') for c in lst(w.get(k))}
            scope['window'][w['winref']] = self.made(set().union(*(self.expr(te['expr'], scopes) for te in lst(n.get('targetList')) if num(te.get('ressortgroupref')) in by and by)))
        both = self.union(n['setOperations'], scopes) if isinstance(n.get('setOperations'), dict) else None
        result = {}
        for te in lst(n.get('targetList')):
            taint, ref = self.expr(te, scopes), num(te.get('ressortgroupref'))
            if both is not None: taint = taint | both.get(num(te['resno']), set())       # the target list itself only names the first branch
            if ref and ref in refs:
                self.use(taint)
                if OWN in taint: self.unknown('a type with code of its own')
            if te['resjunk'] != 'true': result[num(te['resno'])] = taint
            else: self.use(taint)
        for key in ('havingQual', 'limitOffset', 'limitCount', 'mergeJoinCondition', 'mergeActionList', 'onConflict', 'withCheckOptions'): self.use(self.expr(n.get(key), scopes))
        if n.get('commandType') == '1': return result
        # A write: what ends up in which column, and that column as `RETURNING` shows it.
        sets = lst(n.get('targetList')) + [x for a in lst(n.get('mergeActionList')) for x in lst(a.get('targetList'))] + lst(conflict.get('onConflictSet'))
        at = num(n.get('resultRelation')) - 1; target = scope['rt'][at]
        for te in sets:
            hot = {c for c, k in self.expr(te['expr'], scopes) if k in ('plain', 'made')}
            if te['resjunk'] == 'true' or not hot: continue
            self.f.fills |= {(scope['rel'][at], num(te['resno']), c) for c in hot}
            target[num(te['resno'])] = target.at(num(te['resno'])) | {(c, 'plain') for c in hot}
        return {num(te['resno']): self.expr(te, scopes) for te in lst(n.get('returningList')) if te['resjunk'] != 'true'}

    def nodes(self, v):
        if isinstance(v, dict):
            yield v
            for x in v.values(): yield from self.nodes(x) if isinstance(x, (dict, list)) else ()
        elif isinstance(v, list):
            for x in v: yield from self.nodes(x)

    def joins(self, n, scopes):
        if isinstance(n, list):
            for x in n: self.joins(x, scopes)
        elif isinstance(n, dict):
            if n[''] in ('FROMEXPR', 'JOINEXPR'):
                self.code(n); self.use(self.expr(n.get('quals'), scopes))
                for k in ('fromlist', 'larg', 'rarg'): self.joins(n.get(k), scopes)
            elif n[''] != 'RANGETBLREF': self.unknown(f"syntax {n['']}")

    def union(self, n, scopes):
        self.code(n)
        if n[''] == 'RANGETBLREF': return dict(scopes[-1]['rt'][num(n['rtindex']) - 1])
        l, r = self.union(n['larg'], scopes), self.union(n['rarg'], scopes)
        for c in self.nodes(n.get('groupClauses')): self.code(c)
        both = {i: l.get(i, set()) | r.get(i, set()) for i in l | r}
        if not (n['op'] == '1' and n['all'] == 'true'):                    # only UNION ALL leaves values alone
            for taint in both.values(): self.use(taint)
            if any(OWN in t for t in both.values()): self.unknown('a type with code of its own')
        return both

    def source(self, r, scopes, excluded=False):
        """Columns of one entry in FROM."""
        self.code(r); kind, rel = r['rtekind'], num(r.get('relid'))
        if kind == '0':
            if r.get('relkind') == 'v' and r.get('inFromCl') != 'true': return Columns(rest={ODD})      # up to 15: "old" and "new" of an expanded view
            if r.get('relkind') not in READ_KINDS and not (excluded and r.get('relkind') == 'c'): self.unknown(f"relation kind {r.get('relkind')}"); return Columns(rest={ODD})
            if isinstance(r.get('tablesample'), dict): self.use(self.expr(r['tablesample'], scopes))
            return self.relation(rel)
        if kind == '1':
            view = rel
            if not view:                                                   # up to 15 the view hides in the entry "old"
                inner = lst(r['subquery'].get('rtable'))
                # Only the server makes such an entry: a plain view that is not in FROM. An alias "old" in the statement is in FROM.
                if inner and inner[0]['rtekind'] == '0' and inner[0].get('inFromCl') != 'true' and inner[0].get('relkind') == 'v': view = num(inner[0]['relid'])
            if not view: return Columns(self.query(r['subquery'], scopes))
            own = self.relation(view)
            if view < 16384: return own                                    # system views are judged by our list, not by what is in them
            self.quiet += 1                                                # its conditions are fixed; what it shows is what counts
            out = self.query(r['subquery'], scopes); self.quiet -= 1
            return Columns({i: {(c, 'plain' if k == 'made' else k) for c, k in out.get(i, set())} | own.get(i, set()) for i in out | own}, own.rest)
        if kind == '2': return lambda: Columns({i + 1: self.expr(x, scopes) for i, x in enumerate(lst(r.get('joinaliasvars')))})
        if kind == '3': return Columns(rest=self.made(self.expr(r.get('functions'), scopes)))
        if kind == '4': return Columns(rest=self.made(self.expr(r.get('tablefunc'), scopes)))
        if kind == '5':
            rows = lst(r.get('values_lists')); n = max((len(x) for x in rows), default=0)
            return Columns({i + 1: set().union(*(self.expr(x[i], scopes) for x in rows)) for i in range(n)})
        if kind == '6':
            up = num(r.get('ctelevelsup')); known = scopes[-1 - up]['cte'] if up < len(scopes) else {}
            if blank(r['ctename']) not in known: self.unknown('a CTE from nowhere'); return Columns(rest={ODD})
            return Columns(known[blank(r['ctename'])])
        if kind == '8': return Columns()
        if kind == '9': return lambda: Columns({i + 1: self.expr(x, scopes) for i, x in enumerate(lst(r.get('groupexprs')))})
        self.unknown(f'source kind {kind}'); return Columns(rest={ODD})

    def relation(self, oid):
        name, ok, masked, known = self.cat.rels.get(oid, (f'relation {oid}', False, {}, set())); self.f.relations.add(oid)
        if not ok: self.unknown(f'relation {name}'); return Columns(rest={ODD})
        cols = {a: {(f'{name}.{c}', 'json')} for a, c in self.cat.json.get(oid, {}).items()} | {a: {(c, 'plain')} for a, c in masked.items()}
        if known is None: return Columns(cols)
        return Columns({a: cols.get(a, set()) for a in known} | {a: set() for a in range(-7, 0)}, {ODD})          # a column that was not read is unknown

def analyse(trees, cat):
    w = Walk(cat)
    try:
        queries = [q for t in trees for q in parse(t)]
        if not queries: raise NotUnderstood('no tree')
        for q in queries:
            out = w.query(q, [])
            if q.get('canSetTag') == 'true':
                kind = lambda t: next((k for k in ('odd', 'made', 'plain', 'json', 'part') if any(x == k for _, x in t)), 'clean')
                w.f.outputs = [(kind(t) + ' ' + ','.join(sorted({c for c, _ in t}))).strip() for _, t in sorted(out.items())]
                if any(ODD in t for t in out.values()): w.unknown('a column we could not follow')
    except Exception as e:                                                 # whatever goes wrong means: not known
        w.f.unknown.add(f'tree: {type(e).__name__} {e}'); w.f.outputs = None
    return w.f
