# Petite fenêtre GTK de Capto (Linux) : la capture à glisser vers un dossier,
# un courriel ou un site web. Se ferme après le dépôt, ou avec Échap.
#   python3 fenetre.py <fichier> <titre>
import sys
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk

chemin, titre = sys.argv[1], sys.argv[2]
uri = GLib.filename_to_uri(chemin, None)

fenetre = Gtk.Window(title="Capto")
fenetre.set_keep_above(True)
fenetre.set_resizable(False)
fenetre.set_position(Gtk.WindowPosition.MOUSE)
fenetre.connect("destroy", Gtk.main_quit)
fenetre.connect("key-press-event", lambda w, e: e.keyval == Gdk.KEY_Escape and w.destroy())

boite = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
boite.set_border_width(12)
apercu = None
try:
    apercu = GdkPixbuf.Pixbuf.new_from_file_at_scale(chemin, 260, 180, True)
    boite.pack_start(Gtk.Image.new_from_pixbuf(apercu), False, False, 0)
except GLib.Error:
    boite.pack_start(Gtk.Image.new_from_icon_name("video-x-generic", Gtk.IconSize.DIALOG), False, False, 0)
boite.pack_start(Gtk.Label(label=titre), False, False, 0)

source = Gtk.EventBox()
source.add(boite)
source.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
source.drag_source_add_uri_targets()
source.connect("drag-data-get", lambda w, c, donnees, i, t: donnees.set_uris([uri]))
if apercu is not None:
    petit = apercu.scale_simple(max(1, apercu.get_width() // 2), max(1, apercu.get_height() // 2), GdkPixbuf.InterpType.BILINEAR)
    source.connect("drag-begin", lambda w, c: Gtk.drag_set_icon_pixbuf(c, petit, 0, 0))
# Déposée ailleurs : la fenêtre a fini son travail (annulé : elle reste).
source.connect("drag-end", lambda w, c: Gdk.drag_drop_succeeded(c) and fenetre.destroy())
fenetre.add(source)
fenetre.show_all()
GLib.timeout_add_seconds(120, fenetre.destroy)
Gtk.main()
