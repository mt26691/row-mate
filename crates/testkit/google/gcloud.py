#!/usr/bin/env python3
"""A fake gcloud for tests. It knows the calls of `knowledge/facts/gcp-databases.md`, answers word for word as the real one,
and writes down what it was asked. It needs Python and nothing else. In a test:

  let google = FakeGoogle::new();                                   // a folder of its own, gone at the end of the test
  start(google.program(), ["sql", "instances", "list", ...]);       // whatever the test is about
  google.play("sql", GoogleCase::ApiOff);                           // from now on, for each command that starts like this
  google.change(|world| world["sql"]["shop-prod"]["billing-db"]["state"] = "FAILED".into());
  google.calls();                                                   // arguments, environment, input, start and end of each
  google.running();                                                 // the gcloud and its child, if they are still there
  google.switched_on();                                             // what a careless caller has switched on
  google.askers();                                                  // as whom Google was asked, one for each request

Which accounts, projects and databases there are is in `world.json`. All names are invented.

If it asks whether to switch on an API, it takes the answer from the input as the real one does, and then does it. What it
does not know, it does not guess: it ends with 70, and `calls()` fails the test.

With `FakeGoogle::with_real_gcloud` the same file stands in front of the real program: it writes down the call, makes sure
that nothing can reach Google, and becomes the real gcloud, which then asks `api.py`. So a test can run with either.
"""
import fcntl
import json
import os
import re
import signal
import stat
import subprocess
import sys
import textwrap
import time
from urllib.parse import quote, urlparse

sys.dont_write_bytecode = True


def kind_of_input():
    try:
        mode = os.fstat(0)
    except OSError:
        return 'closed'
    if stat.S_ISCHR(mode.st_mode):
        return 'nothing' if mode.st_rdev == os.stat(os.devnull).st_rdev else 'terminal'
    return 'file' if stat.S_ISREG(mode.st_mode) else 'pipe'


# Before anything opens a file, which would get the number of a closed input.
INPUT = kind_of_input()

from world import MADE_UP, SERVICES, World  # noqa: E402

FOLDER = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))


class Record:
    """What the test can look at. The lock lasts as long as the process, however that ends, and no process id is needed."""

    def __init__(self, arguments):
        self.path = os.path.join(FOLDER, 'calls', '%020d-%d' % (time.time_ns(), os.getpid()))
        self.read = ''
        self.lock = lock(self.path + '.locked')
        write(self.path + '.start', {
            'arguments': arguments, 'input': INPUT, 'started': time.time(),
            'environment': {name: value.encode('utf-8', 'replace').decode() for name, value in os.environ.items()},
        })
        # Only now, so that whoever sees it run can read how it was called.
        os.rename(self.path + '.locked', self.path + '.lock')

    def end(self, code, fault=None):
        sys.stdout.flush()
        sys.stderr.flush()
        write(self.path + '.end', {'code': code, 'read': self.read, 'fault': fault, 'ended': time.time()})
        os._exit(code)


def lock(path):
    file = open(path, 'w')
    fcntl.flock(file, fcntl.LOCK_EX)
    return file


def write(path, value):
    """Whole or not at all, because the test may look at any time."""
    with open(path + '.new', 'w', encoding='utf-8') as file:
        json.dump(value, file)
    os.rename(path + '.new', path)


def fault(record, text):
    """The test asked for something that this script does not have. Nothing may look like an answer of Google then."""
    sys.stderr.write('THE FAKE GCLOUD: %s\n' % text)
    record.end(70, text)


# ---- The real gcloud, in front of api.py

# A token in the environment would win over the account, and a proxy of the user would take the calls away from here.
TOKEN = 'CLOUDSDK_AUTH_TOKEN_HOST'
# Except these, which the caller is tested with. Only if somebody has invented what they hold.
IDENTITIES = ['CLOUDSDK_AUTH_' + name for name in (
    'ACCESS_TOKEN', 'ACCESS_TOKEN_FILE', 'CREDENTIAL_FILE_OVERRIDE', 'IMPERSONATE_SERVICE_ACCOUNT', 'DISABLE_CREDENTIALS',
    'AUTHORITY_SELECTOR', 'AUTHORIZATION_TOKEN_FILE')]
