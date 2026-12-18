"""Offer the same clipboard item in HTML and text on disposable test desktops."""
from contextlib import contextmanager
import os
from threading import Event, Thread


def windows(window, html, plain):
    import win32clipboard as clip
    # Offsets in CF_HTML are bytes, including for non-ASCII fragments.
    prefix = b'<html><body><!--StartFragment-->'
    suffix = b'<!--EndFragment--></body></html>'
    header = (b'Version:0.9\r\nStartHTML:%010d\r\nEndHTML:%010d\r\n'
              b'StartFragment:%010d\r\nEndFragment:%010d\r\n')
    start = len(header % (0, 0, 0, 0))
    content = html.encode('utf-8')
    begin = start + len(prefix)
    end = begin + len(content)
    data = header % (start, end + len(suffix), begin, end) + prefix + content + suffix
    clip.OpenClipboard(window)
    try:
        clip.EmptyClipboard()
        clip.SetClipboardText(plain, clip.CF_UNICODETEXT)
        clip.SetClipboardData(clip.RegisterClipboardFormat('HTML Format'), data + b'\0')
    finally:
        clip.CloseClipboard()


@contextmanager
def contents(window, html, plain, *, delayed=False):
    if os.name == 'nt':
        assert os.environ.get('MURMUR_DESKTOP_RUNNER') == 'github-hosted'
        windows(window, html, plain)
        yield
        return
    from select import select
    from Xlib import X, Xatom, display, protocol
    assert os.environ.get('MURMUR_TEST_KEYRING') == 'isolated'
    owner = display.Display()
    root = owner.screen().root
    host = root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
    selection, targets, text, markup = map(owner.intern_atom,
                                            ['CLIPBOARD', 'TARGETS', 'UTF8_STRING', 'text/html'])
    formats = {text: plain.encode(), markup: html.encode()}
    host.set_selection_owner(selection, X.CurrentTime)
    owner.sync()
    assert owner.get_selection_owner(selection).id == host.id
    request, resume, stop = Event(), Event(), Event()

    def respond():
        while not stop.is_set():
            if not owner.pending_events() and not select([owner], [], [], .08)[0]:
                continue
            e = owner.next_event()
            if e.type == X.SelectionClear:
                return
            if e.type != X.SelectionRequest:
                continue
            prop = e.property or e.target
            if e.target == targets:
                e.requestor.change_property(prop, Xatom.ATOM, 32, [targets, text, markup])
            elif e.target in formats:
                if e.target == markup and delayed:
                    request.set()
                    assert resume.wait(6)
                e.requestor.change_property(prop, e.target, 8, formats[e.target])
            else:
                prop = X.NONE
            e.requestor.send_event(protocol.event.SelectionNotify(
                time=e.time, requestor=e.requestor, selection=e.selection,
                target=e.target, property=prop))
            owner.flush()

    worker = Thread(target=respond, daemon=True)
    worker.start()
    try:
        yield request, resume
    finally:
        resume.set()
        stop.set()
        worker.join(timeout=8)
        assert not worker.is_alive()
        owner.close()
