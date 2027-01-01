"""Reads trees for the tests of `connector-postgres`, which compare that with how they read them.

usage: statement_tree_compare.py PORT DATABASE ROLE

One JSON for each line of the input, in the same order:
  {"sql": s}     fetches the tree of a statement and reads it
  {"random": n}  the same for a statement with random names, which comes in a line of its own before the answer
  {"broken": n}  changes the tree that was fetched last at random places, and reads that. Its text comes in a line of its own before the answer
  {"nodes": 1}   the labels of every kind of node
"""
import json, random, re, sys
import psycopg
from statement_tree import NODES, NotUnderstood, parse
from statement_tree_cases import server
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

def broken(text, rnd):
    words = [m.span() for m in re.finditer(r'(?<=[ \n])[^ \n(){}\\:]+(?=[ \n])', text)]
    if rnd.random() < .4:                                                       # one value for another, which often gives a tree again
        a, b = rnd.choice(words); return text[:a] + rnd.choice(['<>', '0', 'x', '()', '(1 2)', '{FROMEXPR}', ':resjunk', '[', '\\{', '\\\n', '1 2', '']) + text[b:]
    for _ in range(rnd.randint(1, 3)):
        a = rnd.randint(0, len(text)); b = min(len(text), a + rnd.choice((0, 0, 1, 1, 2, 5, 40, 400)))
        new = rnd.choice(PIECES + [text[a:b] * 2, '', '(' * 80, '\\\n', '\t', '-1', '300', 'true', ' :location 1', '(' * rnd.randint(150, 250)])
        text = text[:a] + new + text[b:]
    return text

def main(port, database, role):
    with psycopg.connect(f'host=127.0.0.1 port={port} user={role} dbname={database}', autocommit=True) as c:
        tree, last = server(c), ''
        say = lambda answer: print(json.dumps(answer), flush=True)
        for line in sys.stdin:
            ask = json.loads(line)
            if 'nodes' in ask: say({kind: sorted(labels) for kind, labels in NODES.items()}); continue
            if 'broken' in ask:
                text = broken(last, random.Random(ask['broken'])); say(text); say(read([text])); continue
            if 'random' in ask: ask['sql'] = statement(random.Random(ask['random']))[1]; say(ask['sql'])
            with c.transaction(force_rollback=True):
                try: trees = tree(ask['sql'])
                except LookupError as e: say({'refused': str(e)}); continue
            last = trees[0] if trees else last; say(read(trees))

if __name__ == '__main__': main(*sys.argv[1:])
