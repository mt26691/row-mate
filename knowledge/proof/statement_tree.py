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
# So many bytes without a place to wrap. A line break behind a backslash belongs to the name, or the server has cut there. One byte less than
# a line has, because a blank at its beginning is no place to wrap either.
UNBROKEN = re.compile(rb'(?:[^ \n]|(?<=\\)\n){77}')
DEPTH, WORK = 200, 400_000

def parse(text):
    """Nodes become dicts with key '' for the type, lists become lists, everything else strings."""
    # The server wraps lines at 78 bytes, at a blank if there is one. Without one it cuts through a name, and what follows could pass for anything.
    if UNBROKEN.search(text.encode()): raise NotUnderstood('a name too long to read')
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
            node = {'': take()}; labels = NODES.get(node[''])
            if labels is None: raise NotUnderstood(f"syntax {node['']}")
            while (key := take()) != '}':
                # A label is followed by exactly one value. So a name such as ":resjunk" that the agent chose cannot pass for a label.
                if not re.fullmatch(r':[A-Za-z_]+', key) or key[1:] in node or key[1:] not in labels: raise NotUnderstood(f"label {node['']} {key}")
                node[key[1:]] = value(depth + 1)
                if key == ':constvalue' and node['constvalue'] != '<>':                     # the only place with [ 1 2 3 ]
                    if not re.fullmatch('[0-9]{1,10}', str(node['constvalue'])) or take() != '[': raise NotUnderstood('constant')
                    data = []
                    while (b := take()) != ']':
                        if not re.fullmatch('-?[0-9]{1,3}', b) or not -128 <= int(b) <= 255: raise NotUnderstood('constant')
                        data.append(int(b) & 255)
                    if len(data) != int(node['constvalue']) and len(data) != 8: raise NotUnderstood('constant')          # what fits into 8 bytes is written with all of them
                    node['bytes'] = bytes(data)
            return node
        if t == '(':
            out = []
            while toks[i:i + 1] != [')']: out.append(value(depth + 1))
            take(); return out
        if t in (')', '}'): raise NotUnderstood('bracket')
        return t
    tree = value(0)
    if i != len(toks) or not isinstance(tree, list) or not tree or any(not isinstance(q, dict) or q[''] != 'QUERY' for q in tree): raise NotUnderstood('rest')
    return tree

def strange_name(sql):
    """A second wall, on the text itself: a quoted name with a character that has a meaning in the tree. The product uses pg_query's scanner."""
    i, n, word = 0, len(sql), re.compile(r'[A-Za-z_\x80-\U0010ffff][\w$\x80-\U0010ffff]*')
    while i < n:
        ch = sql[i]; m = word.match(sql, i); tag = re.compile(r'\$([A-Za-z_\x80-\U0010ffff][\w\x80-\U0010ffff]*)?\$').match(sql, i)
        if sql.startswith('--', i): i = min([x for x in (sql.find('\n', i), sql.find('\r', i)) if x >= 0], default=n)
        elif sql.startswith('/*', i):
            depth, i = 1, i + 2
            while depth and i < n: depth, i = (depth + 1, i + 2) if sql.startswith('/*', i) else (depth - 1, i + 2) if sql.startswith('*/', i) else (depth, i + 1)
        elif m and m[0] in 'eE' and sql[m.end():m.end() + 1] == "'" or ch == "'":
            escapes = ch != "'"; i += 1 + escapes
            while True:
                while i < n and sql[i] != "'": i += 2 if escapes and sql[i] == '\\' else 1
                i += 1
                if sql[i:i + 1] == "'": i += 1; continue                   # a doubled quote
                more = re.compile(r"[ \t\f\v]*(--[^\n\r]*)?[\n\r](\s|--[^\n\r]*[\n\r])*'").match(sql, i)       # a string goes on after a line break
                if not more: break
                i = more.end()
        elif tag: i = sql.find(tag[0], tag.end()); i = n if i < 0 else i + len(tag[0])
        elif m and m[0] in 'uU' and sql.startswith('&"', i + 1): return True
        elif m: i = m.end()
        elif ch == '"':
            end = re.compile(r'"((?:[^"]|"")*)"?').match(sql, i); i = end.end()
            if re.search(r'[\[\]{}\\\x00-\x1f]', end[1]): return True
        else: i += 1
    return False

