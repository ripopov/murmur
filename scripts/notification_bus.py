"""A private test notification service shared by the Xvfb checks."""
from threading import Thread
import time
from gi.repository import Gio, GLib
from gui import wait_for, channel

service = 'org.freedesktop.Notifications'
path = '/' + service.replace('.', '/')
spec = Gio.DBusNodeInfo.new_for_xml(f'''<node>
<interface name="{service}">
  <method name="Notify">
    <arg type="s"/><arg type="u"/><arg type="s"/><arg type="s"/><arg type="s"/>
    <arg type="as"/><arg type="a{{sv}}"/><arg type="i"/>
    <arg type="u" direction="out"/>
  </method>
  <method name="CloseNotification"><arg type="u"/></method>
  <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
</interface></node>''')
conn = Gio.bus_get_sync(Gio.BusType.SESSION)
received = []
closed = []


def incoming(bus, sender, object_path, interface, method, params, invocation):
    if method == 'Notify':
        received.append(params.unpack())
        invocation.return_value(GLib.Variant('(u)', (len(received),)))
    else:
        closed.append(params.unpack()[0])
        invocation.return_value(None)


conn.register_object(path, spec.interfaces[0], incoming)
owner = conn.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
                       'RequestName', GLib.Variant('(su)',(service,4)), None, Gio.DBusCallFlags.NONE, 3000)
assert owner.unpack()[0] == 1, 'Expected a private test session'
Thread(target=GLib.MainLoop().run, daemon=True).start()


def action(ticket, key):
    time.sleep(.35)
    conn.emit_signal(None, path, service, 'ActionInvoked', GLib.Variant('(us)', (ticket,key)))

def expect(n, text):
    wait_for(lambda: len(received) >= n, f'Missing notification {n}, received {received}')
    app, _, _, title, body, buttons, hints, _ = received[n-1]
    assert app == 'Murmur' and text in body and channel not in body, received
    assert buttons == ['default','Open','read','Mark as read'], buttons
    assert hints['category'] == 'im.received'
    return title
