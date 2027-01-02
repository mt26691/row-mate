"""What exists in the invented Google, and what it answers. `gcloud.py` prints it, `api.py` serves it.

Each test has a folder of its own, and every call reads it again:
  world.json    accounts, projects, AlloyDB clusters and Cloud SQL instances by their short names, silent regions, cases,
                and under `settings` what the person has in their gcloud configuration: `verbosity` is in its part `core`,
                `auth/access_token_file` in another one
  switched_on   a line for each API that somebody has switched on
  askers        a line for each request to Google: the name behind its token
"""
import json
import os

# For each service its host and the name that Google uses in sentences.
SERVICES = {
    'alloydb': ('alloydb.googleapis.com', 'AlloyDB API'),
    'sql': ('sqladmin.googleapis.com', 'Cloud SQL Admin API'),
    'projects': ('cloudresourcemanager.googleapis.com', 'Cloud Resource Manager API'),
}


# Each token and each login begins with this, and then says whose it is.
MADE_UP = 'invented-for-'


class World:
    def __init__(self, folder):
        self.folder = folder
        with open(os.path.join(folder, 'world.json'), encoding='utf-8') as file:
            self.all = json.load(file)

    def case(self, command, project=None):
        """What goes wrong with a command such as `sql instances list`. The newest one counts."""
        for case in reversed(self.all['cases']):
            words = case['command'].split()
            if command.split()[:len(words)] == words and case['project'] in (None, project):
                return case['name']
        return None

    def is_switched_on(self, project, service):
        try:
            with open(os.path.join(self.folder, 'switched_on'), encoding='utf-8') as file:
                return '%s %s' % (project, service) in file.read().split('\n')
        except FileNotFoundError:
            return False

    def switch_on(self, project, service):
        with open(os.path.join(self.folder, 'switched_on'), 'a', encoding='utf-8') as file:
            file.write('%s %s\n' % (project, service))

    def asked_by(self, name):
        with open(os.path.join(self.folder, 'askers'), 'a', encoding='utf-8') as file:
            file.write('%s\n' % name)

    def projects(self):
        return [{'projectId': id, 'projectNumber': str(1000 + at), 'lifecycleState': 'ACTIVE',
                 'createTime': '2026-01-01T00:00:00Z', **project}
                for at, (id, project) in enumerate(self.all['projects'].items())]

    def is_silent(self, service, region):
        return region in self.all['silent'][service]

    def unreachable(self, project):
        return ['projects/%s/locations/%s' % (project, region) for region in self.all['silent']['alloydb']]

    def clusters(self, project):
        """Also those in silent regions, each with its region and its instances."""
        found = []
        for name, cluster in self.all['alloydb'].get(project, {}).items():
            raw = {key: value for key, value in cluster.items() if key not in ('region', 'instances')}
            full = 'projects/%s/locations/%s/clusters/%s' % (project, cluster['region'], name)
            raw['name'] = full
            instances = [dict(instance, name='%s/instances/%s' % (full, short))
                         for short, instance in cluster['instances'].items()]
            found.append((cluster['region'], raw, instances))
        return found

    def alloydb(self, project, what):
        """The clusters or the instances of every region that answers."""
        heard = [one for one in self.clusters(project) if not self.is_silent('alloydb', one[0])]
        return [one[1] for one in heard] if what == 'clusters' else [row for one in heard for row in one[2]]

    def alloydb_instance(self, project, region, cluster, name):
        path = 'projects/%s/locations/%s/clusters/%s/instances/%s' % (project, region, cluster, name)
        if self.is_silent('alloydb', region):
            return unavailable()
        for one in self.clusters(project):
            for row in one[2]:
                if row['name'] == path:
                    return 200, row
        return refusal(404, 'NOT_FOUND', "Resource '%s' was not found" % path, 'notFound')

    def every_sql(self, project):
        return [{'kind': 'sql#instance', 'name': name, 'project': project, 'backendType': 'SECOND_GEN',
                 'connectionName': '%s:%s:%s' % (project, instance['region'], name), **instance}
                for name, instance in self.all['sql'].get(project, {}).items()]

    def sql(self, project):
        return [row for row in self.every_sql(project) if not self.is_silent('sql', row['region'])]

    def sql_instance(self, project, name):
        for row in self.every_sql(project):
            if row['name'] == name:
                return unavailable() if self.is_silent('sql', row['region']) else (200, row)
        return refusal(404, 'NOT_FOUND', 'The Cloud SQL instance does not exist.', 'notFound')

    def refused(self, command, project):
        """The answer of the API to a call for which the test wants something else than the truth, or None."""
        case = self.case(command, project)
        host, api = SERVICES[command.split()[0]]
        # Who asks for the list of projects is in none. Google then names the one that gcloud belongs to.
        named = project or '1000'
        if case == 'api-off' and not self.is_switched_on(named, host):
            return refusal(403, 'PERMISSION_DENIED', (
                '%s has not been used in project %s before or it is disabled. Enable it by visiting '
                'https://console.developers.google.com/apis/api/%s/overview?project=%s then retry. If you enabled this '
                'API recently, wait a few minutes for the action to propagate to our systems and retry.'
            ) % (api, named, host, named), 'SERVICE_DISABLED')
        if case == 'no-permission' and not project:
            return refusal(403, 'PERMISSION_DENIED', 'The caller does not have permission', None)
        if case == 'no-permission':
            permission = '.'.join(['cloudsql' if command.startswith('sql') else 'alloydb', *command.split()[1:]])
            return refusal(403, 'PERMISSION_DENIED', (
                "Permission '%s' denied on resource '//%s/projects/%s' (or it may not exist)."
            ) % (permission, host, project), 'IAM_PERMISSION_DENIED')
        if case == 'login-refused':
            return refusal(401, 'UNAUTHENTICATED', 'Request had invalid authentication credentials.', 'ACCESS_TOKEN_EXPIRED')
        if case == 'too-many-requests':
            return refusal(429, 'RESOURCE_EXHAUSTED', "Quota exceeded for quota metric 'Read requests'.", 'RATE_LIMIT_EXCEEDED')
        if case == 'unavailable':
            return unavailable()
        if project and (case == 'unknown-project' or not self.knows(project)):
            return refusal(404, 'NOT_FOUND', 'Project %s not found.' % project, 'notFound')
        return None

    def knows(self, project):
        """Also one that the account does not list, but that somebody can type."""
        return any(project in self.all[part] for part in ('projects', 'alloydb', 'sql'))


def refusal(code, status, message, reason):
    error = {'code': code, 'message': message, 'status': status,
             'errors': [{'message': message, 'domain': 'global', 'reason': reason or 'forbidden'}]}
    if reason:
        error['details'] = [{'@type': 'type.googleapis.com/google.rpc.ErrorInfo', 'reason': reason, 'domain': 'googleapis.com'}]
    return code, {'error': error}


def unavailable():
    # Also the answer for an instance in a silent region. What Google says then is not known, only that it cannot be
    # "not found" for somebody who asks whether the instance is gone.
    return refusal(503, 'UNAVAILABLE', 'The service is currently unavailable.', 'backendError')