# ---- what we know ----------------------------------------------------------------------------------------------------
# Every kind of node that may appear, with every label it may have, collected from PostgreSQL 15 to 19. Another kind or another label means that
# the server knows something that we do not.
NODES = {line.split(':')[0]: set(line.split(':')[1].split()) for line in '''
AGGREF: aggargtypes aggcollid aggdirectargs aggdistinct aggfilter aggfnoid aggkind agglevelsup aggno aggorder aggpresorted aggsplit aggstar aggtransno aggtranstype aggtype aggvariadic args inputcollid location
ALIAS: aliasname colnames
ARRAYCOERCEEXPR: arg coerceformat elemexpr location resultcollid resulttype resulttypmod
ARRAYEXPR: array_collid array_typeid element_typeid elements list_end list_start location multidims
BOOLEANTEST: arg booltesttype location
BOOLEXPR: args boolop location
CASEEXPR: arg args casecollid casetype defresult location
CASETESTEXPR: collation typeId typeMod
CASEWHEN: expr location result
COALESCEEXPR: args coalescecollid coalescetype location
COERCETODOMAIN: arg coercionformat location resultcollid resulttype resulttypmod
COERCEVIAIO: arg coerceformat location resultcollid resulttype
COLLATEEXPR: arg collOid location
COMMONTABLEEXPR: aliascolnames ctecolcollations ctecolnames ctecoltypes ctecoltypmods ctematerialized ctename ctequery cterecursive cterefcount cycle_clause location search_clause
CONST: constbyval constcollid constisnull constlen consttype consttypmod constvalue location
CONVERTROWTYPEEXPR: arg convertformat location resulttype
CTECYCLECLAUSE: cycle_col_list cycle_mark_collation cycle_mark_column cycle_mark_default cycle_mark_neop cycle_mark_type cycle_mark_typmod cycle_mark_value cycle_path_column location
CTESEARCHCLAUSE: location search_breadth_first search_col_list search_seq_column
DISTINCTEXPR: args inputcollid location opcollid opfuncid opno opresulttype opretset
FIELDSELECT: arg fieldnum resultcollid resulttype resulttypmod
FROMEXPR: fromlist quals
FUNCEXPR: args funccollid funcformat funcid funcresulttype funcretset funcvariadic inputcollid location
GROUPINGFUNC: agglevelsup args cols location refs
GROUPINGSET: content kind location
INFERENCEELEM: expr infercollid inferopclass
JOINEXPR: alias isNatural join_using_alias jointype larg quals rarg rtindex usingClause
JSONBEHAVIOR: btype coerce expr location
JSONCONSTRUCTOREXPR: absent_on_null args coercion format func location orig_query returning type unique
JSONEXPR: collation column_name format formatted_expr location omit_quotes on_empty on_error op passing_names passing_values path_spec returning use_io_coercion use_json_coercion wrapper
JSONFORMAT: encoding format_type location
JSONISPREDICATE: expr exprBaseType format item_type location unique_keys
JSONRETURNING: format typid typmod
JSONTABLEPATH: name value
JSONTABLEPATHSCAN: child colMax colMin errorOnError path
JSONTABLESIBLINGJOIN: lplan rplan
JSONVALUEEXPR: format formatted_expr raw_expr
MERGEACTION: commandType matchKind matched override qual targetList updateColnos
MINMAXEXPR: args inputcollid location minmaxcollid minmaxtype op
NAMEDARGEXPR: arg argnumber location name
NEXTVALUEEXPR: seqid typeId
NULLIFEXPR: args inputcollid location opcollid opfuncid opno opresulttype opretset
NULLTEST: arg argisrow location nulltesttype
ONCONFLICTEXPR: action arbiterElems arbiterWhere constraint exclRelIndex exclRelTlist lockStrength onConflictSet onConflictWhere
OPEXPR: args inputcollid location opcollid opfuncid opno opresulttype opretset
PARAM: location paramcollid paramid paramkind paramtype paramtypmod
QUERY: canSetTag commandType constraintDeps cteList distinctClause groupClause groupDistinct groupingSets hasAggs hasDistinctOn hasForUpdate hasGroupRTE hasModifyingCTE hasRecursive hasRowSecurity hasSubLinks hasTargetSRFs hasWindowFuncs havingQual isReturn jointree limitCount limitOffset limitOption mergeActionList mergeJoinCondition mergeTargetRelation mergeUseOuterJoin onConflict override querySource resultRelation returningList returningNewAlias returningOldAlias rowMarks rtable rteperminfos setOperations sortClause stmt_len stmt_location targetList utilityStmt windowClause withCheckOptions
RANGETBLENTRY: alias checkAsUser colcollations coltypes coltypmods ctelevelsup ctename eref extraUpdatedCols funcordinality functions groupexprs inFromCl inh insertedCols join_using_alias joinaliasvars joinleftcols joinmergedcols joinrightcols jointype lateral perminfoindex relid relkind rellockmode requiredPerms rtekind securityQuals security_barrier selectedCols self_reference subquery tablefunc tablesample updatedCols values_lists
RANGETBLFUNCTION: funccolcollations funccolcount funccolnames funccoltypes funccoltypmods funcexpr funcparams
RANGETBLREF: rtindex
RELABELTYPE: arg location relabelformat resultcollid resulttype resulttypmod
ROWCOMPAREEXPR: cmptype inputcollids largs opfamilies opnos rargs rctype
ROWMARKCLAUSE: pushedDown rti strength waitPolicy
ROWEXPR: args colnames location row_format row_typeid
RTEPERMISSIONINFO: checkAsUser inh insertedCols relid requiredPerms selectedCols updatedCols
SCALARARRAYOPEXPR: args hashfuncid inputcollid location negfuncid opfuncid opno useOr
SETOPERATIONSTMT: all colCollations colTypes colTypmods groupClauses larg op rarg
SORTGROUPCLAUSE: eqop hashable nulls_first reverse_sort sortop tleSortGroupRef
SQLVALUEFUNCTION: location op type typmod
SUBLINK: location operName subLinkId subLinkType subselect testexpr
SUBSCRIPTINGREF: refassgnexpr refcollid refcontainertype refelemtype refexpr reflowerindexpr refrestype reftypmod refupperindexpr
TABLEFUNC: colcollations coldefexprs colexprs colnames coltypes coltypmods colvalexprs docexpr functype location notnulls ns_names ns_uris ordinalitycol passingvalexprs plan rowexpr
TABLESAMPLECLAUSE: args repeatable tsmhandler
TARGETENTRY: expr resjunk resname resno resorigcol resorigtbl ressortgroupref
VAR: location varattno varattnosyn varcollid varlevelsup varno varnosyn varnullingrels varreturningtype vartype vartypmod
WINDOWCLAUSE: copiedOrder endInRangeFunc endOffset frameOptions inRangeAsc inRangeColl inRangeNullsFirst name orderClause partitionClause refname runCondition startInRangeFunc startOffset winref
WINDOWFUNC: aggfilter args ignore_nulls inputcollid location runCondition winagg wincollid winfnoid winref winstar wintype
WITHCHECKOPTION: cascaded kind polname qual relname
'''.strip().split('\n')}
STRUCTURE = {'TARGETENTRY', 'RANGETBLFUNCTION', 'RELABELTYPE'}                               # pass a value on and do nothing with it
CHOOSES = {'CASEEXPR', 'CASEWHEN', 'COALESCEEXPR', 'ARRAYEXPR', 'ROWEXPR', 'NAMEDARGEXPR', 'COLLATEEXPR'}
READ_KINDS = {'r', 'p', 'm', 'v', 'S'}
SETTINGS = {b'timezone', b'datestyle', b'search_path', b'statement_timeout', b'lock_timeout', b'work_mem', b'server_version', b'server_version_num', b'transaction_isolation', b'default_transaction_read_only', b'max_connections', b'server_encoding', b'client_encoding'}
TYPE = ('vartype', 'consttype', 'paramtype', 'funcresulttype', 'opresulttype', 'resulttype', 'aggtype', 'wintype', 'casetype', 'coalescetype', 'minmaxtype', 'array_typeid', 'row_typeid', 'refrestype')

