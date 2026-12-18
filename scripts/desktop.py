"""Drive the Murmur process on a disposable X11 or Windows test desktop."""
from contextlib import contextmanager
import os
from pathlib import Path
import subprocess as sp
import time


def wait_for(predicate, failure, seconds=15):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        result = predicate()
        if result:
            return result
        time.sleep(.15)
    raise AssertionError(failure)


def xdo(*args):
    return sp.check_output(['xdotool', *map(str, args)], text=True, timeout=30).strip()


class X11:
    def __init__(self, process):
        self.window = xdo('search', '--onlyvisible', '--sync', '--pid', process.pid).splitlines()[0]
        xdo('windowfocus', self.window)
        self.width, self.height = 960, 680
        xdo('windowsize', self.window, self.width, self.height)

    def wait_for_content(self):
        # A software Vulkan device can accept input with a completely blank
        # surface. Check the actual client before driving the sign-in form.
        grid = [(x, y) for y in range(20, self.height, 29)
                for x in range(20, self.width, 31)]
        wait_for(lambda: len(set(self.pixels(grid))) >= 3, 'Blank X11 sign-in window')
        print('X11 sign-in window rendered', flush=True)

    def pixels(self, points):
        from PIL import ImageGrab
        geometry = xdo('getwindowgeometry', '--shell', self.window)
        fields = dict(line.split('=', 1) for line in geometry.splitlines() if '=' in line)
        left, top = int(fields['X']), int(fields['Y'])
        image = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
        return [image.getpixel((left + x, top + y))[:3] for x, y in points]

    def click(self, x, y):
        xdo('mousemove', '--window', self.window, x, y, 'click', 1)
        time.sleep(.35)

    def type(self, text):
        xdo('type', text)

    def key(self, key):
        xdo('key', key)
        time.sleep(.2)


