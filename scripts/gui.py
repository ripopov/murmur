"""Isolated test users, REST observers and GPUI process helpers for Xvfb."""
import os
import runpy
import subprocess as sp
from contextlib import contextmanager
import time
import requests

assert os.environ.get('MURMUR_TEST_KEYRING') == 'isolated'
os.environ.pop('WAYLAND_DISPLAY', None)
BINARY = os.environ.get('MURMUR_TEST_BINARY', 'target/debug/murmur')
scenario = runpy.run_path('scripts/scenario')
data = scenario['seed'](12)
url = scenario['URL']
password = scenario['PASSWORD']
channel = data['channels'][0]
post = scenario['request']


def login(user):
    session = requests.Session()
    token = session.post(url+'users/login', json=dict(login_id=user, password=password), timeout=10).headers['Token']
    session.headers.update(Authorization='Bearer '+token)
    return session


def xdo(*args):
    return sp.check_output(['xdotool', *map(str, args)], text=True, timeout=30).strip()


reader = login(data['user'])
writer = login(data['author'])


def ensure_test_keyring():
    # A previous app process can outlive the isolated secrets daemon. Check for
    # its owner before any secret request activates a locked default daemon.
    home = os.environ['HOME']
    if (os.environ.get('MURMUR_TEST_KEYRING') != 'isolated'
            or os.environ['MURMUR_TEST_BUS'] != os.environ['DBUS_SESSION_BUS_ADDRESS']
            or os.environ['XDG_RUNTIME_DIR'] != home or os.environ['XDG_DATA_HOME'] != home+'/data'):
        raise RuntimeError('Expected the disposable bus and home from scripts/isolated-test')
    service = 'org.freedesktop.secrets'
    check = ['gdbus','call','--session','--dest',service,
             '--object-path','/org/freedesktop/secrets/aliases/default',
             '--method','org.freedesktop.DBus.Properties.Get','org.freedesktop.Secret.Collection','Locked']
    owner = sp.check_output(['gdbus','call','--session','--dest','org.freedesktop.DBus',
                            '--object-path','/org/freedesktop/DBus',
                            '--method','org.freedesktop.DBus.NameHasOwner',service], timeout=6)
    if owner.strip() == b'(true,)':
        # The daemon can lose its default collection before dropping the bus
        # name. An absent alias is not an unlocked collection. Recover using
        # the same disposable daemon path and require a successful check below.
        probe = sp.run(check, timeout=6, capture_output=True, check=False)
        if probe.returncode == 0 and probe.stdout.strip() == b'(<false>,)':
            return
    print('Restarting the isolated test keyring', flush=True)
    env = dict(os.environ, GIO_USE_VFS='local')
    for key in ['DISPLAY', 'WAYLAND_DISPLAY', 'GNOME_KEYRING_CONTROL']:
        env.pop(key, None)
    sp.run(['gnome-keyring-daemon','--control-directory',home+'/keyring',
            '--replace','--unlock','--components=secrets'],
           env=env, input=b'test', check=True, timeout=8, stdout=sp.DEVNULL)
    sp.run(['gdbus','wait','--session','--timeout','8',service], check=True)
    if sp.check_output(check, timeout=6).strip() != b'(<false>,)':
        raise RuntimeError('The isolated test keyring is locked')


def launch(*args):
    ensure_test_keyring()
    child = sp.Popen([BINARY, *args])
    win = xdo('search', '--onlyvisible', '--sync', '--pid', child.pid).splitlines()[0]
    xdo('windowfocus', win)
    time.sleep(2.5)
    return child, win



def click_in(window, x, y):
    xdo('mousemove', '--window', window, x, y, 'click', 1)
    time.sleep(.35)


def sign_in(window, user=data["user"], *, second=False):
    click_in(window, 734, 285 if second else 265)
    xdo('type', url.removesuffix('/api/v4/'))
    xdo('key', 'Tab')
    xdo('type', user)
    xdo('key', 'Tab')
    xdo('type', password)
    xdo('key', 'Return')
    time.sleep(3)


@contextmanager
def logged_in(*, resume=False):
    client, window = launch()
    try:
        if not resume:
            sign_in(window)
        yield window
        assert client.poll() is None
    finally:
        client.terminate()
        client.wait(timeout=5)


def history():
    data = reader.get(url+f'channels/{channel}/posts', timeout=10).json()
    return [data['posts'][i] for i in data['order']]


def wait_for(predicate, failure):
    for _ in range(40):
        if predicate():
            return
        time.sleep(.2)
    raise AssertionError(failure)


def wait_for_editor(expected):
    """Wait for a restored selection through the real desktop clipboard."""
    marker = sp.Popen(['xclip', '-selection', 'clipboard', '-in', '-quiet'],
                      stdin=sp.PIPE, stderr=sp.DEVNULL)
    try:
        marker.stdin.write(b'pending')
        marker.stdin.close()
        time.sleep(.1)

        def ready():
            xdo('key', 'ctrl+a', 'ctrl+c')
            time.sleep(.12)
            copied = sp.run(['xclip', '-selection', 'clipboard', '-out'],
                            stdout=sp.PIPE, stderr=sp.DEVNULL, timeout=3, check=False)
            return copied.returncode == 0 and copied.stdout.decode('utf-8') == expected

        wait_for(ready, 'Focused editor did not contain the expected text')
        xdo('key', 'Right')
    finally:
        if marker.poll() is None:
            marker.terminate()
        marker.wait(timeout=5)
