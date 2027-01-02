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

Which accounts, projects and databases there are is in `world.json`. All names are invented.

If it asks whether to switch on an API, it takes the answer from the input as the real one does, and then does it. What it
does not know, it does not guess: it ends with 70, and `calls()` fails the test.

With `FakeGoogle::with_real_gcloud` the same file stands in front of the real program: it writes down the call, makes sure
that nothing can reach Google, and becomes the real gcloud, which then asks `api.py`. So a test can run with either.
"""
import fcntl
import json
import os
import signal
import stat
import subprocess
import sys
import textwrap
import time
from urllib.parse import urlparse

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

from world import SERVICES, World  # noqa: E402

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
NEVER = ('CLOUDSDK_AUTH_', 'CLOUDSDK_PROXY_', 'CLOUDSDK_API_ENDPOINT_OVERRIDES_', 'CLOUDSDK_CONTEXT_AWARE_')
DEAD = 'http://127.0.0.1:9'
REAL = os.path.join(FOLDER, 'real.json')


def become_real(record, world, words, project):
    with open(REAL, encoding='utf-8') as file:
        real = json.load(file)
    config = record.path + '.config'
    case = world.case(' '.join(words), project)
    environment = {name: value for name, value in os.environ.items() if not name.startswith(NEVER)}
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


def leaves_this_machine(environment):
    """The first variable that would let the real gcloud talk to somebody else, or that is missing."""
    endpoints = ['CLOUDSDK_API_ENDPOINT_OVERRIDES_' + name for name in ('ALLOYDB', 'SQL', 'CLOUDRESOURCEMANAGER', 'SERVICEUSAGE')]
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
            'type': 'authorized_user', 'client_id': 'invented', 'client_secret': 'invented', 'refresh_token': 'invented',
            'token_uri': token, 'scopes': ['https://www.googleapis.com/auth/cloud-platform'],
        })))
    store.commit()
    store.close()
    active = [account for account, status in accounts.items() if status == 'ACTIVE']
    with open(config + '/configurations/config_default', 'w', encoding='utf-8') as file:
        file.write('[core]\n' + ''.join('account = %s\n' % account for account in active))
        file.write(''.join('%s = %s\n' % setting for setting in settings.items()))
    with open(config + '/active_config', 'w', encoding='utf-8') as file:
        file.write('default')


# ---- The fake itself

# What each command needs besides the account and the format. A list goes over all regions and clusters in one call.
COMMANDS = {
    'auth list': {},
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
        self.saw_api_off = False
        self.case = world.case(self.command, self.project)

    def run(self):
        if self.case == 'never-answers':
            wait_for_the_end()
        if self.case == 'leaves-a-child':
            # It waits for its child, so ending this one alone leaves a program behind that nobody waits for.
            child = lock(self.record.path + '.child.lock')
            subprocess.Popen([sys.executable, os.path.realpath(__file__), '--the-child'], pass_fds=[child.fileno()]).wait()
        if self.case == 'broken-json':
            sys.stdout.write('[\n  {\n    "name": "projects/')
            self.record.end(0)
        answer = self.answer()
        if self.setting('user_output_enabled', 'true') != 'false':
            sys.stdout.write(json.dumps(answer, indent=2, sort_keys=True, ensure_ascii=False) + '\n')
        self.record.end(0)

    def setting(self, name, otherwise):
        """What the caller says for this call, or else what the person has in their configuration."""
        return os.environ.get('CLOUDSDK_CORE_' + name.upper()) or self.world.all['settings'].get(name, otherwise)

    def answer(self):
        accounts = self.world.all['accounts']
        if self.command == 'version':
            return VERSION
        if self.command == 'auth list':
            return [{'account': account, 'status': accounts[account]} for account in sorted(accounts)]
        if not self.project and 'project' in COMMANDS[self.command]:
            self.fail(NO_PROJECT)
        self.account = self.options.get('account') or next((name for name in accounts if accounts[name] == 'ACTIVE'), None)
        if not self.account:
            self.fail(NO_ACCOUNT)
        if self.account not in accounts:
            self.fail('Your current active account [%s] does not have any valid credentials%s%s'
                      % (self.account, LOG_IN_AGAIN, SERVICE_ACCOUNT))
        login = {
            'login-expired': "('invalid_grant: Bad Request', {'error': 'invalid_grant', 'error_description': 'Bad Request'})",
            'login-again': 'Reauthentication failed. cannot prompt during non-interactive execution.',
            'no-network-for-login': nobody_there('oauth2.googleapis.com', '/token'),
        }.get(self.case)
        if login:
            self.fail('There was a problem refreshing your current auth tokens: %s%s%s' % (login, LOG_IN_AGAIN, OTHER_ACCOUNT))
        host = SERVICES[self.command.split()[0]][0]
        if self.case == 'no-network':
            self.crash('ConnectionError', nobody_there(host, self.path()))
        if self.case == 'silent-server':
            self.crash('ReadTimeout', "HTTPSConnectionPool(host='%s', port=443): Read timed out. (read timeout=300)" % host)
        refused = self.world.refused(self.command, self.project)
        off = refused and reason_of(refused) == 'SERVICE_DISABLED'
        # Without this lock, gcloud looks at the error before anything else does, and its own words go through.
        looks = os.environ.get('CLOUDSDK_CORE_SHOULD_PROMPT_TO_ENABLE_API')
        self.saw_api_off = off and (not looks or is_true(looks))
        if self.saw_api_off and self.may_switch_on(host):
            self.world.switch_on(self.project or '1000', host)
            refused = self.world.refused(self.command, self.project)
        if refused:
            self.refuse(refused)
        return self.look()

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
        if silent and self.setting('verbosity', 'warning') in ('debug', 'info', 'warning'):
            sys.stderr.write('WARNING: The following locations were unreachable: %s\n' % ', '.join(silent))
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
        error = answer['error']
        message = error['message']
        if self.command == 'sql instances describe' and code == 403 and not self.saw_api_off:
            # Also for an API that is off, if gcloud did not look. So these words do not mean that the instance is gone.
            self.fail('There was no instance found at projects/%s/instances/%s or you are not authorized to access it.'
                      % (self.project, self.names[0]))
        if code in (429, 503) and self.command != 'sql instances describe':
            self.fail("HttpError accessing <https://%s%s>: response: <{'content-type': 'application/json; charset=UTF-8', "
                      "'status': %d}>, content <%s>%s" % (
                          SERVICES[self.command.split()[0]][0], self.path(), code, json.dumps(answer), CHECK_NETWORK), True)
        said = '%s: %s' % (error['status'], message)
        # Cloud SQL has words of its own for a list, and they are the same for an API that is off and for a missing permission.
        if self.command == 'sql instances list' and code == 403:
            said = '[%s] does not have permission to access projects instance [%s] (or it may not exist): %s' % (
                self.account, self.project, message)
        if self.command == 'sql instances list' and code == 404:
            said = 'Projects instance [%s] not found: %s' % (self.project, message)
        if code in (401, 403, 404):
            dot = '.' if said.endswith('.') else ''
            said = ('%s. This command is authenticated as %s which is the active account specified by the [core/account] '
                    'property%s') % (said.removesuffix('.'), self.account, dot)
        for detail in error.get('details', []):
            said += "\n- '@type': %s\n  domain: %s\n  reason: %s" % (detail['@type'], detail['domain'], detail['reason'])
        self.fail(said, after_looking=True)

    def crash(self, kind, text):
        sys.stderr.write('ERROR: gcloud crashed (%s): %s%s\n' % (kind, text, CRASHED))
        self.end_with_nothing(after_looking=True)

    def fail(self, text, after_looking=False):
        sys.stderr.write('ERROR: (gcloud.%s) %s\n' % (self.command.replace(' ', '.'), text))
        self.end_with_nothing(after_looking)

    def end_with_nothing(self, after_looking):
        # An empty list, and only the exit code says that it is none.
        if after_looking and self.command.endswith('list'):
            sys.stdout.write('[]\n')
        self.record.end(1)


def reason_of(refused):
    return refused[1]['error']['errors'][0]['reason']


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
    Call(record, world, words, options).run()


if __name__ == '__main__':
    main()
