"""Reads and judges trees for the tests of `connector-postgres`, which compare that with what they make of them.

usage: statement_tree_compare.py PORT DATABASE ROLE

One JSON for each line of the input, in the same order:
  {"sql": s}     fetches the tree of a statement and reads it
  {"random": n}  the same for a statement with random names, which comes in a line of its own before the answer
  {"broken": n}  changes the tree that was fetched last at random places, and reads that. Its text comes in a line of its own before the answer
  {"nodes": 1}   the labels of every kind of node, and what each is
  {"known": [s]} reads the catalog. Of the functions that are not immutable, only those with these signatures count as known. No answer
  {"facts": s}   fetches the tree of a statement and says what it does, with the catalog of the last `known`
  {"values": [s, v]} the same with the values of its parameters, and null for one that nobody has told us
  {"planted": 1} the trees that were judged and known, with something unknown in one place after the other, each as [the place, the text]. Ends with null
  {"graft": n}   takes one of the trees that were judged, puts expressions and numbers of others into it, and judges that. Its text comes in a line of its own before the answer
"""
import json, random, re, sys
import psycopg
from statement_tree import LABELS, NotUnderstood, analyse, parse
from statement_tree_cases import MASK, Cat, planted, server
from statement_tree_fuzz import PIECES, statement

def flat(v):
    """A tree without nesting, because readers of JSON have a limit for that."""
    if isinstance(v, dict):
        yield '{' + v['']
        for label, x in v.items():
            if label in ('', 'bytes'): continue
            yield ':' + label
            if label == 'constvalue' and 'bytes' in v: yield '#' + v['bytes'].hex()
            else: yield from flat(x)
        yield '}'
    elif isinstance(v, list):
        yield '('
        for x in v: yield from flat(x)
        yield ')'
    else: yield '=' + v

def read(trees):
    try:
        if len(trees) != 1: return {'not known': 'no tree, or more than one'}
        return {'tree': list(flat(parse(trees[0])))}
    except (NotUnderstood, RecursionError) as e: return {'not known': str(e)}

def numbered(cat, c, known):
    """The catalog with numbers instead of names, so that nobody has to agree on how something is called."""
    missing = {o for o, in c.execute("select oid from pg_proc where oid < 16384 and provolatile <> 'i' and oid::regprocedure::text <> all(%s)", [known])}
    cat.funcs = {o: (name, ok and o not in missing, steady) for o, (name, ok, steady) in cat.funcs.items()}
    cat.rels = {o: (f'#{o}', ok, {a: f'#{o}.{a}' for a in masked}, known) for o, (_, ok, masked, known) in cat.rels.items()}
    cat.json = {o: {a: (str(a), kind) for a, (_, kind) in v.items()} for o, v in cat.json.items()}
    cat.funcs = {o: (name if o < 16384 else f'#{o}', ok, steady) for o, (name, ok, steady) in cat.funcs.items()}
    return cat

def facts(trees, cat, given=()):
    f = analyse(trees, cat, given); unknown = set()
    for what in f.unknown:
        kinds = ('tree', 'function', 'relation', 'a type', 'a setting', 'a column we could not follow')
        unknown.add(what if what.startswith('function') else next((k for k in kinds if what.startswith(k)), 'syntax'))
    def source(c, k=''):
        """Of a key, only the word that makes it a masked one."""
        at = c.replace('JSON in a text', 'JSON').rsplit('.', 1)
        if at[-1].lower().replace('_', '').isalpha(): at[-1] = next((w for w in at[-1].split('_') if w in MASK), at[-1])
        return '.'.join(at) + ('.*' if k in ('json', 'part') else '')
    named = lambda marks: sorted({source(c, k) for c, k in marks if k not in ('odd', 'own', 'cast', 'guess')})
    kind = lambda marks: next((k for k in ('odd', 'made', 'plain', 'json', 'part') if any(x == k for _, x in marks)), 'clean').replace('part', 'json')
    shown = lambda marks: [kind(marks), [] if kind(marks) == 'odd' else named(marks)]
    def hidden(rel, a):
        """Masked, or nobody knows it."""
        _, ok, masked, known = cat.rels[rel]; return not ok or not a or a in masked or known is not None and a > 0 and a not in known
    fills = {}
    for rel, a, c, k in f.fills: fills.setdefault(f'#{rel}.{a}', set()).add((c, k))
    return {'unknown': sorted(unknown), 'writes': f.write, 'relations': sorted(f.relations), 'uses': sorted({source(c) for c in f.uses}),
            'outputs': None if f.marks is None else [shown(t) for t in f.marks], 'fills': {c: shown(t) for c, t in fills.items()},
            'parameters': {str(n): None if 'other' in used or any(hidden(r, a) for r, a in used) else sorted(f'#{r}.{a}' for r, a in used) for n, used in f.params.items()}}