NEVER = ('CLOUDSDK_AUTH_', 'CLOUDSDK_PROXY_', 'CLOUDSDK_API_ENDPOINT_OVERRIDES_', 'CLOUDSDK_CONTEXT_AWARE_')
DEAD = 'http://127.0.0.1:9'
REAL = os.path.join(FOLDER, 'real.json')


def become_real(record, world, words, project):
    with open(REAL, encoding='utf-8') as file:
        real = json.load(file)
    config = record.path + '.config'
    case = world.case(' '.join(words), project)
    environment = {name: value for name, value in os.environ.items()
                   if not name.startswith(NEVER) or name in IDENTITIES and is_invented(value)}
    environment.update(real['endpoints'])
    for name in real['endpoints']:
        if name == TOKEN:
            environment[name] = DEAD + '/token' if case == 'no-network-for-login' else environment[name] + (case or 'fine')
        elif case == 'no-network':
            environment[name] = DEAD + '/'
    environment.update(CLOUDSDK_CONFIG=config, CLOUDSDK_CORE_CHECK_GCE_METADATA='0', HOME=FOLDER)
    # A second wall: whatever does not go to this machine goes nowhere.
    for name in ('HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY'):
        environment.update({name: DEAD, name.lower(): DEAD})
    environment.update(NO_PROXY='127.0.0.1', no_proxy='127.0.0.1')
    outside = leaves_this_machine(environment)
    if outside:
        fault(record, 'the real gcloud was not started, because %s does not point to this machine' % outside)
    log_in(config, world.all['accounts'], world.all['settings'], environment[TOKEN])
    os.set_inheritable(record.lock.fileno(), True)
    os.execve(real['program'], [real['program'], *sys.argv[1:]], environment)


def is_invented(value):
    """Nothing, a switch, something of this test, or a file with something of this test."""
    try:
        with open(value, encoding='utf-8') as file:
            value = file.read()
    except (OSError, ValueError):
        pass
    return value in ('', 'true', 'false') or MADE_UP in value or value.endswith('.iam.gserviceaccount.com')


def leaves_this_machine(environment):
    """The first variable that would let the real gcloud talk to somebody else, or that is missing."""
    endpoints = ['CLOUDSDK_API_ENDPOINT_OVERRIDES_' + name for name in (
        'ALLOYDB', 'SQL', 'CLOUDRESOURCEMANAGER', 'SERVICEUSAGE', 'IAMCREDENTIALS')]
    others = [name for name in environment if name.startswith('CLOUDSDK_API_ENDPOINT_OVERRIDES_')]
    for name in [*endpoints, *others, TOKEN]:
        url = urlparse(environment.get(name, ''))
        if (url.scheme, url.hostname, url.username) != ('http', '127.0.0.1', None):
            return name
    return None


def log_in(config, accounts, settings, token):
    """An invented login, in an empty configuration that only this call has."""
    import sqlite3
    os.makedirs(config + '/configurations', mode=0o700)
    store = sqlite3.connect(config + '/credentials.db')
    store.execute('CREATE TABLE "credentials" (account_id TEXT PRIMARY KEY, value BLOB)')
    for account in accounts:
        store.execute('INSERT INTO credentials VALUES (?, ?)', (account, json.dumps({
            'type': 'authorized_user', 'client_id': 'invented', 'client_secret': 'invented', 'refresh_token': MADE_UP + account,
            'token_uri': token, 'scopes': ['https://www.googleapis.com/auth/cloud-platform'],
        })))
    store.commit()
    store.close()
    active = [account for account, status in accounts.items() if status == 'ACTIVE']
    with open(config + '/configurations/config_default', 'w', encoding='utf-8') as file:
        file.write('[core]\n' + ''.join('account = %s\n' % account for account in active))
        for name, value in settings.items():
            section, name = name.split('/') if '/' in name else ('core', name)
            file.write('[%s]\n%s = %s\n' % (section, name, value) if section != 'core' else '%s = %s\n' % (name, value))
    with open(config + '/active_config', 'w', encoding='utf-8') as file:
        file.write('default')


