"""Synthetic GIPHY service for isolated desktop checks. No external traffic."""
from base64 import b64decode
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from threading import Event, Thread
from urllib.parse import parse_qs, urlsplit

SETTINGS = dict(EnableEmojiPicker='true', EnableGifPicker='true', GiphySdkKey='murmur-isolated-gifs')
COLORS = ((20, 161, 124), (194, 81, 151))

# Two 96 x 60 frames alternating the colors above every 450 ms. Keep the
# Windows smoke test independent of a native imaging library.
GIF = b64decode(
    'R0lGODlhYAA8AIEAABShfAAAAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQALQAAACwAAAAA'
    'YAA8AAAIewABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJ'
    'sqXLlzBjypxJs6bNmzhz6tzJs6fPn0CDCh1KtKjRo0iTKl3KtKnTp1CjSp1KtarVq1izat3KtavX'
    'r2DDih1LtqzZs2jTqs0aEAAh+QQBLQABACwAAAAAYAA8AIHCUZcAAAAAAAAAAAAIewABCBxIsKDB'
    'gwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkyhTqlzJsqXLlzBjypxJs6bNmzhz'
    '6tzJs6fPn0CDCh1KtKjRo0iTKl3KtKnTp1CjSp1KtarVq1izat3KtavXr2DDih1LtqzZs2jTqs0a'
    'EAA7')


def source(query, index, size=200):
    return f'https://media1.giphy.com/media/{query or "trending"}-{index}/{size}.gif?cid=abc&ct=g'


def message(query, index):
    return f'![{query or "Trending"} GIF {index}]({source(query, index)})'


class Fixture:
    def __init__(self):
        self.queries = []
        self.previews = []
        self.chosen = []
        self.errors = []
        self.release = Event()
        self.stale = Event()

    def reply(self, request):
        assert request.command == 'GET'
        assert not any(h in request.headers for h in ('Authorization', 'Cookie', 'Referer'))
        url = urlsplit(request.path)
        params = parse_qs(url.query, strict_parsing=True)
        if url.path.startswith('/media1.giphy.com/media/'):
            assert params == {'ct': ['g'], 'cid': ['abc']}
            if url.path.endswith('/100.gif'):
                self.previews.append(url.path)
            else:
                assert url.path.endswith('/200.gif')
                self.chosen.append('https:/' + request.path)
            return 200, GIF
        query = params.pop('q', [''])[0]
        if query:
            assert url.path == '/api.giphy.com/v1/gifs/search'
            lang, = params.pop('lang')
            assert len(lang) == 2 and lang.isalpha()
        else:
            assert url.path == '/api.giphy.com/v1/gifs/trending'
        offset = int(params.pop('offset')[0])
        assert params == dict(api_key=[SETTINGS['GiphySdkKey']], limit=['10'], rating=['g'])
        self.queries.append((query, offset))
        if query == 'slow':
            self.release.wait(10)
            self.stale.set()
        if query == 'retry' and self.queries.count(('retry', 0)) == 1:
            return 429, {'error': 'synthetic'}
        total = 0 if query == 'none' else 13
        items = [dict(title=f'{query or "Trending"} GIF {i}', images=dict(
            fixed_height=dict(url=source(query, i)),
            fixed_height_small=dict(url=source(query, i, 100))))
            for i in range(offset, min(offset + 10, total))]
        return 200, dict(data=items, pagination=dict(total_count=total))


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        try:
            status, data = self.server.fixture.reply(self)
        except Exception as error:
            self.server.fixture.errors.append(type(error).__name__)
            status, data = 400, {}
        image = isinstance(data, bytes)
        body = data if image else json.dumps(data).encode()
        try:
            self.send_response(status)
            self.send_header('Content-Type', 'image/gif' if image else 'application/json')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except ConnectionError:
            pass  # The picker may already have cancelled a stale request.


@contextmanager
def gif_server():
    with ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
        server.fixture = fixture = Fixture()
        Thread(target=server.serve_forever, daemon=True).start()
        os.environ['MURMUR_GIF_FIXTURE'] = str(server.server_port)
        try:
            yield fixture
        finally:
            fixture.release.set()
            del os.environ['MURMUR_GIF_FIXTURE']
            server.shutdown()
        assert not fixture.errors, fixture.errors
