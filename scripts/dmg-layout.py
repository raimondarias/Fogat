# How the .dmg looks, for dmgbuild, which writes it without opening Finder:
#
#   dmgbuild -s scripts/dmg-layout.py -D app=<Fogat.app> Fogat <out.dmg>
import os.path

app = defines["app"]  # noqa: F821 (dmgbuild gives it)
here = os.path.abspath("apps/desktop/src-tauri")

format = "UDZO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(here, "icons", "icon.icns")
hide_extensions = [os.path.basename(app)]

# Its double size, dmg@2x.png, is taken from next to it.
background = os.path.join(here, "installer", "dmg.png")
# The image shows 660x420, plus the title bar.
window_rect = ((240, 180), (660, 448))
default_view = "icon-view"
show_toolbar = show_sidebar = show_status_bar = show_pathbar = show_tab_view = False
arrange_by = None
label_pos = "bottom"
icon_size = 112
text_size = 13
icon_locations = {os.path.basename(app): (168, 186), "Applications": (492, 186)}