def broken(text, rnd):
    words = [m.span() for m in re.finditer(r'(?<=[ \n])[^ \n(){}\\:]+(?=[ \n])', text)]
    if rnd.random() < .4:                                                       # one value for another, which often gives a tree again
        a, b = rnd.choice(words); return text[:a] + rnd.choice(['<>', '0', 'x', '()', '(1 2)', '{FROMEXPR}', ':resjunk', '[', '\\{', '\\\n', '1 2', '']) + text[b:]
    for _ in range(rnd.randint(1, 3)):
        a = rnd.randint(0, len(text)); b = min(len(text), a + rnd.choice((0, 0, 1, 1, 2, 5, 40, 400)))
        new = rnd.choice(PIECES + [text[a:b] * 2, '', '(' * 80, '\\\n', '\t', '-1', '300', 'true', ' :location 1', '(' * rnd.randint(150, 250)])
        text = text[:a] + new + text[b:]
    return text

EXPRESSION = re.compile(r'(?<!\\\\)\{(?:VAR|CONST|PARAM|AGGREF|WINDOWFUNC|FUNCEXPR|OPEXPR|DISTINCTEXPR|NULLIFEXPR|SCALARARRAYOPEXPR|BOOLEXPR|SUBLINK|FIELDSELECT|RELABELTYPE|COERCEVIAIO|'
    r'ARRAYCOERCEEXPR|CASEEXPR|ARRAYEXPR|ROWEXPR|COALESCEEXPR|MINMAXEXPR|NULLTEST|NEXTVALUEEXPR|XMLEXPR|JSONCONSTRUCTOREXPR|JSONEXPR|SUBSCRIPTINGREF|COERCETODOMAIN) ')
NUMBER = re.compile(r'(?<=:)(varno|varattno|varlevelsup|vartype|resno|ressortgroupref|tleSortGroupRef|funcid|opno|aggfnoid|relid|subLinkType|resjunk|winref|paramid|paramkind|rtekind|op|all|commandType) ([^ \n(){}\\\\]+)')

def end(text, at):
    """Behind the node that starts here."""
    depth = 0
    while True:
        if text[at] == '\\': at += 1
        elif text[at] == '{': depth += 1
        elif text[at] == '}': depth -= 1
        at += 1
        if not depth: return at

def graft(trees, rnd):
    text = rnd.choice(trees)
    for _ in range(rnd.randint(1, 3)):
        other = rnd.choice([text, rnd.choice(trees)])
        if rnd.random() < .6:
            here, there = list(EXPRESSION.finditer(text)), list(EXPRESSION.finditer(other))
            if not here or not there: continue
            a, b = rnd.choice(here).start(), rnd.choice(there).start()
            text = text[:a] + other[b:end(other, b)] + text[end(text, a):]
        else:
            a = rnd.choice(list(NUMBER.finditer(text))); values = [m[2] for m in NUMBER.finditer(other) if m[1] == a[1]]
            if values: text = text[:a.start(2)] + rnd.choice(values) + text[a.end(2):]
    return text

def main(port, database, role):
    with psycopg.connect(f'host=127.0.0.1 port={port} user={role} dbname={database}', autocommit=True) as c:
        tree, last, cat, judged = server(c), '', None, []
        say = lambda answer: print(json.dumps(answer), flush=True)
        for line in sys.stdin:
            ask = json.loads(line)
            if 'nodes' in ask: say(LABELS); continue
            if 'broken' in ask:
                text = broken(last, random.Random(ask['broken'])); say(text); say(read([text])); continue
            if 'known' in ask:
                with c.transaction(force_rollback=True): cat = numbered(Cat(c, tree), c, ask['known'])
                continue
            if 'planted' in ask:
                known = [text for text in judged if not analyse([text], cat).unknown]
                for *place, text in planted(known, str(max(cat.own))): say([str(place), text])
                say(None); continue
            if 'graft' in ask: text = graft(judged, random.Random(ask['graft'])); say(text); say(facts([text], cat)); continue
            if 'random' in ask: ask['sql'] = statement(random.Random(ask['random']))[1]; say(ask['sql'])
            text, given = ask.get('values', (ask.get('facts', ask.get('sql')), ()))
            with c.transaction(force_rollback=True):
                try: trees = tree(text)
                except LookupError as e: say({'refused': str(e)}); continue
            last = trees[0] if trees else last
            if 'facts' in ask: judged += trees
            say(read(trees) if 'sql' in ask else facts(trees, cat, given))

if __name__ == '__main__': main(*sys.argv[1:])
