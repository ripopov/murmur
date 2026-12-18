"""WebSocket fixtures for server events unavailable on Mattermost Preview."""
import json
from queue import Empty, Queue
import select
from threading import Event
from uuid import uuid4
from feature_server import session_token
from wsproto import WSConnection, ConnectionType
from wsproto.events import AcceptConnection, CloseConnection, Ping, Request, TextMessage


class Events:
    def __init__(self):
        self.queue = Queue()
        self.connected = Event()

    def emit(self, event, **data):
        self.queue.put((event, data))

    def disconnect(self):
        self.connected.clear()
        self.queue.put(None)

    def __call__(self, handler):
        sock = handler.connection
        ws = WSConnection(ConnectionType.SERVER)
        ws.initiate_upgrade_connection(
            [(k.lower().encode(), v.encode()) for k, v in handler.headers.items()], handler.path)
        assert any(isinstance(ev, Request) for ev in ws.events())
        sock.sendall(ws.send(AcceptConnection()))
        seq = 0

        def send(**body):
            sock.sendall(ws.send(TextMessage(data=json.dumps(body))))

        while True:
            if select.select([sock], [], [], .045)[0]:
                try:
                    data = sock.recv(65536)
                except ConnectionResetError:
                    # Windows can close the socket with a reset on process exit.
                    return
                if not data:
                    return
                ws.receive_data(data)
                for event in ws.events():
                    if isinstance(event, CloseConnection):
                        return
                    if isinstance(event, Ping):
                        sock.sendall(ws.send(event.response()))
                    if isinstance(event, TextMessage) and seq > 0:
                        action = json.loads(event.data)
                        if action['action'] == 'ping':
                            send(status='OK', seq_reply=action['seq'], data=dict(text='pong'))
                    if isinstance(event, TextMessage) and seq == 0:
                        challenge = json.loads(event.data)
                        assert challenge['action'] == 'authentication_challenge'
                        assert session_token(handler.headers) == challenge['data']['token']
                        assert handler.headers['Origin'] == 'http://' + handler.headers['Host']
                        send(status='OK', seq_reply=challenge['seq'])
                        send(event='hello', seq=seq, data=dict(connection_id=uuid4().hex))
                        seq += 1
                        self.connected.set()
            if seq > 0:
                try:
                    entry = self.queue.get_nowait()
                except Empty:
                    continue
                if entry is None:
                    sock.sendall(ws.send(CloseConnection(code=1001)))
                    return
                name, payload = entry
                send(event=name, seq=seq, data=payload)
                seq += 1