# ---- The fake itself

# What each command needs besides the account and the format. A list goes over all regions and clusters in one call.
COMMANDS = {
    'auth list': {},
    'config get auth/impersonate_service_account': {},
    'version': {},
    'projects list': {},
    'alloydb clusters list': {'project': None},
    'alloydb instances list': {'project': None, 'cluster': '-', 'region': '-'},
    'alloydb instances describe': {'project': None, 'cluster': None, 'region': None},
    'sql instances list': {'project': None},
    'sql instances describe': {'project': None},
}
VERSION = {
    'Google Cloud SDK': '594.0.0', 'bq': '2.1.42', 'bundled-python3-unix': '3.14.9', 'core': '2026.11.13',
    'gcloud-crc32c': '1.0.0', 'gsutil': '5.38',
}
LOG_IN_AGAIN = """
Please run:

  $ gcloud auth login

to obtain new credentials."""
OTHER_ACCOUNT = """

If you have already logged in with a different account, run:

  $ gcloud config set account ACCOUNT

to select an already authenticated account to use."""
SERVICE_ACCOUNT = """

For service account, please activate it first:

  $ gcloud auth activate-service-account ACCOUNT"""
NO_ACCOUNT = 'You do not currently have an active account selected.' + LOG_IN_AGAIN + OTHER_ACCOUNT
NO_PROJECT = """The required property [project] is not currently set.
It can be set on a per-command basis by re-running your command with the [--project] flag.

You may set it for your current workspace by running:

  $ gcloud config set project VALUE

or it can be set temporarily by the environment variable [CLOUDSDK_CORE_PROJECT]"""
TO_SET_IT = """
To set your project, run:

  $ gcloud config set project PROJECT_ID

or to unset it, run:

  $ gcloud config unset project"""
EMPTY_PROJECT = 'The project property is set to the empty string, which is invalid.' + TO_SET_IT
CRASHED = """

If you would like to report this issue, please run the following command:
  gcloud feedback

To check gcloud for common problems, please run the following command:
  gcloud info --run-diagnostics"""
CHECK_NETWORK = """
This may be due to network connectivity issues. Please check your network settings, and the status of the service you are \
trying to reach."""
REFUSED = "[Errno 111] Connection refused"