class Windows:
    """Post events only to the client window owned by the launched PID."""
    def __init__(self, process):
        import ctypes
        import win32gui as gui
        import win32process
        import win32con as keys
        self.gui = gui
        self.keys = keys
        self.pid = process.pid
        self.owner = lambda w: win32process.GetWindowThreadProcessId(w)[1]

        def find():
            assert process.poll() is None, 'Client exited during startup'
            matches = []

            def visit(w, _):
                if (self.owner(w) == self.pid and gui.IsWindowVisible(w)
                        and gui.GetWindowText(w) == 'Murmur'):
                    matches.append(w)
                return True

            gui.EnumWindows(visit, None)
            return matches[0] if matches else None

        self.window = wait_for(find, 'Missing Murmur window', seconds=60)
        time.sleep(.75)
        dpi = ctypes.windll.user32.GetDpiForWindow(ctypes.c_void_p(self.window))
        assert dpi > 0
        self.scale = dpi / 96
        self.top = 34  # GPUI Kit TitleBar in logical pixels
        width, height = round(960 * self.scale), round((680 + self.top) * self.scale)
        x, y, r, b = gui.GetWindowRect(self.window)
        _, _, cw, ch = gui.GetClientRect(self.window)
        gui.MoveWindow(self.window, 10, 10, width + r - x - cw, height + b - y - ch, True)
        # Windows can constrain the requested outer bounds to the work area.
        # Measure the actual client in logical pixels after the resize settles.
        time.sleep(1)
        _, _, cw, ch = gui.GetClientRect(self.window)
        self.width, self.height = round(cw / self.scale), round(ch / self.scale) - self.top
        print(f'Murmur client {self.width} x {self.height}, {dpi} dpi', flush=True)
        assert self.width >= 860 and self.height >= 620, 'Insufficient desktop area'

    def pixels(self, points):
        import ctypes
        assert self.owner(self.window) == self.pid
        # The hosted desktop may have an empty visible clip region. Capture
        # only our client's content in a memory DC, independent of occlusion.
        gui = self.gui
        _, _, width, height = gui.GetClientRect(self.window)
        source = gui.GetDC(self.window)
        try:
            dc = gui.CreateCompatibleDC(source)
            bitmap = gui.CreateCompatibleBitmap(source, width, height)
        finally:
            gui.ReleaseDC(self.window, source)
        previous = gui.SelectObject(dc, bitmap)
        try:
            # PW_CLIENTONLY | PW_RENDERFULLCONTENT
            ok = ctypes.windll.user32.PrintWindow(
                ctypes.c_void_p(self.window), ctypes.c_void_p(int(dc)), 3)
            assert ok, 'Could not render the client surface'
            result = []
            for x, y in points:
                color = gui.GetPixel(dc, round(x * self.scale), round((y + self.top) * self.scale))
                assert 0 <= color <= 0xffffff, 'Could not read the client bitmap'
                result.append((color & 255, (color >> 8) & 255, (color >> 16) & 255))
            return result
        finally:
            gui.SelectObject(dc, previous)
            gui.DeleteObject(bitmap)
            gui.DeleteDC(dc)

    def caption(self, distance, expected, *, click=True):
        # A caption click travels through WM_NCHITTEST and non-client input.
        # Resolve the hit through the real frame instead of sending WM_CLOSE.
        gui, keys = self.gui, self.keys
        assert self.owner(self.window) == self.pid
        width = gui.GetClientRect(self.window)[2]
        x, y = width - round(distance * self.scale), round(self.top / 2 * self.scale)
        sx, sy = gui.ClientToScreen(self.window, (x, y))
        pos = (sx & 0xffff) | ((sy & 0xffff) << 16)
        for _ in range(8):
            self.post(keys.WM_MOUSEMOVE, 0, x | (y << 16))
            time.sleep(.15)
            hit = gui.SendMessage(self.window, keys.WM_NCHITTEST, 0, pos)
            if hit == expected:
                break
        assert hit == expected, f'Caption at ({x}, {y}) hit {hit}, expected {expected}'
        if click:
            self.post(keys.WM_NCLBUTTONDOWN, hit, pos)
            time.sleep(.1)
            self.post(keys.WM_NCLBUTTONUP, hit, pos)
            time.sleep(.6)

    def check_caption(self):
        gui, keys = self.gui, self.keys

        def state():
            return gui.GetWindowPlacement(self.window)[1]

        self.caption(260, keys.HTCAPTION, click=False)
        self.caption(51, keys.HTMAXBUTTON)
        wait_for(lambda: state() == keys.SW_SHOWMAXIMIZED, 'Maximize failed')
        self.caption(51, keys.HTMAXBUTTON)
        wait_for(lambda: state() == keys.SW_SHOWNORMAL, 'Restore failed')
        self.caption(85, keys.HTMINBUTTON)
        wait_for(lambda: gui.IsIconic(self.window), 'Minimize failed')
        gui.ShowWindow(self.window, keys.SW_RESTORE)
        wait_for(lambda: state() == keys.SW_SHOWNORMAL, 'Could not restore minimized window')
        time.sleep(1)
        print('Native title bar drag area, maximize, restore and minimize passed', flush=True)

    def check_theme_accessibility(self, page):
        assert self.owner(self.window) == self.pid
        sp.run(['powershell.exe', '-NoProfile', '-NonInteractive', '-File',
                'scripts/check-theme-reader.ps1', '-WindowHandle', str(int(self.window)),
                '-ClientId', str(self.pid), '-Page', page], check=True, timeout=30)

    def post(self, msg, wparam=0, lparam=0):
        assert self.owner(self.window) == self.pid
        self.gui.PostMessage(self.window, msg, wparam, lparam)

    def click(self, x, y):
        pos = round(x * self.scale) | (round((y + self.top) * self.scale) << 16)
        self.post(self.keys.WM_MOUSEMOVE, 0, pos)
        time.sleep(.08)
        self.post(self.keys.WM_LBUTTONDOWN, self.keys.MK_LBUTTON, pos)
        time.sleep(.08)
        self.post(self.keys.WM_LBUTTONUP, 0, pos)
        time.sleep(.35)

    def type(self, text):
        assert text.isascii()
        for char in text:
            self.post(self.keys.WM_CHAR, ord(char), 1)
            time.sleep(.025)

    def key(self, key):
        import win32api
        vk = getattr(self.keys, 'VK_' + key.upper())
        param = 1 | (win32api.MapVirtualKey(vk, 0) << 16)
        self.post(self.keys.WM_KEYDOWN, vk, param)
        self.post(self.keys.WM_KEYUP, vk, param | 0xC0000000)
        time.sleep(.2)


