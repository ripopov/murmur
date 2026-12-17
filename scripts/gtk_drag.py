"""Native X11 drag source for the attachment integration tests."""
import subprocess as sp
import sys
import time
from pathlib import Path


def source():
    import gi
    gi.require_version('Gtk', '3.0')
    gi.require_version('Gdk', '3.0')
    from gi.repository import Gdk, Gtk
    window = Gtk.Window(title='Test file source')
    window.set_decorated(False)
    window.move(2, 275)
    window.set_default_size(70, 55)
    entry = Gtk.Button(label='Drag')
    entry.drag_source_set(Gdk.ModifierType.BUTTON1_MASK,
                          [Gtk.TargetEntry.new('text/uri-list', 0, 0)], Gdk.DragAction.COPY)
    uris = [Path(filename).as_uri() for filename in sys.argv[1:]]
    entry.connect('drag-data-get', lambda _, __, selection, *args: selection.set_uris(uris))
    window.add(entry)
    window.show_all()
    Gtk.main()



def drag(files, *, target_y=300):
    from gui import xdo
    sender = sp.Popen([sys.executable, __file__, *files])
    try:
        xdo('search', '--sync', '--onlyvisible', '--name', 'Test file source')
        time.sleep(.5)
        xdo('mousemove', 37, 300, 'mousedown', 1)
        time.sleep(.2)
        for x in (51, 70, 100, 145, 215, 308, 526, 630, 694, 700):
            xdo('mousemove', x, 300 if x < 215 else target_y)
            time.sleep(.12)
        xdo('mouseup', 1)
        time.sleep(.8)
    finally:
        sender.terminate()
        sender.wait(timeout=5)



if __name__ == '__main__':
    source()
