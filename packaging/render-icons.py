"""Build Windows and Avalonia icons from the same scalable Linux artwork."""
from io import BytesIO
from pathlib import Path
from struct import pack

import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

assets = Path(__file__).resolve().parents[1] / "BingWallpaper.Desktop" / "Assets"
source = Rsvg.Handle.new_from_file(str(assets / "App.svg"))
sizes = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
directory = pack("<HHH", 0, 1, len(sizes))
payload = bytearray()
for size in sizes:
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    view = Rsvg.Rectangle()
    view.width = view.height = size
    source.render_document(cairo.Context(surface), view)
    png = BytesIO()
    surface.write_to_png(png)
    data = png.getvalue()
    offset = 6 + 16 * len(sizes) + len(payload)
    directory += pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
    payload.extend(data)
    if size == 256:
        (assets / "App.png").write_bytes(data)
(assets / "App.ico").write_bytes(directory + payload)