# Built-in functions over JSON, operators included. Everything else that gets a JSON value may read any key of it.
JSON, TEXT, SIMPLE = {114, 3802}, {19, 25, 1042, 1043}, {16, 20, 21, 23, 700, 701, 1700, 1082, 1083, 1114, 1184, 1186, 1266, 2950}
BY_KEY = {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('object_field', 'object_field_text', 'extract_path', 'extract_path_text', 'exists', 'exists_any', 'exists_all', 'contains', 'contained', 'delete')}
WHOLE = {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('array_element', 'array_element_text', 'array_elements', 'array_elements_text', 'agg', 'build_object', 'build_array', 'strip_nulls', 'pretty', 'concat', 'object_agg')} | {'to_json', 'to_jsonb', 'row_to_json', 'array_to_json', 'array_agg'}
NO_VALUE = {'json_typeof', 'jsonb_typeof', 'json_array_length', 'jsonb_array_length', 'json_object_keys', 'jsonb_object_keys', 'count'}
EQUAL, NUMBER = {'texteq', 'textne'}, {'bool', 'numeric', 'int2', 'int4', 'int8', 'float4', 'float8'}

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
        self.unknown, self.uses, self.outputs, self.marks, self.relations, self.write, self.fills, self.params = set(), set(), None, None, set(), False, set(), {}