class Call:
    def __init__(self, record, world, words, options):
        self.record, self.world, self.options = record, world, options
        self.command = next((known for known in COMMANDS if words[:len(known.split())] == known.split()), None)
        if not self.command:
            fault(record, 'it does not know `%s`' % ' '.join(words))
        self.names = words[len(self.command.split()):]
        if len(self.names) != self.command.endswith('describe'):
            fault(record, '`%s` and then %d names' % (self.command, len(self.names)))
        needs = COMMANDS[self.command]
        for name in options:
            if name not in ('account', 'format', 'quiet', *needs):
                fault(record, 'it does not know --%s for `%s`' % (name, self.command))
        if options.get('format') != 'json':
            fault(record, 'it can only write JSON, and was not asked for it with --format=json')
        for name, only in needs.items():
            if name != 'project' and (not options.get(name) or only and options[name] != only or not only and options[name] == '-'):
                fault(record, '--%s has to be %s in `%s`' % (name, only or 'a name', self.command))
        self.project = options.get('project')
        self.asks_as = None
        self.saw_api_off = False
        self.case = world.case(self.command, self.project)

    def run(self):
        if self.case == 'never-answers':
            wait_for_the_end()
        if self.case == 'leaves-a-child':
            # It waits for its child, so ending this one alone leaves a program behind that nobody waits for.
            lock_of_child = self.record.path + '.child.locked'
            child = lock(lock_of_child)
            runs = subprocess.Popen([sys.executable, os.path.realpath(__file__), '--the-child'], pass_fds=[child.fileno()])
            # Only now, or a test that sees it ends this one before there is a child.
            os.rename(lock_of_child, self.record.path + '.child.lock')
            runs.wait()
        if is_true(self.setting('disable_command_lazy_loading')):
            # It loads all of its commands, each time.
            time.sleep(120)
        if self.case == 'broken-json':
            sys.stdout.write('[\n  {\n    "name": "projects/')
            self.record.end(0)
        answer = self.answer()
        if self.setting('user_output_enabled', 'true') != 'false':
            sys.stdout.write(json.dumps(answer, indent=2, sort_keys=True, ensure_ascii=False) + '\n')
        self.record.end(0)

    def setting(self, name, otherwise=''):
        """What the caller says for this call, also if that is nothing, or else what the person has in their configuration."""
        section, short = name.split('/') if '/' in name else ('core', name)
        said = os.environ.get('CLOUDSDK_%s_%s' % (section.upper(), short.upper()))
        return said if said is not None else self.world.all['settings'].get(name, otherwise)

    def says(self, level, text):
        """What is not the answer. How it looks and whether it comes at all, the person can set."""
        levels = ['debug', 'info', 'warning', 'error', 'critical', 'none']
        if levels.index(level) < levels.index(self.setting('verbosity', 'warning')):
            return
        name, now = level.upper(), time.strftime('%Y-%m-%d %H:%M:%S')
        if self.setting('show_structured_logs', 'never') in ('always', 'log'):
            line = json.dumps({'version': '0.0.1', 'verbosity': name, 'timestamp': now, 'message': text}) + '\n'
        elif self.setting('console_log_format', 'standard') == 'detailed':
            line = '%s,000 %s: %s' % (now, name, text)
        else:
            line = '%s: %s' % (name, text)
        sys.stderr.write(line + '\n')

    def check_project(self):
        """Before it looks who asks."""
        project = self.project
        if project is None or project == '' and self.command.startswith('sql'):
            # Cloud SQL's commands notice an empty one only when they know who asks.
            return
        if project == '':
            self.fail(EMPTY_PROJECT)
        if re.fullmatch(r'((([-a-z0-9]{1,63}\.)*([a-z]([-a-z0-9]{0,61}[a-z0-9])?):)?([a-z0-9]([-a-z0-9]{0,61}[a-z0-9])?))', project):
            return
        elif re.match('[-0-9A-Z]', project) or any(sign in project for sign in ' !"\''):
            text = 'The project property must be set to a valid project ID, not the project name [%s]' % project
        else:
            text = 'The project property must be set to a valid project ID, [%s] is not a valid project ID.' % project
        self.fail(text + TO_SET_IT, by='(gcloud)')

    def who_asks(self, accounts):
        """The name behind the token, and how gcloud calls that account and its login. Each of the others wins over the account."""
        other = self.setting('auth/impersonate_service_account')
        if other:
            self.says('warning', 'This command is using service account impersonation. All API calls will be executed as [%s].' % other)
            name, _, _ = self.who_has_the_token(accounts)
            return other, other, ('authenticated as %s which is the active account specified by the [core/account] property. '
                                    'Impersonation is used to impersonate %s') % (name, other)
        return self.who_has_the_token(accounts)

    def who_has_the_token(self, accounts):
        token = os.environ.get('CLOUDSDK_AUTH_ACCESS_TOKEN')
        if token:
            return token.removeprefix(MADE_UP), None, (
                'authenticated with an access token from the CLOUDSDK_AUTH_ACCESS_TOKEN environment variable')
        file = self.setting('auth/access_token_file')
        if file:
            return self.content(file).strip().removeprefix(MADE_UP), None, (
                'authenticated with an access token from %s specified by the [auth/access_token_file] property' % file)
        file = self.setting('auth/credential_file_override')
        if file:
            return json.loads(self.content(file))['refresh_token'].removeprefix(MADE_UP), None, (
                'authenticated as None using the credentials in %s, specified by the [auth/credential_file_override] property' % file)
        if is_true(self.setting('auth/disable_credentials')):
            return 'nobody', None, None
        # An empty one is none, and not the active one.
        account = self.options.get('account', next((name for name in accounts if accounts[name] == 'ACTIVE'), None))
        if not account:
            self.fail(NO_ACCOUNT)
        if account not in accounts:
            self.fail('Your current active account [%s] does not have any valid credentials%s%s'
                      % (account, LOG_IN_AGAIN, SERVICE_ACCOUNT))
        return account, account, 'authenticated as %s which is the active account specified by the [core/account] property' % account

    def content(self, file):
        try:
            with open(file, encoding='utf-8') as text:
                return text.read()
        except OSError:
            fault(self.record, 'it does not know what gcloud says about a login in a file that is missing')

    def asks_google(self, host):
        self.world.asked_by(self.asks_as)
        if is_true(self.setting('log_http')) and self.setting('user_output_enabled', 'true') != 'false':
            token = '--- Token Redacted ---' if is_true(self.setting('log_http_redact_token', 'true')) else MADE_UP + self.asks_as
            line = '=' * 23
            sys.stderr.write(line + "\n==== request start ====\nuri: https://%s%s\nmethod: GET\n== headers start ==\n"
                             "b'authorization': b'Bearer %s'\n== headers end ==\n==== request end ====\n" % (host, self.path(), token))

    def answer(self):
        accounts = self.world.all['accounts']
        if self.command == 'version':
            return VERSION
        if self.command == 'auth list':
            return [{'account': account, 'status': accounts[account]} for account in sorted(accounts)]
        if self.command.startswith('config get'):
            other = self.setting('auth/impersonate_service_account')
            if not other:
                sys.stderr.write('(unset)\n')
            return other or []
        self.check_project()
        if self.command.startswith('alloydb') and (self.project or '').isdigit():
            self.fail("The value of ``--project'' flag was set to Project number.To use this command, set it to PROJECT ID instead.")
        if self.project is None and 'project' in COMMANDS[self.command]:
            self.fail(NO_PROJECT)
        self.asks_as, self.account, self.login = self.who_asks(accounts)
        login = {
            'login-expired': "('invalid_grant: Bad Request', {'error': 'invalid_grant', 'error_description': 'Bad Request'})",
            'login-again': 'Reauthentication failed. cannot prompt during non-interactive execution.',
            'no-network-for-login': nobody_there('oauth2.googleapis.com', '/token'),
        }.get(self.case)
        if login:
            self.fail('There was a problem refreshing your current auth tokens: %s%s%s' % (login, LOG_IN_AGAIN, OTHER_ACCOUNT))
        if self.project == '':
            self.fail(EMPTY_PROJECT)
        host = SERVICES[self.command.split()[0]][0]
        if self.case == 'no-network':
            self.crash('ConnectionError', nobody_there(host, self.path()))
        if self.case == 'silent-server':
            self.asks_google(host)
            self.crash('ReadTimeout', "HTTPSConnectionPool(host='%s', port=443): Read timed out. (read timeout=300)" % host)
        self.asks_google(host)
        refused = self.world.refused(self.command, self.project, self.payer())
        off = refused and 'has not been used in project' in message_of(refused)
        # Without this lock, gcloud looks at the error before anything else does, and its own words go through.
        looks = os.environ.get('CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API')
        self.saw_api_off = off and (not looks or is_true(looks))
        if self.saw_api_off and self.may_switch_on(host):
            self.world.switch_on(self.project or '1000', host)
            refused = self.world.refused(self.command, self.project, self.payer())
        if refused:
            self.refuse(refused)
        return self.look()

    def payer(self):
        """The project that the request names beside the one that it is about. Without the setting it is the same one."""
        payer = self.setting('billing/quota_project', 'CURRENT_PROJECT')
        return None if payer in ('CURRENT_PROJECT', 'CURRENT_PROJECT_WITH_FALLBACK', 'LEGACY') else payer

    def look(self):
        if self.command == 'projects list':
            return self.world.projects()
        if self.command == 'sql instances list':
            return [as_gcloud_shows(row) for row in self.world.sql(self.project)]
        if self.command.endswith('describe'):
            code, answer = (
                self.world.sql_instance(self.project, *self.names) if self.command.startswith('sql') else
                self.world.alloydb_instance(self.project, self.options['region'], self.options['cluster'], *self.names))
            if code != 200:
                self.refuse((code, answer))
            return with_advice(as_gcloud_shows(answer)) if self.command.startswith('sql') else answer
        silent = self.world.unreachable(self.project)
        if silent:
            self.says('warning', 'The following locations were unreachable: %s' % ', '.join(silent))
        return self.world.alloydb(self.project, self.command.split()[1])

    def path(self):
        """What the real one asks for."""
        return {
            'projects list': '/v1/projects?alt=json&filter=lifecycleState%3AACTIVE&pageSize=500',
            'alloydb clusters list': '/v1/projects/%s/locations/-/clusters?alt=json' % self.project,
            'alloydb instances list': '/v1/projects/%s/locations/-/clusters/-/instances?alt=json' % self.project,
            'alloydb instances describe': '/v1/projects/%s/locations/%s/clusters/%s/instances/%s?alt=json' % (
                self.project, self.options.get('region'), self.options.get('cluster'), ''.join(self.names)),
            'sql instances list': '/sql/v1beta4/projects/%s/instances?alt=json&maxResults=1000' % self.project,
            'sql instances describe': '/sql/v1beta4/projects/%s/instances/%s?alt=json' % (self.project, ''.join(self.names)),
        }[self.command]

    def may_switch_on(self, host):
        if 'quiet' in self.options or is_true(os.environ.get('CLOUDSDK_CORE_DISABLE_PROMPTS')):
            return False
        question = ('API [%s] not enabled on project [%s]. Would you like to enable and retry (this will take a few '
                    'minutes)? (y/N)?  ') % (host, self.project or '1000')
        sys.stderr.write('\n'.join(textwrap.wrap(question, 80, drop_whitespace=False, break_on_hyphens=False)) + '\n')
        sys.stderr.flush()
        answer = '' if INPUT == 'closed' else sys.stdin.readline()
        self.record.read += answer
        if answer.strip().lower() not in ('y', 'yes'):
            return False
        sys.stderr.write('Enabling service [%s] on project [%s]...\n' % (host, self.project or '1000'))
        return True

    def refuse(self, refused):
        code, answer = refused
        is_page = isinstance(answer, str)
        error = {} if is_page else answer['error']
        message = message_of(refused)
        if self.command == 'sql instances describe' and code == 403 and not self.saw_api_off:
            # Also for an API that is off, if gcloud did not look. So these words do not mean that the instance is gone.
            self.fail('There was no instance found at projects/%s/instances/%s or you are not authorized to access it.'
                      % (self.project, self.names[0]))
        if code in (429, 503) and self.command != 'sql instances describe':
            self.fail("HttpError accessing <https://%s%s>: response: <{'content-type': 'application/json; charset=UTF-8', "
                      "'status': %d}>, content <%s>%s" % (
                          SERVICES[self.command.split()[0]][0], self.path(), code, json.dumps(answer), CHECK_NETWORK), True)
        said = '%s: %s' % (error.get('status') or 'HTTPError %d' % code, message)
        # Cloud SQL has words of its own for a list, and they are the same for an API that is off and for a missing permission.
        if self.command == 'sql instances list' and code == 403:
            said = '[%s] does not have permission to access projects instance [%s] (or it may not exist): %s' % (
                self.account, quote(self.project), message)
        if self.command == 'sql instances list' and code == 404:
            said = 'Projects instance [%s] not found: %s' % (quote(self.project), message)
        if code in (401, 403, 404) and self.login and not is_page:
            dot = '.' if said.endswith('.') else ''
            said = '%s. This command is %s%s' % (said.removesuffix('.'), self.login, dot)
        for detail in error.get('details', []):
            said += "\n- '@type': %s\n  domain: %s\n  reason: %s" % (detail['@type'], detail['domain'], detail['reason'])
        self.fail(said, after_looking=True)

    def crash(self, kind, text):
        self.says('error', 'gcloud crashed (%s): %s%s' % (kind, text, CRASHED))
        self.end_with_nothing(after_looking=True)

    def fail(self, text, after_looking=False, by=None):
        self.says('error', '%s %s' % (by or '(gcloud.%s)' % self.command.replace(' ', '.'), text))
        self.end_with_nothing(after_looking)

    def end_with_nothing(self, after_looking):
        # An empty list, and only the exit code says that it is none.
        if after_looking and self.command.endswith('list'):
            sys.stdout.write('[]\n')
        self.record.end(1)


