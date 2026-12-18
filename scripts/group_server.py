"""Model licensed group endpoints while delegating users, permissions and login to Preview."""
import json
from urllib.parse import parse_qs, urlsplit
from feature_server import session_token
from gui import reader, url, writer


class Groups:
    def __init__(self):
        self.config = reader.get(url+'config/client?format=old', timeout=8).json()
        self.config['EnableCustomGroups'] = 'true'
        self.me, self.alex = [s.get(url+'users/me', timeout=8).json() for s in (reader, writer)]
        self.profiles = {p['id']:p for p in (self.me, self.alex)}
        self.rows = {}
        self.add('studio', 'studio-review', 'Studio review', [self.me, self.alex], 'Feedback on upcoming releases')
        self.add('design', 'design', 'Design team', [self.alex])
        self.lookups, self.writes, self.inspections, self.visits, self.searches = [], [], [], [], []

    def add(self, key, name, display, people, description=''):
        self.rows[key] = dict(id=key, source='custom', name=name, display_name=display,
                              description=description, member_ids=[p['id'] for p in people],
                              member_count=len(people), delete_at=0, allow_reference=True)
        return self.rows[key]

    def __call__(self, method, path, body, headers):
        if path == 'config/client?format=old':
            return 200, self.config
        if path == 'license/client?format=old':
            return 200, {'IsLicensed':'true'}
        route = urlsplit(path)
        q = parse_qs(route.query)
        parts = route.path.split('/')
        if route.path == 'users/search':
            options = json.loads(body)
            for k in ('in_group_id','not_in_group_id'):
                if k in options:
                    group = self.rows[options.pop(k)]
                    matches = reader.post(url+'users/search', json=options, timeout=6).json()
                    self.searches.append((k,options['term']))
                    return 200, [p for p in matches if (p['id'] in group['member_ids']) == (k == 'in_group_id')]
        if parts[0] != 'groups':
            return None
        assert session_token(headers)
        if len(parts) == 1 and method == 'GET':
            assert q['filter_allow_reference'] == ['true']
            term = q.get('q', [''])[0]
            user = q.get('filter_has_member', [None])[0]
            archived = q.get('filter_archived') == ['true']
            self.lookups.append((term, user, archived))
            return 200, [g for g in self.rows.values() if bool(g['delete_at']) == archived
                         and (not user or user in g['member_ids'])
                         and (term in g['name'] or term in g['display_name'].lower())]
        payload = json.loads(body or b'{}')
        if method != 'GET':
            self.writes.append((method, route.path, payload))
        if len(parts) == 1:
            assert method == 'POST' and payload['allow_reference'] and payload['source'] == 'custom'
            if any(g['name'] == payload['name'] for g in self.rows.values()):
                return 400, {'id':'app.custom_group.unique_name'}
            return 201, self.add('created',payload['name'],payload['display_name'],
                                 [self.profiles[x] for x in payload['user_ids']], payload['description'])
        key = parts[1]
        g = self.rows[key]
        if len(parts) == 2:
            if method == 'GET':
                self.inspections.append(key)
            else:
                assert method == 'DELETE'
                g['delete_at'] = 7
            return 200, g
        if parts[2] == 'restore':
            assert method == 'POST'
            g['delete_at'] = 0
            return 200, g
        if parts[2] == 'patch':
            assert method == 'PUT'
            g.update(payload)
            return 200, g
        assert parts[2] == 'members'
        if method == 'GET':
            self.visits.append(key)
            return 200, dict(members=[self.profiles[uid] for uid in g['member_ids']],
                             total_member_count=g['member_count'])
        assert method in ('POST', 'DELETE')
        for uid in payload['user_ids']:
            if method == 'POST':
                assert uid not in g['member_ids']
                g['member_ids'].append(uid)
            else:
                g['member_ids'].remove(uid)
        g['member_count'] = len(g['member_ids'])
        return 200, [dict(group_id=key, user_id=uid, delete_at=0 if method=='POST' else 8)
                     for uid in payload['user_ids']]
