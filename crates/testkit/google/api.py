"""A stand-in for three of Google's APIs, so that the real gcloud has something to ask that is not Google.

  python3 api.py FOLDER     prints its port on 127.0.0.1, and ends when its input closes

It says what `world.json` in the folder says. `knowledge/facts/gcp-databases.md` was measured against its predecessor.
What it cannot tell is how Google words things today: its texts are from Google's documentation and the source of gcloud.
"""
import json
import re
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlparse

sys.dont_write_bytecode = True

from world import MADE_UP, World, refusal  # noqa: E402

FOLDER = sys.argv[1]
MOST = {'projects': 500, 'clusters': 100, 'instances': 100, 'items': 1000}


class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def log_message(self, *_):
        pass

    def answer(self):
        url = urlparse(self.path)
        query = {key: value[0] for key, value in parse_qs(url.query).items()}
        body = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode()
        if url.path.startswith('/token/'):
            code, answer = login(url.path, {key: value[0] for key, value in parse_qs(body).items()})
        else:
            token = (self.headers.get('Authorization') or '').removeprefix('Bearer ')
            code, answer = route(World(FOLDER), unquote(url.path), query, token.removeprefix(MADE_UP) or 'nobody',
                                 self.headers.get('X-Goog-User-Project'))
        is_page = isinstance(answer, str)
        text = (answer if is_page else json.dumps(answer, ensure_ascii=False)).encode()
        try:
            self.send_response(code)
            self.send_header('Content-Type', 'text/html' if is_page else 'application/json; charset=UTF-8')
            self.send_header('Content-Length', str(len(text)))
            self.end_headers()
            self.wfile.write(text)
        except ConnectionError:
            # gcloud was ended by its test.
            pass

    do_GET = do_POST = answer


def login(path, form):
    case = path.removeprefix('/token/')
    if case in ('login-expired', 'login-again'):
        again = {'error_subtype': 'invalid_rapt'} if case == 'login-again' else {}
        return 400, {'error': 'invalid_grant', 'error_description': 'Bad Request', **again}
    return 200, {'access_token': form['refresh_token'], 'expires_in': 3599, 'token_type': 'Bearer'}


def route(world, path, query, who, payer):
    other = re.fullmatch(r'/v1/projects/-/serviceAccounts/([^/]+):generateAccessToken', path)
    if other:
        return 200, {'accessToken': MADE_UP + other[1], 'expireTime': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(time.time() + 3600))}
    world.asked_by(who)
    if path == '/v1/projects':
        return asked(world, 'projects list', None, payer) or page(query, 'projects', world.projects())
    switch = re.fullmatch(r'/v1/projects/([^/]+)/services/([^/:]+):enable', path)
    if switch:
        world.switch_on(*switch.groups())
        return 200, {'name': 'operations/noop.DONE_OPERATION', 'done': True}
    rows = re.fullmatch(r'/v1/projects/([^/]+)/locations/-/(?:clusters/-/)?(clusters|instances)', path)
    if rows:
        project, what = rows.groups()
        silent = world.unreachable(project)
        return asked(world, 'alloydb %s list' % what, project, payer) or page(
            query, what, world.alloydb(project, what), {'unreachable': silent} if silent else {})
    one = re.fullmatch(r'/v1/projects/([^/]+)/locations/([^/]+)/clusters/([^/]+)/instances/([^/]+)', path)
    if one:
        return asked(world, 'alloydb instances describe', one[1], payer) or world.alloydb_instance(*one.groups())
    sql = re.fullmatch(r'/sql/v1beta4/projects/([^/]+)/instances(?:/([^/]+))?', path)
    if sql and sql[2]:
        return asked(world, 'sql instances describe', sql[1], payer) or world.sql_instance(*sql.groups())
    if sql:
        # gcloud drops this warning without a word, and that is why Cloud SQL never says which regions are silent.
        warnings = [{'code': 'REGION_UNREACHABLE', 'region': region, 'message': 'Region %s is unreachable' % region}
                    for region in world.all['silent']['sql']]
        return asked(world, 'sql instances list', sql[1], payer) or page(
            query, 'items', world.sql(sql[1]), {'kind': 'sql#instancesList', **({'warnings': warnings} if warnings else {})})
    return refusal(404, 'NOT_FOUND', 'The stand-in has no answer for %s' % path, 'notFound')


def asked(world, command, project, payer):
    if world.case(command, project) == 'silent-server':
        time.sleep(600)
    return world.refused(command, project, payer)


def page(query, field, rows, more=None):
    size = min(int(query.get('pageSize') or query.get('maxResults') or MOST[field]), MOST[field])
    start = int(query.get('pageToken') or 0)
    answer = dict(more or {})
    if rows[start:start + size]:
        answer[field] = rows[start:start + size]
    if start + size < len(rows):
        answer['nextPageToken'] = str(start + size)
    return 200, answer


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
print(server.server_port, flush=True)
# The other end is the test. However that ends, this closes.
sys.stdin.read()