@contextmanager
def hosted_animations(windows):
    """Ensure the animated GIF path is exercised even on a headless Win32 VM.

    GPUI Kit honors SPI_GETCLIENTAREAANIMATION at startup. Confine the
    temporary session preference to our disposable hosted test desktop.
    Use no SPIF_UPDATEINIFILE or broadcast and restore it on every exit.
    """
    if not windows:
        yield
        return
    if os.environ.get('GITHUB_ACTIONS') != 'true' or os.environ.get('MURMUR_DESKTOP_RUNNER') != 'github-hosted':
        raise RuntimeError('Use a disposable hosted Windows runner')
    import ctypes
    from ctypes import wintypes
    system = ctypes.windll.user32.SystemParametersInfoW
    system.argtypes = [wintypes.UINT, wintypes.UINT, ctypes.c_void_p, wintypes.UINT]
    system.restype = wintypes.BOOL

    def enabled():
        state = wintypes.BOOL()
        if not system(0x1042, 0, ctypes.byref(state), 0):
            raise ctypes.WinError()
        return bool(state.value)

    original = enabled()
    print(f'Windows client animations at launch: {original}', flush=True)
    try:
        if not original and not system(0x1043, 0, 1, 0):
            raise ctypes.WinError()
        assert enabled(), 'Client animations disabled on hosted runner'
        yield
    finally:
        if not original and not system(0x1043, 0, 0, 0):
            raise ctypes.WinError()
        assert enabled() == original, 'Animation preference was not restored'


@contextmanager
def desktop():
    windows = os.name == 'nt'
    if not windows:
        if os.environ.get('MURMUR_TEST_KEYRING') != 'isolated':
            raise RuntimeError('Run under Xvfb with scripts/isolated-test')
        os.environ.pop('WAYLAND_DISPLAY', None)
    default = Path('target/debug') / ('murmur.exe' if windows else 'murmur')
    binary = Path(os.environ.get('MURMUR_TEST_BINARY', default))
    # DirectComposition's WS_EX_NOREDIRECTIONBITMAP windows do not keep
    # a GDI-readable surface. Use GPUI's HWND swap chain for this test.
    env = dict(os.environ, GPUI_DISABLE_DIRECT_COMPOSITION='1') if windows else None
    with hosted_animations(windows), sp.Popen([binary], env=env) as client:
        try:
            driver = (Windows if windows else X11)(client)
            time.sleep(2.5)
            if isinstance(driver, X11):
                driver.wait_for_content()
            yield driver
            assert client.poll() is None
            if windows:
                # Signed-in Windows sessions default to Keep running on close.
                driver.check_caption()
                driver.caption(17, driver.keys.HTCLOSE)
                wait_for(lambda: not driver.gui.IsWindowVisible(driver.window),
                         'Closing the window did not hide it to the tray')
                assert client.poll() is None and driver.owner(driver.window) == client.pid
                driver.gui.ShowWindow(driver.window, driver.keys.SW_SHOW)
                wait_for(lambda: driver.gui.IsWindowVisible(driver.window),
                         'Could not show the background window')
                time.sleep(.8)
                print('Close to tray and native restore passed', flush=True)
            driver.click(241, driver.height - 35)  # Account menu
            driver.click(232, driver.height - 103)  # Quit Murmur
            assert client.wait(timeout=15) == 0
            print('Explicit Quit closed the desktop client', flush=True)
        finally:
            if client.poll() is None:
                client.kill()