def message_of(refused):
    """Of an answer that is none of Google's, gcloud shows everything."""
    return refused[1] if isinstance(refused[1], str) else refused[1]['error']['message']


def nobody_there(host, path):
    return ("HTTPSConnectionPool(host='%s', port=443): Max retries exceeded with url: %s (Caused by NewConnectionError("
            "\"HTTPSConnection(host='%s', port=443): Failed to establish a new connection: %s\"))") % (host, path, host, REFUSED)


def as_gcloud_shows(instance):
    """gcloud writes this state itself. Google says RUNNABLE also for an instance that is stopped."""
    stopped = instance.get('settings', {}).get('activationPolicy') == 'NEVER'
    return dict(instance, state='STOPPED') if stopped else instance


def with_advice(instance):
    """gcloud puts this among the settings that Google sent."""
    addresses = instance.get('settings', {}).get('ipConfiguration', {})
    if addresses.get('ipv4Enabled') and not addresses.get('authorizedNetworks'):
        addresses['message'] = (
            'Configuring authorized network or using CloudSQL auth proxy or language connectors is a prerequisite for '
            'connecting to Public IP. Please refer to the documentation for more details '
            'https://cloud.google.com/sql/docs/mysql/authorize-networks.')
    return instance


def is_true(value):
    return (value or '').lower() in ('1', 'true', 'yes', 'on', 'y', 't')


