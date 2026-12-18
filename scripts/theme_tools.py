"""Drive Mattermost theme controls on the disposable X11 test desktop."""
import json
import subprocess as sp
import time

from av import region
from gui import reader, url, wait_for, xdo

path = url + 'users/me/preferences'


def key(name, delay=.42):
    xdo('key', name)
    time.sleep(delay)


def expect(window, hexcode, x=5, y=8):
    def matches():
        pixel = region(window, x, y, 1, 1).getpixel((0, 0))
        return all(abs(a - b) <= 2 for a, b in zip(pixel, bytes.fromhex(hexcode)))
    wait_for(matches, f'{hexcode} missing at {x},{y}')


def prefs():
    values = reader.get(path, timeout=6).json()
    return {i['name']: json.loads(i['value']) for i in values if i['category'] == 'theme'}


def clipboard():
    key('ctrl+c')
    return json.loads(sp.check_output(['xclip', '-selection', 'clipboard', '-o'], timeout=3))


def paste(doc):
    proc = sp.Popen(['xclip', '-selection', 'clipboard', '-in', '-quiet'],
                    stdin=sp.PIPE, stderr=sp.DEVNULL)
    try:
        proc.stdin.write(json.dumps(doc).encode())
        proc.stdin.close()
        time.sleep(.15)
        key('ctrl+v')
        time.sleep(.3)
    finally:
        if proc.poll() is None:
            proc.terminate()
        proc.wait(timeout=4)


def enter():
    key('ctrl+alt+a')
    key('alt+m')
    time.sleep(.35)


def save():
    before = prefs()
    key('ctrl+Return')
    assert prefs() == before, 'Review wrote to the server'
    key('ctrl+Return')
    time.sleep(.65)
