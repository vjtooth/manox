"""Draws every Manox icon: a speech bubble whose two slots form an "m" and turn into eyes.

Run from the repository root after a change of the mark: python scripts/icons.py (needs Pillow).
"""

import os

from PIL import Image, ImageDraw

S = 1024  # drawn large, then scaled down
K = S / 100

ORANGE, BLUE, GREEN, AMBER, RED = "#ff5a1f", "#3d7bff", "#1fb866", "#f5a800", "#e5263c"
OPEN = 110  # the slot runs through the lower edge
M = [(38, OPEN), (38, OPEN)]
EYES = [(28, 54), (28, 54)]
SHUT = [(41, 48), (41, 48)]


def mark(color, slots, size):
    mask = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(mask)
    d.rounded_rectangle([0, 0, S - 1, 84 * K], 24 * K, fill=255)
    d.polygon([(0, 40 * K), (30 * K, 40 * K), (30 * K, 84 * K), (0, S)], fill=255)
    for x, (top, bottom) in zip((30, 59), slots):
        d.rounded_rectangle([x * K, top * K, (x + 12) * K, bottom * K], 2 * K, fill=0)
    # Scaling the mask alone keeps the colour of half-transparent edge pixels.
    small = Image.new("RGBA", (size, size), color)
    small.putalpha(mask.resize((size, size), Image.Resampling.BOX if size < 64 else Image.Resampling.LANCZOS))
    return small


TRAY = {
    "idle": (ORANGE, M),
    "listen-0": (BLUE, EYES),
    "listen-1": (BLUE, SHUT),
    "speak-0": (GREEN, [(50, OPEN), (30, OPEN)]),
    "speak-1": (GREEN, [(38, OPEN), (44, OPEN)]),
    "speak-2": (GREEN, [(28, OPEN), (54, OPEN)]),
    "work-0": (ORANGE, M),
    "work-1": (ORANGE, [(22, OPEN), (50, OPEN)]),
    "work-2": (ORANGE, [(36, OPEN), (36, OPEN)]),
    "work-3": (ORANGE, [(50, OPEN), (22, OPEN)]),
    "confirm-0": (AMBER, EYES),
    "confirm-1": (AMBER, [(14, 40), (14, 40)]),  # looks up, where the DeskDive card is
    "error": (RED, SHUT),
}

os.makedirs("icons/tray", exist_ok=True)
for name, (color, slots) in TRAY.items():
    mark(color, slots, 32).save(f"icons/tray/{name}.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [mark(ORANGE, M, s) for s in sizes]
images[-1].save("icons/icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
mark(ORANGE, M, 512).save("icons/icon.png", optimize=True)
mark(ORANGE, M, 1024).save("icons/icon.icns")
