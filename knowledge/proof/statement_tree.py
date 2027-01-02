"""Proof for ADR 3 and 4: PostgreSQL's own resolved statement tree decides what a statement touches.

Given the text that the server sends for `debug_print_rewritten`, and facts about the objects in it, report
  unknown   what we cannot vouch for (then the statement is not a read)
  write     it changes something
  uses      masked columns used in any other way than as a plain output
  outputs   per result column: clean, plain (masked column), made (computed from one), json or part (JSON, mask its keys), odd (from something unknown)
  fills     for a write: which columns receive a masked value, or something made from it
  params    which columns each parameter value is compared with
Not product code. The Rust version must agree with it on every case in statement_tree_cases.py.

Four habits to keep in the port: every lookup that fails means "not known", never "fine"; a walk that goes too deep or too long
ends as "not known"; nothing is decided by a name that the statement can choose; and a node that nobody has looked at is not known either.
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
    """The queries of a statement."""
    tree = parse_expression(text)
    if not isinstance(tree, list) or not tree or any(not isinstance(q, dict) or q[''] != 'QUERY' for q in tree): raise NotUnderstood('rest')
    return tree

def parse_expression(text):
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
    if i != len(toks): raise NotUnderstood('rest')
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
# Behind each label stands what it is, unless it holds an expression or a query, which the walk below looks into. Nothing is skipped in silence: a node
# that nobody has looked at makes a statement not known, and so does a word where a node belongs.
ROLES = {
    'function': 'the number of a function, which has to be known',
    'operator': 'the same for the function behind an operator',
    'makes': 'a type of which a value is made here. That runs code of the type',
    'type': 'the type of a value that was made before. It sticks to the value',
    'collation': 'what counts as equal',
    'value': 'read by the walk, by its name',
    # The rest says nothing that matters here:
    'place': 'where it stands in the text',
    'name': 'a name, and nothing goes by those that a statement can choose',
    'form': 'one of several forms, and they all count alike',
    'twin': 'the same once more: another label says it, or the values in the node do',
    'length': 'what cuts a value to a length is a function of its own, or a cast that counts as reading all of it',
    'rights': 'what the server checks by itself',
    'plan': 'empty, because nothing is planned yet',
    'write': 'only a write has it, and that asks in any case',
}
LABELS = {line.split(':')[0]: dict((*x.split('/'), 'inside')[:2] for x in line.split(':')[1].split()) for line in '''
AGGREF: aggargtypes/twin aggcollid/collation aggdirectargs aggdistinct aggfilter aggfnoid/function aggkind/form agglevelsup/form aggno/plan aggorder aggpresorted/plan aggsplit/plan aggstar/form aggtransno/plan aggtranstype/plan aggtype/type aggvariadic/form args inputcollid/collation location/place
ALIAS: aliasname/name colnames/name
ARRAYCOERCEEXPR: arg coerceformat/form elemexpr location/place resultcollid/collation resulttype/makes resulttypmod/length
ARRAYEXPR: array_collid/collation array_typeid/type element_typeid/twin elements list_end/place list_start/place location/place multidims/form
BOOLEANTEST: arg booltesttype/form location/place
BOOLEXPR: args boolop/form location/place
CASEEXPR: arg args casecollid/collation casetype/type defresult location/place
CASETESTEXPR: collation/collation typeId/type typeMod/length
CASEWHEN: expr location/place result
COALESCEEXPR: args coalescecollid/collation coalescetype/type location/place
COERCETODOMAIN: arg coercionformat/form location/place resultcollid/collation resulttype/makes resulttypmod/length
COERCEVIAIO: arg coerceformat/form location/place resultcollid/collation resulttype/makes
COLLATEEXPR: arg collOid/collation location/place
COMMONTABLEEXPR: aliascolnames/name ctecolcollations/twin ctecolnames/name ctecoltypes/twin ctecoltypmods/length ctematerialized/form ctename/value ctequery cterecursive/value cterefcount/twin cycle_clause location/place search_clause
CONST: constbyval/form constcollid/collation constisnull/twin constlen/value consttype/makes consttypmod/length constvalue/value location/place
CONVERTROWTYPEEXPR: arg convertformat/form location/place resulttype/makes
CTECYCLECLAUSE: cycle_col_list/name cycle_mark_collation/twin cycle_mark_column/name cycle_mark_default cycle_mark_neop/operator cycle_mark_type/twin cycle_mark_typmod/length cycle_mark_value cycle_path_column/name location/place
CTESEARCHCLAUSE: location/place search_breadth_first/form search_col_list/name search_seq_column/name
DISTINCTEXPR: args inputcollid/collation location/place opcollid/collation opfuncid/function opno/operator opresulttype/type opretset/form
FIELDSELECT: arg fieldnum/form resultcollid/collation resulttype/type resulttypmod/length
FROMEXPR: fromlist quals
FUNCEXPR: args funccollid/collation funcformat/form funcid/function funcresulttype/makes funcretset/form funcvariadic/form inputcollid/collation location/place
GROUPINGFUNC: agglevelsup/form args cols/plan location/place refs/twin
GROUPINGSET: content/value kind/form location/place
INFERENCEELEM: expr infercollid/write inferopclass/write
JOINEXPR: alias/name isNatural/twin join_using_alias/name jointype/form larg quals rarg rtindex/twin usingClause/twin
JSONBEHAVIOR: btype/form coerce/form expr location/place
JSONCONSTRUCTOREXPR: absent_on_null/form args coercion format func location/place orig_query returning type/form unique/form
JSONEXPR: collation/collation column_name/name format formatted_expr location/place omit_quotes/form on_empty on_error op/form passing_names/name passing_values path_spec returning use_io_coercion/form use_json_coercion/form wrapper/form
JSONFORMAT: encoding/form format_type/form location/place
JSONISPREDICATE: expr exprBaseType/twin format item_type/form location/place unique_keys/form
JSONRETURNING: format typid/makes typmod/length
JSONTABLEPATH: name/name value
JSONTABLEPATHSCAN: child colMax/form colMin/form errorOnError/form path
JSONTABLESIBLINGJOIN: lplan rplan
JSONVALUEEXPR: format formatted_expr raw_expr
MERGEACTION: commandType/write matchKind/write matched/write override/write qual targetList updateColnos/write
MINMAXEXPR: args inputcollid/collation location/place minmaxcollid/collation minmaxtype/type op/form
NAMEDARGEXPR: arg argnumber/form location/place name/name
NEXTVALUEEXPR: seqid/form typeId/type
NULLIFEXPR: args inputcollid/collation location/place opcollid/collation opfuncid/function opno/operator opresulttype/type opretset/form
NULLTEST: arg argisrow/form location/place nulltesttype/form
ONCONFLICTEXPR: action/write arbiterElems arbiterWhere constraint/write exclRelIndex/value exclRelTlist lockStrength/write onConflictSet onConflictWhere
OPEXPR: args inputcollid/collation location/place opcollid/collation opfuncid/function opno/operator opresulttype/type opretset/form
PARAM: location/place paramcollid/collation paramid/value paramkind/value paramtype/makes paramtypmod/length
QUERY: canSetTag/value commandType/value constraintDeps/form cteList distinctClause groupClause groupDistinct/form groupingSets hasAggs/twin hasDistinctOn/value hasForUpdate/value hasGroupRTE/twin hasModifyingCTE/twin hasRecursive/twin hasRowSecurity/twin hasSubLinks/twin hasTargetSRFs/twin hasWindowFuncs/twin havingQual isReturn/form jointree limitCount limitOffset limitOption/form mergeActionList mergeJoinCondition mergeTargetRelation/write mergeUseOuterJoin/write onConflict override/write querySource/form resultRelation/value returningList returningNewAlias/name returningOldAlias/name rowMarks rtable rteperminfos setOperations sortClause stmt_len/place stmt_location/place targetList utilityStmt windowClause withCheckOptions
RANGETBLENTRY: alias/name checkAsUser/rights colcollations/twin coltypes/twin coltypmods/length ctelevelsup/value ctename/value eref/name extraUpdatedCols/write funcordinality/form functions groupexprs inFromCl/value inh/form insertedCols/rights join_using_alias/name joinaliasvars joinleftcols/twin joinmergedcols/twin joinrightcols/twin jointype/form lateral/form perminfoindex/rights relid/value relkind/value rellockmode/form requiredPerms/rights rtekind/value securityQuals security_barrier/form selectedCols/rights self_reference/twin subquery tablefunc tablesample updatedCols/rights values_lists
RANGETBLFUNCTION: funccolcollations/twin funccolcount/twin funccolnames/name funccoltypes/makes funccoltypmods/length funcexpr funcparams/plan
RANGETBLREF: rtindex/value
RELABELTYPE: arg location/place relabelformat/form resultcollid/collation resulttype/type resulttypmod/length
ROWCOMPAREEXPR: cmptype/form inputcollids/collation largs opfamilies/twin opnos/operator rargs rctype/form
ROWMARKCLAUSE: pushedDown/form rti/form strength/form waitPolicy/form
ROWEXPR: args colnames/name location/place row_format/form row_typeid/type
RTEPERMISSIONINFO: checkAsUser/rights inh/rights insertedCols/rights relid/rights requiredPerms/rights selectedCols/rights updatedCols/rights
SCALARARRAYOPEXPR: args hashfuncid/plan inputcollid/collation location/place negfuncid/plan opfuncid/function opno/operator useOr/form
SETOPERATIONSTMT: all/value colCollations/collation colTypes/twin colTypmods/length groupClauses larg op/value rarg
SORTGROUPCLAUSE: eqop/operator hashable/form nulls_first/form reverse_sort/form sortop/operator tleSortGroupRef/value
SQLVALUEFUNCTION: location/place op/form type/type typmod/length
SUBLINK: location/place operName/name subLinkId/value subLinkType/value subselect testexpr
SUBSCRIPTINGREF: refassgnexpr refcollid/collation refcontainertype/twin refelemtype/twin refexpr reflowerindexpr refrestype/type reftypmod/length refupperindexpr
TABLEFUNC: colcollations/twin coldefexprs colexprs colnames/name coltypes/makes coltypmods/length colvalexprs docexpr functype/form location/place notnulls/form ns_names/name ns_uris ordinalitycol/form passingvalexprs plan rowexpr
TABLESAMPLECLAUSE: args repeatable tsmhandler/function
TARGETENTRY: expr resjunk/value resname/name resno/value resorigcol/twin resorigtbl/twin ressortgroupref/value
VAR: location/place varattno/value varattnosyn/name varcollid/collation varlevelsup/value varno/value varnosyn/name varnullingrels/form varreturningtype/form vartype/type vartypmod/length
WINDOWCLAUSE: copiedOrder/twin endInRangeFunc/function endOffset frameOptions/form inRangeAsc/form inRangeColl/form inRangeNullsFirst/form name/name orderClause partitionClause refname/name runCondition/plan startInRangeFunc/function startOffset winref/value
WINDOWFUNC: aggfilter args ignore_nulls/form inputcollid/collation location/place runCondition/plan winagg/form wincollid/collation winfnoid/function winref/value winstar/form wintype/type
WITHCHECKOPTION: cascaded/write kind/write polname/name qual relname/name
'''.strip().split('\n')}
NODES = {kind: set(labels) for kind, labels in LABELS.items()}
STRUCTURE = {'TARGETENTRY', 'RANGETBLFUNCTION', 'RELABELTYPE'}                               # pass a value on and do nothing with it
PARTS = {'QUERY', 'RANGETBLENTRY', 'RTEPERMISSIONINFO', 'RANGETBLREF', 'FROMEXPR', 'JOINEXPR', 'COMMONTABLEEXPR', 'CTESEARCHCLAUSE', 'CTECYCLECLAUSE', 'SETOPERATIONSTMT', 'ROWMARKCLAUSE', 'WINDOWCLAUSE', 'GROUPINGSET'}   # of a query, each with a place of its own
CHOOSES = {'CASEEXPR', 'CASEWHEN', 'COALESCEEXPR', 'ARRAYEXPR', 'ROWEXPR', 'NAMEDARGEXPR', 'COLLATEEXPR'}
HANDS_ON = {'COERCEVIAIO', 'FIELDSELECT', 'NULLIFEXPR', 'SUBSCRIPTINGREF', 'MINMAXEXPR', 'COERCETODOMAIN', 'CONVERTROWTYPEEXPR', 'JSONVALUEEXPR'}   # its value is one that went in, or a part of it
READ_KINDS = {'r', 'p', 'm', 'v', 'S'}
SETTINGS = {b'timezone', b'datestyle', b'search_path', b'statement_timeout', b'lock_timeout', b'work_mem', b'server_version', b'server_version_num', b'transaction_isolation', b'default_transaction_read_only', b'max_connections', b'server_encoding', b'client_encoding'}
TYPE = ('vartype', 'consttype', 'paramtype', 'funcresulttype', 'opresulttype', 'resulttype', 'aggtype', 'wintype', 'casetype', 'coalescetype', 'minmaxtype', 'array_typeid', 'row_typeid', 'refrestype', 'typeId', 'typid')
TRUTH = {'BOOLEXPR', 'NULLTEST', 'BOOLEANTEST', 'DISTINCTEXPR', 'SCALARARRAYOPEXPR', 'ROWCOMPAREEXPR', 'JSONISPREDICATE'}     # do not say their type, because it is always the same
OPTIONAL = {'startInRangeFunc', 'endInRangeFunc', 'sortop', 'opfuncid', 'cycle_mark_neop'}    # a function or an operator that can be missing

# Built-in functions over JSON, operators included. Everything else that gets a JSON value may read any key of it.
# No value of a SIMPLE type can hold an object: truth, numbers, times, uuid, and the addresses of networks. Nor can one of an enum, or an array, a range or a
# domain of these.
JSON, TEXT = {114, 3802}, {19, 25, 1042, 1043}
SIMPLE = {16, 20, 21, 23, 26, 700, 701, 790, 1700, 1082, 1083, 1114, 1184, 1186, 1266, 2950, 650, 774, 829, 869}
BY_KEY = {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('object_field', 'object_field_text', 'extract_path', 'extract_path_text', 'exists', 'exists_any', 'exists_all', 'contains', 'contained', 'delete')}
# These hand on what they are given, or a piece of it. The others put something new together.
PIECES = {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('array_element', 'array_element_text', 'array_elements', 'array_elements_text', 'strip_nulls', 'pretty', 'concat')}
WHOLE = PIECES | {f'{j}_{f}' for j in ('json', 'jsonb') for f in ('agg', 'build_object', 'build_array', 'object_agg')} | {'to_json', 'to_jsonb', 'row_to_json', 'array_to_json', 'array_agg'}
NO_VALUE = {'json_typeof', 'jsonb_typeof', 'json_array_length', 'jsonb_array_length', 'json_object_keys', 'jsonb_object_keys', 'count'}
BEHIND_KEY = {'json_object_field', 'jsonb_object_field', 'json_extract_path', 'jsonb_extract_path'}
EQUAL, NUMBER = {'texteq', 'textne'}, {'bool', 'numeric', 'int2', 'int4', 'int8', 'float4', 'float8'}
AS_TEXT = JSON | {25, 1043}                                              # a value keeps its keys in these, and they can be found again. `name` cuts, and an array or a row writes them in another way

lst = lambda v: v if isinstance(v, list) else []
num = lambda v: int(v) if isinstance(v, str) and re.fullmatch(r'-?\d+', v) else 0
blank = lambda name: re.sub(r'\\[ \n\t]', r'\\ ', name)          # the wrapping also happens inside names, so a blank and a line break look the same
ODD, OWN, CAST, GUESS = ('something unknown', 'odd'), ('a type', 'own'), ('a type', 'cast'), ('the statement', 'guess')
STAY = ('json', 'part', 'odd', 'own', 'cast', 'guess')                   # kinds that computing does not change
KEYS = ('json', 'part')                                                  # kinds that can hold masked keys

class Columns(dict):
    """{attno: taint} of one source, and what holds for every other column of it."""
    def __init__(self, known=(), rest=frozenset()): super().__init__(known); self.rest = set(rest)
    def at(self, att): return self.get(att, self.rest)
    def all(self): return set().union(*(v for a, v in self.items() if a > 0)) if any(a > 0 for a in self) else set(self.rest)

class Facts:
    def __init__(self):
        self.unknown, self.uses, self.outputs, self.marks, self.relations, self.write, self.fills, self.params = set(), set(), None, None, set(), False, set(), {}
        self.guessed = set()                                             # the columns of the result that are no copy of what an ordinary table holds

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
    filled = set()    # tables that are temporary or unlogged, or have a child that is. Whoever sends the statement can have filled them
    attached = set()  # tables with an index or a partition key that runs a volatile function of somebody's own
    computed = {}     # rel oid: the columns of a materialized view, and the generated ones, that are no copy of what an ordinary table holds
    strange = set()   # base types that do not come from PostgreSQL or a reviewed extension, and every type that contains one: even showing a value runs unknown code
    simple = set(SIMPLE)
    domains = {}      # domain: the type below it
    utf8 = True       # the encoding of the database. In any other, a masked word can have bytes that we do not know
    words = ()        # a key is masked if one of these is in its name
    def key(self, data):
        """The first masked word in a name, or in any of several with other bytes between them."""
        return next((m.decode() for m in re.findall(rb'[a-z_]+', data.lower()) if set(m.decode().split('_')) & set(self.words)), None)

# ---- constants -------------------------------------------------------------------------------------------------------
# A constant is written as the server keeps it. One that can be equal to a value with a masked key is a guess, and one that we cannot read makes the statement not known.
# Only the types in this list are read, because we know where every letter of them stands. In any other, such as a row or a range, an object can hide
# without a sign of it: a `jsonb` has no brackets. So every other constant is a guess, whatever is in it.
LETTERS = {25, 1042, 1043, 114}                                          # text and its kin, and json. They begin with their length, `name` and `unknown` do not
def guesses_in_text(data, cat):
    """A backslash can write a letter in another way, or a whole object once the text is cast."""
    return b'\\' in data or (b'{' in data or b'[' in data) and any(w.encode() in data.lower() for w in cat.words)

def int4(data, at): return int.from_bytes(data[at:at + 4], 'little')

def jsonb_strings(data):
    """[(whether it is a key, text)] of a jsonb, without the length before it. See jsonb.h of the server."""
    head, entries, out = int4(data, 0), [], []
    count, is_object, is_array = head & 0x0fffffff, bool(head & 0x20000000), bool(head & 0x40000000)
    if is_object == is_array or len(data) < 4: raise NotUnderstood('jsonb')
    total = count * 2 if is_object else count; start, end = 4 + 4 * total, 0
    if start > len(data): raise NotUnderstood('jsonb')
    for i in range(total):
        entry = int4(data, 4 + 4 * i); was, end = end, entry & 0x0fffffff if entry & 0x80000000 else end + (entry & 0x0fffffff)
        kind, one = entry >> 28 & 7, data[start + was:start + end]
        if end < was or start + end > len(data) or is_object and i < count and kind != 0: raise NotUnderstood('jsonb')
        if kind == 0: out.append((is_object and i < count, one))
        elif kind == 5: out += jsonb_strings(one[-was % 4:])            # an object or array in it begins at the next full four bytes
        elif kind > 5: raise NotUnderstood('jsonb')
    return out

def array_elements(data):
    """(type, [element]) of an array whose elements have a length before them. See array.h."""
    dims, bitmap, of = int4(data, 4), int4(data, 8), int4(data, 12)
    if not 0 <= dims <= 6 or len(data) < 16 + 8 * dims: raise NotUnderstood('array')
    count, at, out = 1 if dims else 0, bitmap or 16 + 8 * dims, []
    for i in range(dims): count *= int4(data, 16 + 4 * i)
    if bitmap: count = sum(data[16 + 8 * dims + i // 8] >> i % 8 & 1 for i in range(count)) if count <= 8 * len(data) else -1
    while count > len(out):
        at += -at % 4; size = int4(data, at)
        if size & 3 or size < 16 or at + size // 4 > len(data): raise NotUnderstood('array')
        out.append(data[at + 4:at + size // 4]); at += size // 4
    if count < 0: raise NotUnderstood('array')
    return of, out

ARRAYS = {1009, 1015, 3807, 199}                                         # of text, varchar, jsonb and json
def reads_constant(n, cat):
    """(the masked word that is a key in it, whether it is a guess). Keys are only told apart from values in a jsonb."""
    hidden = None, True, []
    def look(typ, data):
        if typ not in LETTERS | {3802}: return hidden
        if typ == 3802:
            inside = jsonb_strings(data)
            return next((k for is_key, x in inside if is_key and (k := cat.key(x))), None), any(cat.key(x) if is_key else guesses_in_text(x, cat) for is_key, x in inside), [x for _, x in inside]
        return cat.key(data), guesses_in_text(data, cat), [data]
    typ, data = num(n['consttype']), n.get('bytes')
    if data is None or typ in cat.simple: return None, False, []
    if typ in (19, 705): return look(25, data)
    if typ not in LETTERS | ARRAYS | {3802}: return hidden
    if int4(data, 0) != len(data) * 4: raise NotUnderstood('the length of a constant')
    if typ not in ARRAYS: return look(typ, data[4:])
    of, elements = array_elements(data); found = [look(of, x) for x in elements]
    return next((k for k, _, _ in found if k), None), any(g for _, g, _ in found), [x for _, _, xs in found for x in xs]

# ---- walking ---------------------------------------------------------------------------------------------------------
def view_of(r):
    """The view that the server has put this subquery in the place of, or 0."""
    inner = lst(r['subquery'].get('rtable'))
    # Up to 15 it hides in the entry "old". Only the server makes such an entry: a plain view that is not in FROM. An alias "old" in the statement is in FROM.
    if not num(r.get('relid')) and inner and inner[0]['rtekind'] == '0' and inner[0].get('inFromCl') != 'true' and inner[0].get('relkind') == 'v': return num(inner[0]['relid'])
    return num(r.get('relid'))

# A taint is a set of (column, kind).
#   plain   the value itself            made   something computed from it
#   json    a JSON value that may hold masked keys
#   part    text that may be such a JSON value, for example behind a harmless key. Both are searched for masked keys when they leave
#   guess   the statement itself made it, and it may hold a masked key. Whoever compares such a value with a `json` or `part` learns what stands there
#   odd     the result of something unknown
#   own     of a type with code of the user's own          cast   of a type that has its own cast to JSON
class Walk:
    def __init__(self, cat, given=()):
        self.cat, self.f, self.policy, self.quiet, self.seen, self.last, self.work = cat, Facts(), False, 0, set(), {}, 0
        self.given = given                                               # the values of $1, $2 …, as texts, and None for one that nobody has told us
        self.looked = set()                                              # every node that the walk has seen
        self.stands = None                                               # what a CASETESTEXPR stands for: the value behind CASE, or the element of an array
        self.paired = set()                                              # every comparison that only asks whether two stored texts are the same
        self.sub = None                                                  # the columns of the subquery that is compared with something

    def unknown(self, what): self.f.unknown.add(what); return False
    def func(self, oid):
        name, ok, steady = self.cat.funcs.get(oid, (f'function {oid}', False, False))
        if name == 'current_setting' and oid < 16384: return True                       # by the name of the setting, see `value`
        return ok or self.policy and steady or self.unknown(f'function {name}')
    def oper(self, oid): return self.func(self.cat.opers.get(oid, -1))

    def simple(self, typ): return typ in self.cat.simple
    def below(self, typ):
        while typ in self.cat.domains: typ = self.cat.domains[typ]
        return typ
    def type_of(self, n):
        if not isinstance(n, dict): return 0
        if n[''] in TRUTH or n[''] == 'SUBLINK' and n['subLinkType'] in ('0', '1', '2', '3'): return 16
        if n[''] == 'SQLVALUEFUNCTION': return num(n['type'])
        if n[''] == 'GROUPINGFUNC': return 23
        if n[''] in ('JSONCONSTRUCTOREXPR', 'JSONEXPR'): n = n['returning']
        if n[''] == 'TARGETENTRY': return self.type_of(n['expr'])
        if n[''] == 'SUBLINK' and n['subLinkType'] == '6': return -1         # an array of something
        if n[''] == 'SUBLINK' and n['subLinkType'] == '4':
            first = [t for t in lst(n['subselect'].get('targetList')) if t['resjunk'] != 'true']; return self.type_of(first[0]) if first else 0
        return next((num(n[k]) for k in TYPE if k in n), 0)

    def code(self, n):
        """Checks one node by itself. False if anything in it is not known."""
        t, ok = n[''], True; self.looked.add(id(n))
        for label, role in LABELS[t].items():
            if label not in n or role not in ('inside', 'function', 'operator', 'makes', 'plan'): continue
            v = n[label]
            if role == 'inside': ok &= not self.word_in(v) or self.unknown('syntax: a word where a part belongs'); continue
            if role == 'plan': ok &= v in ('0', '-1', 'false', '<>', ['b']) or self.unknown('a plan'); continue
            for o in v[1:] if isinstance(v, list) else [v]:                # a list begins with the kind of its numbers
                if isinstance(o, str) and o != '<>' and not re.fullmatch('[0-9]+', o): raise NotUnderstood('number')
                if role == 'makes': ok &= num(o) not in self.cat.own or self.unknown('a type with code of its own')        # making a value of it runs that code
                elif num(o) or label not in OPTIONAL: ok &= self.func(num(o)) if role == 'function' else self.oper(num(o))
        if t == 'VAR' and num(n['vartype']) in self.cat.strange: ok = self.unknown('a type we do not know')
        if t == 'NEXTVALUEEXPR': ok = self.unknown('sequence')
        if t == 'QUERY':
            if n.get('commandType') != '1': self.f.write = True
            if n.get('rowMarks') not in ('<>', None) or n.get('hasForUpdate') == 'true': ok = self.unknown('row lock')
            if n.get('utilityStmt') not in ('<>', None): ok = self.unknown('utility statement')
        return bool(ok)
    def word_in(self, v): return any(map(self.word_in, v)) if isinstance(v, list) else not isinstance(v, dict) and v != '<>'
    def loose(self, n):
        """Somebody's own collation can call two different texts equal. The server's own never do."""
        return any(num(o) >= 16384 for label, role in LABELS[n['']].items() if role == 'collation' for o in (n[label] if isinstance(n.get(label), list) else [n.get(label)]))

    made = staticmethod(lambda taint: {(c, k if k in STAY else 'made') for c, k in taint})
    def use(self, taint):
        if not self.quiet: self.f.uses |= {c + '.*' if k == 'json' else c for c, k in taint if k in ('plain', 'made', 'json')}
    def read(self, taint):
        """Every masked key that can be in a value was read."""
        return {(c + '.*', 'made') if k in KEYS else (c, k) for c, k in taint}
    def grouped(self, taint):
        """Whether two stored values are equal may be seen, and whether one is equal to what the statement made up may not."""
        return self.read(taint) if GUESS in taint or any(k == 'json' for _, k in taint) else taint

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
        if self.simple(typ): out = {(c, k) for c, k in out if k not in KEYS + ('guess',)}
        if not ok and not self.counts(n): out = out | {ODD}
        self.last[id(n)] = out
        return out

    def counts(self, n):
        """The next number of a sequence is not for a read, but the number itself says nothing about anybody."""
        return n[''] == 'NEXTVALUEEXPR' or n[''] == 'FUNCEXPR' and num(n['funcid']) < 16384 and self.cat.funcs.get(num(n['funcid']), ('',))[0] == 'nextval'

    def value(self, n, scopes):
        out = self.raw(n, scopes)
        if self.loose(n): out = self.read(out)
        if n[''] in ('VAR', 'PARAM', 'CONST', 'CASETESTEXPR', 'SUBLINK') or n[''] in STRUCTURE: return out
        return self.made(out) if n[''] in CHOOSES or n[''] == 'ARRAYCOERCEEXPR' else self.through(n, self.made(out))

    def raw(self, n, scopes):
        """The taints of everything in a node, each in its place."""
        t = n['']; inside = lambda *labels: set().union(*(self.expr(n.get(k), scopes) for k in labels))
        def standing(taint, *labels):
            was, self.stands = self.stands, taint; out = inside(*labels); self.stands = was
            return out
        if t == 'VAR': return self.var(n, scopes)
        if t == 'CONST': return self.constant(n)
        if t == 'PARAM': return self.param(n, scopes)
        if t == 'CASETESTEXPR':
            if self.stands is None: self.unknown('a value from nowhere'); return {ODD}
            return self.stands
        if t == 'SUBLINK':
            sub = self.query(n['subselect'], scopes); out = set().union(*sub.values()) if sub else set()
            was, self.sub = self.sub, sub; test = self.expr(n.get('testexpr'), scopes); self.sub = was
            if n['subLinkType'] == '5': scopes[-1]['multi'].update({num(n['subLinkId']) << 16 | i: x for i, x in sub.items()}); return set()
            if n['subLinkType'] == '0': return set()                         # EXISTS: only whether there is a row
            if n['subLinkType'] in ('4', '6'): return out                    # scalar or array subquery
            out = self.made({(c, k) for c, k in out if k not in KEYS} | test); self.use(out)      # what is compared with a text or a JSON value stands in the test
            if OWN in out: self.unknown('a type with code of its own')
            return out
        if t in PARTS: self.unknown('syntax: a part of a query where none belongs'); return {ODD}
        if t in ('OPEXPR', 'SCALARARRAYOPEXPR'): self.compared(n, scopes)
        kids = [k for k, v in n.items() if k and isinstance(v, (dict, list)) and LABELS[t][k] == 'inside']
        rest = lambda *first: [k for k in kids if k not in first]
        # What the first label holds is only compared, or goes on through what the others make of it.
        if t == 'CASEEXPR' and isinstance(n['arg'], dict): taint = inside('arg'); out = {(c, k) for c, k in taint if k not in KEYS + ('guess',)} | standing(taint, *rest('arg'))
        elif t == 'ARRAYCOERCEEXPR': taint = inside('arg'); out = {(c, k) for c, k in taint if k not in KEYS + ('guess',)} | standing(taint, *rest('arg'))
        elif t == 'JSONVALUEEXPR': taint = inside('raw_expr'); out = taint | standing(taint, *rest('raw_expr'))
        elif t == 'JSONEXPR': taint = inside('formatted_expr'); out = taint | standing(taint, *rest('formatted_expr'))
        elif t == 'TABLEFUNC': taint = inside('docexpr'); out = taint | standing(taint, *rest('docexpr'))
        elif t == 'JSONCONSTRUCTOREXPR':
            taint = inside('args', 'func'); out = taint | standing(taint, *rest('args', 'func', 'orig_query'))
            if isinstance(n.get('orig_query'), dict): self.query(n['orig_query'], scopes)         # what `func` came from, and it does the same
        else: out = inside(*kids)
        makes_json = t in ('COERCEVIAIO', 'ARRAYCOERCEEXPR', 'RELABELTYPE', 'COERCETODOMAIN') and self.type_of(n) in self.cat.jsons and self.type_of(n['arg']) not in self.cat.jsons
        if makes_json or t == 'JSONVALUEEXPR' or t == 'JSONCONSTRUCTOREXPR' and n['func'] == '<>' and len(lst(n['args'])) == 1:
            stored = any(x[''] == 'VAR' or x[''] == 'PARAM' and x['paramkind'] != '0' for x in self.nodes([n.get('arg'), n.get('args'), n.get('raw_expr')]))
            if stored and not any(k in KEYS for _, k in out): out = out | {('JSON in a text', 'json')}
        if t == 'AGGREF': out = out | self.ordered(n)
        if t == 'WINDOWFUNC': out = out | scopes[-1]['window'].get(n['winref'], set())             # rank() shows the order of what it sorts by
        if t == 'FUNCEXPR' and self.cat.funcs.get(num(n['funcid']), ('',))[0] == 'current_setting' and num(n['funcid']) < 16384:
            a = n['args'][0]
            if a[''] != 'CONST' or a.get('bytes', b'')[4:].lower() not in SETTINGS: self.unknown('a setting'); out = out | {ODD}
        return out

    def constant(self, n):
        _, guess, texts = reads_constant(n, self.cat)
        if not self.cat.utf8 and any(b > 127 for x in texts for b in x): self.unknown('a letter in another encoding'); return {ODD}
        return {GUESS} if guess else set()

    def param(self, n, scopes):
        kind, number = n['paramkind'], num(n['paramid'])
        if kind == '3' and number in scopes[-1]['multi']: return set(scopes[-1]['multi'][number])
        if kind == '2' and self.sub is not None and number in self.sub: return set(self.sub[number])
        if kind != '0': self.unknown('a parameter from nowhere'); return {ODD}
        if id(n) not in self.seen: self.f.params.setdefault(number, set()).add('other')
        return {GUESS} if self.told(n) is None or self.told(n)[1] else set()
    def told(self, n):
        """(masked word, whether it is a guess) for a constant, or for a parameter whose value we were given. None if it is only known while the statement runs."""
        if n[''] == 'CONST': return reads_constant(n, self.cat)[:2]
        number = num(n['paramid']) if n[''] == 'PARAM' and n['paramkind'] == '0' else 0
        if not 0 < number <= len(self.given) or self.given[number - 1] is None: return None
        data, typ = self.given[number - 1].encode(), num(n['paramtype'])
        if self.simple(typ): return None, False
        if not self.cat.utf8 and any(b > 127 for b in data): return None
        if typ in TEXT: return self.cat.key(data), guesses_in_text(data, self.cat)
        # In JSON and in an array, keys and values look the same.
        return self.cat.key(data), typ not in JSON | ARRAYS or b'\\' in data or any(w.encode() in data.lower() for w in self.cat.words)

    def ordered(self, n):
        """What an aggregate shows of the values that it sorts by or leaves out as equal."""
        by, out = {k: {num(c['tleSortGroupRef']) for c in lst(n.get(k))} for k in ('aggorder', 'aggdistinct')}, set()
        for a in lst(n.get('args')):
            ref, taint = num(a.get('ressortgroupref')), self.last[id(a)]
            if ref and ref in by['aggorder']: out |= self.read(taint)
            elif ref and ref in by['aggdistinct']: out |= self.grouped(taint)
        return self.made(out)

    def called(self, n):
        oid = num(n.get('funcid')) or num(n.get('aggfnoid')) or num(n.get('winfnoid')) or self.cat.opers.get(num(n.get('opno')), 0)
        return self.cat.funcs.get(oid, ('',))[0] if 0 < oid < 16384 else ''

    def pairs(self, n, queries, sub=None, is_denied=False):
        """Remembers the comparisons in a condition that only ask whether two stored texts are the same. Groups show that as well."""
        t = n[''] if isinstance(n, dict) else ''
        if t: self.work += 1
        if t == 'BOOLEXPR':
            for x in lst(n.get('args')): self.pairs(x, queries, sub, n.get('boolop') == 'not')
        elif t == 'SUBLINK' and n['subLinkType'] == '2': self.pairs(n.get('testexpr'), queries, n['subselect'])           # IN
        elif t == 'OPEXPR' or t == 'DISTINCTEXPR' and is_denied:                                                           # IS NOT DISTINCT FROM
            args = lst(n.get('args'))
            if self.called(n) == 'texteq' and len(args) == 2 and all(self.stored(x, queries, sub) for x in args): self.paired.add(id(n))

    def stored(self, n, queries, sub):
        """Whether it is the text behind keys that are written out, and read from a column of a table. Nothing else may touch it on the way, so nobody has to
        think about what that could do. `sub` is the query behind IN, and its columns come as parameters."""
        def alone(x):
            while isinstance(x, dict) and x[''] == 'RELABELTYPE' and num(x['resulttype']) in (25, 1043): x = x.get('arg')
            return x if isinstance(x, dict) else {'': ''}
        n = alone(n)
        if n[''] == 'PARAM' and n['paramkind'] == '2' and sub is not None:
            found = [x for x in lst(sub.get('targetList')) if x['resjunk'] != 'true' and x['resno'] == n['paramid']]
            # From 18 on, the columns of groups have a place of their own.
            if len(found) != 1 or any(sub.get(k) not in ('<>', None) for k in ('setOperations', 'groupClause')): return False
            n, queries = alone(found[0].get('expr')), queries + [sub]
        names = {f'{name}_text' for name in BEHIND_KEY}
        while n[''] == 'OPEXPR' and self.called(n) in names and len(lst(n.get('args'))) == 2:
            self.work += 1; n, key = n['args']; names = BEHIND_KEY
            if not isinstance(key, dict) or key[''] != 'CONST' or not isinstance(n, dict): return False
            if n[''] == 'VAR': return self.of_a_table(n, queries)
        return False

    def of_a_table(self, n, queries):
        up, at = num(n['varlevelsup']), num(n['varno']); q = queries[-1 - up] if 0 <= up < len(queries) else {}
        rows = lst(q.get('rtable')); r = rows[at - 1] if 0 < at <= len(rows) else {}
        # A write shows in its table what it has just put there.
        return q.get('commandType') == '1' and num(n['varattno']) > 0 and r.get('rtekind') == '0' and r.get('relkind') in ('r', 'p', 'm') and num(r.get('relid')) >= 16384

    def carry(self, inside, typ):
        """What a piece taken out of a JSON value is, by its type."""
        return set() if self.simple(typ) else {(c, 'part' if typ in TEXT else 'json') for c in inside}

    def through(self, n, out):
        """What a function or operator makes of JSON values. An allow list: anything else counts as reading every key."""
        name, t, typ = self.called(n), n[''], self.type_of(n)
        of = lambda a: self.last.get(id(a), {ODD}); args = [a for a in lst(n.get('args')) if isinstance(a, dict)]
        if name in BY_KEY:
            at = name.endswith('contained'); whole = of(args[at])                # the JSON value goes by its place, whatever the key is made of
            inside = {c for c, k in whole if k in KEYS}; rest = {(c, k) for c, k in out if k not in KEYS and k != 'guess'} | whole & {GUESS}
            every = self.read(out) | {(c + '.*', 'made') for c in inside or {'JSON'}}
            for a in self.flat([a for i, a in enumerate(args) if i != at]):
                told = self.told(a)
                if told is None: return every                                                        # the key is only known while it runs
                if told[0]: return rest | {(f'{c}.{told[0]}', 'made') for c in inside or {'JSON'}}
                if told[1]: return every
            return rest | self.carry(inside, typ)
        # A value that the statement made itself can be anything. Only what hands on a stored one leaves it what it was. So does a cast from a text
        # or something simple to another. Any other writes what its types make of it: the name of a table for its number. A row reads `"{""e"mail""…"` as an email.
        as_it_is = t in HANDS_ON or name in PIECES or name == 'text'
        if t == 'COERCEVIAIO': as_it_is = all(self.simple(of) or self.below(of) in AS_TEXT | {1042} for of in (self.type_of(n['arg']), typ))
        if not as_it_is: out = out | {GUESS}
        inside, text = ({c for c, k in out if k in kinds} for kinds in (KEYS, ('part',))); rest = {(c, k) for c, k in out if k not in KEYS}
        if not inside or t in ('NULLTEST', 'GROUPINGFUNC') or name in NO_VALUE: return rest
        if name in EQUAL and t in ('OPEXPR', 'SCALARARRAYOPEXPR', 'DISTINCTEXPR', 'NULLIFEXPR') and len(args) == 2:
            holds, made = ([any(k in kinds for _, k in of(a)) for a in args] for kinds in (KEYS, ('guess',)))
            if holds[0] and made[1] or holds[1] and made[0] or all(holds) and id(n) not in self.paired: return self.read(out)
            return rest | self.carry(inside, typ)
        if t == 'COERCEVIAIO' and (self.simple(typ) or typ in AS_TEXT) and self.below(self.type_of(n['arg'])) in AS_TEXT | {1042}: return rest | self.carry(inside, typ)
        if t in ('FIELDSELECT', 'JSONVALUEEXPR') or name in NUMBER | WHOLE and not text: return rest | self.carry(inside, typ)
        return self.read(out)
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
        scope = {'query': n, 'rt': [], 'rel': [], 'cte': {}, 'window': {}, 'multi': {}}; scopes = outer + [scope]
        names = [blank(c['ctename']) for c in lst(n.get('cteList'))]
        if len(set(names)) < len(names): self.unknown('names of CTEs that look the same')
        for c, name in zip(lst(n.get('cteList')), names):
            self.code(c); scope['cte'][name] = {}
            for part in self.parts([c.get('search_clause'), c.get('cycle_clause')]): self.code(part); self.use(self.expr([part.get('cycle_mark_value'), part.get('cycle_mark_default')], scopes))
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
        for r in lst(n.get('rteperminfos')): self.code(r)
        self.policy = was; self.quiet -= 1
        if isinstance(n.get('jointree'), dict): self.joins(n['jointree'], scopes)
        by, at = {'grouped': set(), 'sorted': set()}, lambda c: num(c.get('tleSortGroupRef'))
        for key, how in (('groupClause', 'grouped'), ('distinctClause', 'sorted' if n.get('hasDistinctOn') == 'true' else 'grouped'), ('sortClause', 'sorted')):
            by[how] |= {at(c) for c in lst(n.get(key))}                    # DISTINCT ON shows the first of each group
        for key in ('groupClause', 'distinctClause', 'sortClause', 'windowClause', 'groupingSets'):
            for c in self.nodes(n.get(key)): self.code(c)
        for w in lst(n.get('windowClause')):
            use = {'grouped': {at(c) for c in lst(w.get('partitionClause'))}, 'sorted': {at(c) for c in lst(w.get('orderClause'))}}; taint = set()
            for te in lst(n.get('targetList')):
                ref = num(te.get('ressortgroupref'))
                if ref and ref in use['sorted']: taint |= self.read(self.expr(te['expr'], scopes))
                elif ref and ref in use['grouped']: taint |= {(c, k) for c, k in self.grouped(self.expr(te['expr'], scopes)) if k not in KEYS + ('guess',)}
            scope['window'][w['winref']] = self.made(taint)
            for how in by: by[how] |= use[how]
            for k in ('startOffset', 'endOffset'): self.use(self.expr(w.get(k), scopes))
        both = self.union(n['setOperations'], scopes) if isinstance(n.get('setOperations'), dict) else None
        result = {}
        for te in sorted(lst(n.get('targetList')), key=lambda t: t['resjunk'] != 'true'):
            taint, ref = self.expr(te, scopes), num(te.get('ressortgroupref'))
            if both is not None: taint = taint | both.get(num(te['resno']), set())       # the target list itself only names the first branch
            if ref and ref in by['grouped'] | by['sorted']:
                self.use(self.read(taint) if ref in by['sorted'] else self.grouped(taint))                     # an order shows more than equality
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
        for r, cols in zip(lst(n.get('rtable')), scope['rt']):
            if callable(cols):                                             # the columns of a join or of groups that nobody asked for. Most are columns of a table, and then it runs nothing
                for x in self.parts(lst(r.get('joinaliasvars')) + lst(r.get('groupexprs'))): self.looked.add(id(x)) if x[''] == 'VAR' else self.expr(x, scopes)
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

    parts = staticmethod(lambda values: [x for x in values if isinstance(x, dict)])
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
                self.code(n); self.pairs(n.get('quals'), [s['query'] for s in scopes]); self.use(self.expr(n.get('quals'), scopes))
                for k in ('fromlist', 'larg', 'rarg'): self.joins(n.get(k), scopes)
            elif n[''] == 'RANGETBLREF': self.code(n)
            else: self.unknown(f"syntax {n['']}")

    def union(self, n, scopes):
        self.code(n)
        if n[''] == 'RANGETBLREF' and not num(n['rtindex']): raise NotUnderstood('a UNION of nothing')
        if n[''] == 'RANGETBLREF': return dict(scopes[-1]['rt'][num(n['rtindex']) - 1])
        l, r = self.union(n['larg'], scopes), self.union(n['rarg'], scopes)
        for c in self.nodes(n.get('groupClauses')): self.code(c)
        both = {i: l.get(i, set()) | r.get(i, set()) for i in l | r}
        if not (n['op'] == '1' and n['all'] == 'true'):                    # only UNION ALL leaves values alone
            loose = self.loose(n)
            for taint in both.values(): self.use(self.read(taint) if loose else self.grouped(taint))
            if any(OWN in t for t in both.values()): self.unknown('a type with code of its own')
        return both

    def source(self, r, scopes, excluded=False):
        """Columns of one entry in FROM."""
        self.code(r); kind, rel = r['rtekind'], num(r.get('relid'))
        if kind == '0':
            if r.get('relkind') == 'v' and r.get('inFromCl') != 'true': return Columns(rest={ODD})      # up to 15: "old" and "new" of an expanded view
            if r.get('relkind') not in READ_KINDS and not (excluded and r.get('relkind') == 'c'): self.f.relations.add(rel); self.unknown(f"relation kind {r.get('relkind')}"); return Columns(rest={ODD})
            self.expr(r.get('tablesample'), scopes)
            return self.relation(rel)
        if kind == '1':
            view = view_of(r)
            if not view: return Columns(self.query(r['subquery'], scopes))
            own = self.relation(view)
            if view < 16384: self.looked |= {id(x) for x in self.nodes(r['subquery'])}; return own         # system views are judged by our list, not by what is in them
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
        if oid in self.cat.attached: self.unknown(f'relation {name} runs code')               # it says nothing about where the columns come from
        cols = {a: {(f'{name}.{c}', k)} for a, (c, k) in self.cat.json.get(oid, {}).items()} | {a: {(c, 'plain')} for a, c in masked.items()}
        if known is None: return Columns({a: taint | {GUESS} for a, taint in cols.items()}, {GUESS})        # names, settings and statements are written by whoever connects
        mine = {GUESS} if oid in self.cat.filled else set(); made = self.cat.computed.get(oid, ())
        return Columns({a: cols.get(a, set()) | mine | ({GUESS} if a in made else set()) for a in known} | {a: set() for a in range(-7, 0)}, {ODD})          # a column that was not read is unknown

def analyse(trees, cat, given=()):
    w = Walk(cat, given)
    try:
        if len(trees) != 1: raise NotUnderstood('no tree, or more than one')
        queries = parse(trees[0])
        for q in queries:
            out = w.query(q, [])
            if q.get('canSetTag') == 'true':
                kind = lambda t: next((k for k in ('odd', 'made', 'plain', 'json', 'part') if any(x == k for _, x in t)), 'clean')
                types = {num(te['resno']): w.type_of(te) for te in lst(q['targetList' if q['commandType'] == '1' else 'returningList'])}
                w.f.guessed = {i for i, t in out.items() if GUESS in t}
                out = {i: w.leaves(t, types.get(i, 0)) - {GUESS} for i, t in out.items()}
                if sorted(out) != list(range(1, len(out) + 1)): raise NotUnderstood('columns without a place')
                w.f.marks = [t for _, t in sorted(out.items())]
                w.f.outputs = [(kind(t) + ' ' + ','.join(sorted({c for c, _ in t}))).strip() for _, t in sorted(out.items())]
                if any(ODD in t for t in out.values()): w.unknown('a column we could not follow')
        if not w.f.unknown and any(id(x) not in w.looked and x[''] != 'ALIAS' for q in queries for x in w.nodes(q)): w.unknown('something that nobody has looked at')
        for used in w.f.params.values():                                   # a table that is named, and from which nothing is read
            if any(u != 'other' and u[0] not in w.f.relations for u in used): used.add('other')
    except Exception as e:                                                 # whatever goes wrong means: not known
        w.f.unknown.add(f'tree: {type(e).__name__} {e}'); w.f.outputs = w.f.marks = None
    return w.f
