"""Isolated test users, REST observers and GPUI process helpers for Xvfb."""
import os
import runpy
import subprocess as sp
from contextlib import contextmanager
import time
import requests

assert os.environ.get('MURMUR_TEST_KEYRING') == 'isolated'
os.environ.pop('WAYLAND_DISPLAY', None)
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


def launch():
    child = sp.Popen(['target/debug/murmur'])
    win = xdo('search', '--onlyvisible', '--sync', '--pid', child.pid).splitlines()[0]
    xdo('windowfocus', win)
    time.sleep(2.5)
    return child, win



def click_in(window, x, y):
    xdo('mousemove', '--window', window, x, y, 'click', 1)
    time.sleep(.35)


def sign_in(window):
    for y, value in [(332, url.removesuffix('/api/v4/')), (415, data['user']), (457, password)]:
        click_in(window, 470, y)
        xdo('type', value)
    xdo('key', 'Return')
    time.sleep(3)


@contextmanager
def logged_in():
    client, window = launch()
    try:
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
