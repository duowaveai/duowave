# The window of tests/linux.rs: what a press may meet in GTK, and where each thing is drawn, by GTK's own word.
# `window.py 3` or `window.py 4`. A word on the input shows the next thing: `window`, `popover`, `menu` (GTK 3), `dialog`.
# The places come back one a line, X, Y and the name with tabs between them, and an empty line ends them. A thing whose
# name no program can read has none.
import sys

import gi

KIND = sys.argv[1]
OLD = KIND == "3"
gi.require_version("Gtk", KIND + ".0")
if not OLD:
    gi.require_version("GdkX11", "4.0")
from gi.repository import Gio, GLib, Gtk  # noqa: E402


def place(widget):
    if OLD:
        top = widget.get_toplevel()
        x, y = widget.translate_coordinates(top, widget.get_allocated_width() // 2, widget.get_allocated_height() // 2)
        _, left, up = top.get_window().get_origin()
        return left + x, up + y
    # GTK 4 tells no place on the screen: the X server knows where the surface stands.
    from gi.repository import GdkX11, Graphene  # noqa: F401 (GdkX11 gives the surface its `get_xid`)
    from Xlib import display

    native = widget.get_native()
    _, point = widget.compute_point(native, Graphene.Point().init(widget.get_width() / 2, widget.get_height() / 2))
    inside = native.get_surface_transform()
    server = display.Display()
    surface = server.create_resource_object("window", native.get_surface().get_xid())
    at = server.screen().root.translate_coords(surface, 0, 0)
    return int(at.x + inside[0] + point.x), int(at.y + inside[1] + point.y)


class Page:
    def __init__(self, app):
        self.window = Gtk.ApplicationWindow(application=app, title=f"Test window {KIND}")
        self.window.set_default_size(500, 300)
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        self.places = [(self.button("Send message"), "Send message")]
        remember = Gtk.CheckButton(label="Remember me")
        self.add(remember)
        self.places.append((remember, "Remember me"))
        actions = Gio.Menu()
        actions.append("Delete all", "app.delete")
        actions.append("Keep", "app.keep")
        for name in ("delete", "keep"):
            app.add_action(Gio.SimpleAction.new(name, None))
        self.more = Gtk.MenuButton(menu_model=actions)
        self.add(self.more)
        # The popover opens over these: what is under it must not be read.
        for name in ("Pay", "Order", "Publish"):
            self.places.append((self.button(name), name))
        if OLD:
            self.window.add(self.box)
            self.box.pack_start(self.notebook(), False, False, 0)
            self.window.show_all()
        else:
            self.window.set_child(self.box)
            self.window.present()

    def add(self, widget):
        if OLD:
            self.box.pack_start(widget, False, False, 0)
        else:
            self.box.append(widget)

    def button(self, name):
        button = Gtk.Button(label=name)
        self.add(button)
        return button

    # A page with a button that floats over a list: GTK 3 gives the list where the button is drawn.
    def notebook(self):
        rows = Gtk.ListBox()
        for number in range(3):
            rows.add(Gtk.Label(label=f"Row {number}"))
        floating = Gtk.Button(label="Buy now", halign=Gtk.Align.END, valign=Gtk.Align.END)
        page = Gtk.Overlay()
        page.add(rows)
        page.add_overlay(floating)
        book = Gtk.Notebook()
        book.append_page(page, Gtk.Label(label="First"))
        book.append_page(Gtk.Button(label="Hidden"), Gtk.Label(label="Second"))
        self.places.append((floating, "Buy now"))
        return book

    def show_popover(self):
        popover = self.more.get_popover()
        popover.popup()
        return [(item, name) for item, name in items_of(popover)]

    def show_menu(self):
        self.more.get_popover().popdown()
        menu = Gtk.Menu(attach_widget=self.window)
        names = ("Copy", "Erase the disk")
        items = [Gtk.MenuItem(label=name) for name in names]
        for item in items:
            menu.append(item)
        menu.show_all()
        menu.popup_at_widget(self.more, 7, 1, None)
        self.menu = menu
        return list(zip(items, names))

    def show_dialog(self):
        if OLD:
            self.menu.popdown()
        else:
            self.more.get_popover().popdown()
        dialog = Gtk.Dialog(title="Really?", transient_for=self.window, modal=True)
        answers = [(dialog.add_button(name, number), name) for number, name in enumerate(("Cancel", "Delete forever"))]
        dialog.set_default_response(1)
        dialog.show_all() if OLD else dialog.present()
        return answers


def items_of(widget):
    children = widget.get_children() if OLD and isinstance(widget, Gtk.Container) else []
    if not OLD:
        child = widget.get_first_child()
        while child:
            children.append(child)
            child = child.get_next_sibling()
    if type(widget).__name__ == "ModelButton" or widget.get_name() == "GtkModelButton":
        # GTK 4 gives a menu's items no name.
        text = widget.get_property("text")
        return [(widget, text if OLD else "")]
    return [item for child in children for item in items_of(child)]


def tell(things):
    for widget, name in things:
        print(*place(widget), name, sep="\t")
    print(flush=True)
    return GLib.SOURCE_REMOVE


def main():
    app = Gtk.Application(application_id=f"org.duowave.Test{KIND}")
    pages = []

    def asked(_channel, _condition):
        word = sys.stdin.readline().strip()
        if not word:
            app.quit()
            return False
        things = pages[0].places if word == "window" else getattr(pages[0], "show_" + word)()
        # Drawn and in its place first: a popover grows into its own.
        GLib.timeout_add(600, tell, things)
        return True

    app.connect("activate", lambda _: pages or pages.append(Page(app)))
    GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, asked)
    app.run([])


main()
