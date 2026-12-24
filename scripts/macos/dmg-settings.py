# Réglages de dmgbuild pour le .dmg de Tessera : la fenêtre, le fond (scripts/macos/dmg-background.svg, exporté en .tiff 1x + 2x),
# la place de chaque icône. Les coordonnées sont celles de la maquette figcraft (page 15) : centre de l'icône dans la fenêtre, en points.
# Lancé par scripts/package-macos.sh : dmgbuild -s ce_fichier -D app=… -D stage=… "Tessera 0.1.0" sortie.dmg
import os

app = defines["app"]      # noqa: F821  (fourni par dmgbuild)
stage = defines["stage"]  # noqa: F821  dossier avec README.txt et le lien

format = "UDZO"
filesystem = "HFS+"
files = [app, os.path.join(stage, "README.txt"), os.path.join(stage, "WEBSITE.webloc")]
symlinks = {"Applications": "/Applications"}
hide_extensions = [os.path.basename(app), "README.txt", "WEBSITE.webloc"]

background = defines["background"]  # noqa: F821
# the window frame: the 660 x 530 picture plus the title bar. The Finder of someone who shows the tab bar, path bar and status bar
# (about 80 points) hides the bottom of the picture: everything that matters sits in the top 450, the rest is only blueprint grid.
window_rect = ((200, 160), (660, 558))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
# Zoom fixed in the volume itself, so a Finder set to large icons / big text elsewhere does not move anything:
# the Finder reads these from the .DS_Store of this disc (read-only, so nobody's own view options overwrite them).
icon_size = 88
text_size = 12
label_pos = "bottom"
arrange_by = None
grid_offset = (0, 0)
grid_spacing = 100
scroll_position = (0, 0)
icon_locations = {
    os.path.basename(app): (165, 195),
    "Applications": (495, 195),
    "README.txt": (250, 338),
    "WEBSITE.webloc": (410, 338),
}