class Catalog:
    """What the walker asks. Filled by statement_tree_cases.py from the same transaction that holds the locks of the Parse."""
    funcs = {}        # oid: (name, harmless, declared stable or immutable)
    opers = {}        # oid: oid of its function
    rels = {}         # oid: (name, harmless, {attno: masked name}, set of all attnos or None for a system catalog judged by our list)
    json = {}         # rel oid: {attno: (column name, 'json' if its type is or contains JSON, 'part' for the text behind a key)}
    jsons = set(JSON) # json, jsonb and every type that contains one
    generated = {}    # rel oid: [(generated column, a column it is made from)]
    own = set()       # types that bring code of the user's own: a domain's check, a default operator class; and every type that contains one
    cast = set()      # the same for a cast to JSON, which to_json() and its relatives look up
    strange = set()   # base types that do not come from PostgreSQL or a reviewed extension: even showing a value runs unknown code
    def key(self, data, anywhere): return None        # the first masked key name in the bytes of a constant

# ---- walking ---------------------------------------------------------------------------------------------------------
# A taint is a set of (column, kind). plain: the value itself. made: something computed from it. json: a JSON value that may hold masked
# keys. part: text that may be such a JSON value, for example behind a harmless key. Both are searched for masked keys when they leave. odd: the result of something unknown. own: of a type with code of the user's own.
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
        if n[''] == 'SUBLINK' and n['subLinkType'] == '6': return -1         # an array of something
        if n[''] == 'SUBLINK' and n['subLinkType'] == '4':
            first = [t for t in lst(n['subselect'].get('targetList')) if t['resjunk'] != 'true']; return self.type_of(first[0]) if first else 0
        return next((num(n[k]) for k in TYPE if k in n), 0)

    def code(self, n):
        """Checks one node by itself. False if anything in it is not known."""
        t, ok = n[''], True
        for key in ('funcid', 'aggfnoid', 'winfnoid', 'startInRangeFunc', 'endInRangeFunc', 'tsmhandler'):
            if num(n.get(key)): ok &= self.func(num(n[key]))
        for key in ('opno', 'eqop', 'sortop'):
            if num(n.get(key)): ok &= self.oper(num(n[key]))
        if t == 'ROWCOMPAREEXPR':
            for o in lst(n.get('opnos'))[1:]: ok &= self.oper(num(o))
        # Turning something into a type with code of the user's own runs that code. What else may be done with its values is in `expr`.
        makes = [n.get(k) for k in ('consttype', 'paramtype', 'funcresulttype', 'typid')]
        makes += lst(n.get('funccoltypes')) + (lst(n.get('coltypes')) if t == 'TABLEFUNC' else [])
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
        if isinstance(n, list):                                            # hidden entries first: `SET (a, b) = (SELECT …)` keeps its subquery in one
            return set().union(*[self.expr(x, scopes) for x in sorted(n, key=lambda x: not isinstance(x, dict) or x.get('resjunk') != 'true')])
        if not isinstance(n, dict): return set()
        self.work += 1
        if self.work > WORK: raise NotUnderstood('too much')
        ok = self.code(n); out = self.value(n, scopes)
        # Computing something from a masked value is a use, also when nobody looks at the result: it can fail, or return no row.
        if n[''] not in STRUCTURE | {'VAR', 'SUBLINK'}: self.use({(c, k) for c, k in out if k == 'made'})
        if OWN in out and n[''] not in STRUCTURE | CHOOSES | {'VAR', 'SUBLINK', 'NULLTEST', 'FIELDSELECT'}: self.unknown('a type with code of its own')     # comparing, sorting, JSON
        if CAST in out and n[''] not in STRUCTURE | CHOOSES and (self.type_of(n) in JSON or n[''].startswith('JSON')): self.unknown('a type with its own cast to JSON')
        if n[''] in ('RELABELTYPE', 'NULLTEST', 'FIELDSELECT'): out = out - {OWN}
        if n[''] in ('COERCEVIAIO', 'OPEXPR', 'SCALARARRAYOPEXPR'): out = out - {CAST}
        typ = self.type_of(n); out = out | ({OWN} if typ in self.cat.own else set()) | ({CAST} if typ in self.cat.cast else set())
        if not ok and not self.counts(n): out = out | {ODD}
        self.last[id(n)] = out
        return out

    def counts(self, n):
        """The next number of a sequence is not for a read, but the number itself says nothing about anybody."""
        return n[''] == 'NEXTVALUEEXPR' or n[''] == 'FUNCEXPR' and num(n['funcid']) < 16384 and self.cat.funcs.get(num(n['funcid']), ('',))[0] == 'nextval'

    def value(self, n, scopes):
        t = n['']
        if t == 'VAR': return self.var(n, scopes)
        if t in ('OPEXPR', 'SCALARARRAYOPEXPR'): self.compared(n, scopes)
        if t == 'PARAM' and n.get('paramkind') == '0' and id(n) not in self.seen: self.f.params.setdefault(num(n['paramid']), set()).add('other')
        if t == 'PARAM' and n.get('paramkind') == '3': return set(scopes[-1]['multi'].get(num(n['paramid']), {ODD}))
        if t in ('CONST', 'PARAM', 'CASETESTEXPR'): return set()
        if t == 'SUBLINK':
            sub = self.query(n['subselect'], scopes); out = set().union(*sub.values()) if sub else set()
            test = self.expr(n.get('testexpr'), scopes)
            if n['subLinkType'] == '5': scopes[-1]['multi'].update({num(n['subLinkId']) << 16 | i: x for i, x in sub.items()}); return set()
            if n['subLinkType'] == '0': return set()                         # EXISTS: only whether there is a row
            if n['subLinkType'] in ('4', '6'): return out                    # scalar or array subquery
            tests = [n['testexpr']]                                          # = ANY compares for equality, < ANY does not
            while any(o[''] == 'BOOLEXPR' for o in tests): tests = [a for o in tests for a in (lst(o['args']) if o[''] == 'BOOLEXPR' else [o])]
            equal = all(o[''] == 'OPEXPR' and self.cat.funcs.get(self.cat.opers.get(num(o['opno']), 0), ('',))[0] in EQUAL for o in tests)
            out = {(c + '.*', 'made') if k == 'part' and not equal else (c, k) for c, k in self.made(out | test)}; self.use(out)
            if OWN in out: self.unknown('a type with code of its own')
            return out
        kids = [self.expr(v, scopes) for k, v in n.items() if k and isinstance(v, (dict, list))]
        out = set().union(*kids) if kids else set()
        reads = t == 'COERCEVIAIO' and self.type_of(n) in self.cat.jsons or t == 'JSONVALUEEXPR' or t == 'JSONCONSTRUCTOREXPR' and n['func'] == '<>' and len(lst(n['args'])) == 1
        if reads and not any(k in ('json', 'part') for _, k in out) and any(x[''] == 'VAR' for x in self.nodes(n)): out = out | {('JSON in a text', 'json')}
        if t == 'WINDOWFUNC': out |= scopes[-1]['window'].get(n['winref'], set())                  # rank() shows the order of what it sorts by
        if t == 'FUNCEXPR' and self.cat.funcs.get(num(n['funcid']), ('',))[0] == 'current_setting' and num(n['funcid']) < 16384:
            a = n['args'][0]
            if a[''] != 'CONST' or a.get('bytes', b'')[4:].lower() not in SETTINGS: self.unknown('a setting'); out |= {ODD}
        if t in STRUCTURE: return out
        return self.made(out) if t in CHOOSES else self.through(n, self.made(out))

    def carry(self, inside, typ):
        """What a piece taken out of a JSON value is, by its type."""
        return set() if typ in SIMPLE else {(c, 'part' if typ in TEXT else 'json') for c in inside}

    def through(self, n, out):
        """What a function or operator makes of JSON values. An allow list: anything else counts as reading every key."""
        oid = num(n.get('funcid')) or num(n.get('aggfnoid')) or num(n.get('winfnoid')) or self.cat.opers.get(num(n.get('opno')), 0)
        name = self.cat.funcs.get(oid, ('',))[0] if 0 < oid < 16384 else ''; typ = self.type_of(n)
        inside, text = ({c for c, k in out if k in kinds} for kinds in (('json', 'part'), ('part',))); rest = {(c, k) for c, k in out if k not in ('json', 'part')}
        every = rest | {(c + '.*', 'made') for c in inside}
        if name in BY_KEY:
            args = [a for a in self.flat(n['args']) if not any(k in ('json', 'part') for _, k in self.last.get(id(a), ()))]       # without the JSON value itself
            for a in args if inside else args[1:]:
                if a[''] != 'CONST':
                    if inside: return every                                                            # the key is only known while it runs
                    continue
                found = self.cat.key(a.get('bytes', b''), num(a['consttype']) in JSON)                 # jsonb stores keys and values without a gap
                if found: return rest | {(f'{c}.{found}', 'made') for c in inside or {'JSON'}}
            return rest | self.carry(inside, typ)
        if not inside or n[''] == 'NULLTEST' or name in NO_VALUE: return rest
        if n[''] in ('COERCEVIAIO', 'FIELDSELECT') or n[''] == 'NULLIFEXPR' and name in EQUAL or name in NUMBER and not text or name in WHOLE and not text: return rest | self.carry(inside, typ)
        if name in EQUAL and n[''] in ('OPEXPR', 'SCALARARRAYOPEXPR', 'DISTINCTEXPR'): return rest     # equal or not: the value would have to be known already
        return every
    def leaves(self, taint, typ):
        """A JSON value in a type that is not JSON, such as an array, cannot be searched for keys, so it is masked as a whole."""
        return {(c + '.*', 'plain') if k == 'json' and typ not in JSON or k == 'part' and typ not in TEXT else (c, k) for c, k in taint}
    def flat(self, v):
        for x in lst(v):
            while isinstance(x, dict) and x[''] == 'RELABELTYPE': x = x['arg']
            if isinstance(x, dict) and x[''] == 'ARRAYEXPR': yield from self.flat(x.get('elements'))
            elif isinstance(x, dict): yield x

    def compared(self, n, scopes):
        """Remembers a value that is compared directly with one column."""
        args = lst(n.get('args'))
        if len(args) != 2 or n[''] == 'OPEXPR' and num(n.get('opresulttype')) != 16: return
        for a, b in (args, args[::-1]):
            while isinstance(a, dict) and a[''] == 'RELABELTYPE': a = a['arg']
            if not isinstance(a, dict) or a[''] != 'VAR' or num(a['vartype']) in JSON or num(a['varlevelsup']) >= len(scopes): continue
            q = scopes[-1 - num(a['varlevelsup'])]; rel = q['rel'][num(a['varno']) - 1] if 0 < num(a['varno']) <= len(q['rt']) else 0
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
        self.code(n)
        if n['commandType'] not in ('1', '2', '3', '4', '5'): self.unknown('a statement that is no query'); return {}
        scope = {'rt': [], 'rel': [], 'cte': {}, 'window': {}, 'multi': {}}; scopes = outer + [scope]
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
        refs, sorts = set(), {num(c['tleSortGroupRef']) for c in lst(n.get('sortClause'))}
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
        for te in sorted(lst(n.get('targetList')), key=lambda t: t['resjunk'] != 'true'):
            taint, ref = self.expr(te, scopes), num(te.get('ressortgroupref'))
            if both is not None: taint = taint | both.get(num(te['resno']), set())       # the target list itself only names the first branch
            if ref and ref in refs:
                self.use(taint)
                if ref in sorts: self.use({(c + '.*', 'made') for c, k in taint if k == 'part'})               # an order shows more than equality
                if OWN in taint: self.unknown('a type with code of its own')
            if te['resjunk'] != 'true': result[num(te['resno'])] = taint
            else: self.use(taint)
        write = n.get('commandType') != '1'; at, other = num(n.get('resultRelation')) - 1, num(conflict.get('exclRelIndex')) - 1
        if write and at < 0: raise NotUnderstood('a write without a table')
        if write: self.fill(n.get('targetList'), scopes, at, other)        # `excluded` holds what the INSERT brought
        for key in ('havingQual', 'limitOffset', 'limitCount', 'mergeJoinCondition', 'withCheckOptions'): self.use(self.expr(n.get(key), scopes))
        for part in lst(n.get('mergeActionList')) + [conflict] * bool(conflict):                                    # what they fill is no use, see `fill`
            self.code(part)
            for key, x in part.items():
                if key not in ('', 'targetList', 'onConflictSet'): self.use(self.expr(x, scopes))
        if not write: return result
        for more in [a.get('targetList') for a in lst(n.get('mergeActionList'))] + [conflict.get('onConflictSet')]: self.fill(more, scopes, at)
        return {num(te['resno']): self.expr(te, scopes) for te in lst(n.get('returningList')) if te['resjunk'] != 'true'}

    def fill(self, entries, scopes, at, other=-1):
        """A write: what ends up in which column, and in the columns generated from it. `RETURNING` then shows it under that name."""
        rel = scopes[-1]['rel'][at]
        for te in sorted(lst(entries), key=lambda t: t['resjunk'] != 'true'):                # a hidden one can hold the values of the others
            taint = {(c, 'plain' if k == 'made' else k) for c, k in self.leaves(self.expr(te['expr'], scopes), self.type_of(te)) if k in ('plain', 'made', 'json', 'part', 'odd')}
            if te['resjunk'] == 'true' or not taint: continue
            for a in [num(te['resno'])] + [g for g, source in self.cat.generated.get(rel, ()) if source == num(te['resno'])]:
                self.f.fills |= {(rel, a, c, k) for c, k in taint if k != 'json'}                    # a JSON column has its own masked keys
                for entry in (at, other) if other >= 0 else (at,): scopes[-1]['rt'][entry][a] = scopes[-1]['rt'][entry].at(a) | taint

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

    def union(self, n, scopes):                                            # parts may be compared for equality
        self.code(n)
        if n[''] == 'RANGETBLREF' and not num(n['rtindex']): raise NotUnderstood('a UNION of nothing')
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
            if r.get('relkind') not in READ_KINDS and not (excluded and r.get('relkind') == 'c'): self.f.relations.add(rel); self.unknown(f"relation kind {r.get('relkind')}"); return Columns(rest={ODD})
            if isinstance(r.get('tablesample'), dict): self.use(self.expr(r['tablesample'], scopes))
            return self.relation(rel)
        if kind == '1':
            view, inner = rel, lst(r['subquery'].get('rtable'))
            if not view:                                                   # up to 15 the view hides in the entry "old"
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
        cols = {a: {(f'{name}.{c}', k)} for a, (c, k) in self.cat.json.get(oid, {}).items()} | {a: {(c, 'plain')} for a, c in masked.items()}
        if known is None: return Columns(cols)
        return Columns({a: cols.get(a, set()) for a in known} | {a: set() for a in range(-7, 0)}, {ODD})          # a column that was not read is unknown

