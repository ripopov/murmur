"""Loopback-only test double for optional APIs. Never alters Preview's configuration."""
from contextlib import contextmanager, nullcontext
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from http.cookies import SimpleCookie
import json
import os
import select
import socket
import threading
from urllib.parse import urlsplit


def session_token(headers):
    assert 'Authorization' not in headers
    cookie = SimpleCookie(headers.get('Cookie', '')).get('MMAUTHTOKEN')
    return cookie.value if cookie else ''


class Service(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def send(self, code, data, kind='application/json', token=None, cookies=()):
        self.send_response(code)
        if token:
            self.send_header('Token', token)
            if self.server.preview is None:
                cookies = [f'MMAUTHTOKEN={token}; Path=/; HttpOnly', 'MMCSRF=fixture-csrf; Path=/']
        for value in cookies:
            self.send_header('Set-Cookie', value)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def serve(self):
        # OAuth deauthorization is a site route. Only a fixture may handle it.
        site = self.path == '/oauth/deauthorize' and self.command == 'POST'
        if not site and not self.path.startswith('/api/v4/'):
            return self.send(404, b'{}')
        resource = self.path if site else self.path[len('/api/v4/'):]
        if resource.split('?')[0] == 'websocket':
            with self.server.websocket():
                if self.server.downstream:
                    return self.server.downstream(self)
                return self.stream()
        body = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        pass_through = ('Cookie', 'X-CSRF-Token', 'X-Requested-With', 'Accept', 'Accept-Language',
                        'Connection-Id', 'Authorization', 'Content-Type', 'User-Agent')
        headers = {k:self.headers[k] for k in pass_through if self.headers.get(k)}
        fake = self.server.fixture(self.command, resource, body, headers)
        if fake is not None:
            code, data, *token = fake
            if isinstance(data, bytes):
                kind, = token
                return self.send(code, data, kind)
            return self.send(code, json.dumps(data).encode(), token=token[0] if token else None)
        if site or self.server.preview is None:
            return self.send(404, b'{}')
        import requests
        upstream = f'http://127.0.0.1:{self.server.preview}{self.path}'
        response = requests.request(self.command, upstream, data=body, headers=headers,
                                    allow_redirects=False, timeout=15)
        self.send(response.status_code, response.content, response.headers.get('Content-Type', 'application/json'),
                  response.headers.get('Token'), response.raw.headers.getlist('Set-Cookie'))

    do_GET = do_POST = do_DELETE = do_PUT = do_PATCH = serve

    def stream(self):
        # Forward authenticated real-time updates from the disposable server.
        try:
            with socket.create_connection(('127.0.0.1',self.server.preview),timeout=10) as upstream:
                # Check the browser origin at the test boundary, then translate both
                # headers to Preview's site URL for the private upstream connection.
                assert self.headers['Origin'] == 'http://' + self.headers['Host']
                host = f'127.0.0.1:{self.server.preview}'
                self.headers.replace_header('Host', host)
                self.headers.replace_header('Origin', 'http://' + host)
                fields = ''.join(f'{k}: {v}\r\n' for k,v in self.headers.items())
                upstream.sendall(self.raw_requestline + fields.encode('latin1') + b'\r\n')
                while True:
                    for side in select.select([self.connection,upstream],[],[],1)[0]:
                        data = side.recv(65536)
                        if not data:
                            return
                        (upstream if side is self.connection else self.connection).sendall(data)
        except OSError:
            return


@contextmanager
def feature_server(url, fixture, *, websocket=nullcontext, downstream=None, alternate_loopback=False):
    if url is None:
        # Completely synthetic server. There is no upstream for unknown routes.
        assert downstream is not None
    else:
        assert os.environ.get('MURMUR_TEST_KEYRING') == 'isolated'
        assert urlsplit(url).hostname == '127.0.0.1'
    # Exercise non-localhost policy without sending any traffic off the machine.
    host = '127.0.0.2' if alternate_loopback else '127.0.0.1'
    with ThreadingHTTPServer((host,0), Service) as server:
        server.preview = urlsplit(url).port if url else None
        server.fixture = fixture
        server.websocket = websocket
        server.downstream = downstream
        threading.Thread(target=server.serve_forever,daemon=True).start()
        try:
            yield f'http://{host}:{server.server_port}/api/v4/'
        finally:
            server.shutdown()