def wait_for_the_end():
    """Until it is ended, or until its test is over and its folder gone."""
    for _ in range(3000):
        if not os.path.exists(FOLDER):
            break
        time.sleep(0.2)
    os._exit(1)


def take_apart(record, arguments):
    words, options = [], {}
    arguments = iter(arguments)
    for argument in arguments:
        if argument in ('--quiet', '-q'):
            options['quiet'] = True
        elif argument.startswith('--') and '=' in argument:
            name, options[name] = [argument[2:].split('=', 1)[0], argument.split('=', 1)[1]]
        elif argument.startswith('--') and argument != '--version':
            options[argument[2:]] = next(arguments, '')
        elif argument.startswith('-') and argument != '--version':
            fault(record, 'it does not know %s' % argument)
        else:
            words.append(argument)
    return words, options


def main():
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    if sys.argv[1:] == ['--the-child']:
        wait_for_the_end()
    record = Record(sys.argv[1:])
    world = World(FOLDER)
    words, options = take_apart(record, sys.argv[1:])
    if os.path.exists(REAL):
        become_real(record, world, words, options.get('project'))
    if words == ['--version'] and not options:
        print('\n'.join('%s %s' % part for part in VERSION.items()))
        record.end(0)
    try:
        Call(record, world, words, options).run()
    except Exception as error:  # noqa: BLE001
        # Or the test would take a fault of this script for an error of gcloud.
        fault(record, 'it has a fault: %r' % error)


if __name__ == '__main__':
    main()