def analyse(trees, cat):
    w = Walk(cat)
    try:
        if len(trees) != 1: raise NotUnderstood('no tree, or more than one')
        queries = parse(trees[0])
        for q in queries:
            out = w.query(q, [])
            if q.get('canSetTag') == 'true':
                kind = lambda t: next((k for k in ('odd', 'made', 'plain', 'json', 'part') if any(x == k for _, x in t)), 'clean')
                types = {num(te['resno']): w.type_of(te) for te in lst(q['targetList' if q['commandType'] == '1' else 'returningList'])}
                out = {i: w.leaves(t, types.get(i, 0)) for i, t in out.items()}
                if sorted(out) != list(range(1, len(out) + 1)): raise NotUnderstood('columns without a place')
                w.f.marks = [t for _, t in sorted(out.items())]
                w.f.outputs = [(kind(t) + ' ' + ','.join(sorted({c for c, _ in t}))).strip() for _, t in sorted(out.items())]
                if any(ODD in t for t in out.values()): w.unknown('a column we could not follow')
        for used in w.f.params.values():                                   # a table that is named, and from which nothing is read
            if any(u != 'other' and u[0] not in w.f.relations for u in used): used.add('other')
    except Exception as e:                                                 # whatever goes wrong means: not known
        w.f.unknown.add(f'tree: {type(e).__name__} {e}'); w.f.outputs = w.f.marks = None
    return w.f
