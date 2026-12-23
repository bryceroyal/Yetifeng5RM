"""The theme preview screens (main, menu, scan), drawn by the firmware's own code.

The simulator runs the firmware's real main-screen and menu code and records
which theme role each pixel is drawn in (a "role map"). Colouring a role map
with a theme gives exactly the pixels the radio draws with that theme. The
maps are kept in theme_screens.json, used by install_themes.py --preview and
built into UV-5RM_Channels.html.

    python3 source-changes/theme_screens.py make     # redraw after changing a screen's code
    python3 source-changes/theme_screens.py check    # are the maps up to date?

`make` needs Rust (it builds and runs the simulator).
"""
import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
FW = os.path.join(HERE, "..", "firmware-source")
LOGO = os.path.join(HERE, "..", "yeti_logo.rgb565")
JSON_PATH = os.path.join(HERE, "theme_screens.json")
W, H = 160, 128
SCREENS = ("main", "menu", "scan")
ROLE_BACKDROP = 15
# Pixel codes in a map: 0-28 theme role, 30+ a fixed colour from "lit",
# 100+ the logo backdrop at that brightness (0..93).
LIT_BASE, BACKDROP_BASE = 30, 100

# What the maps are drawn from: if any of these change, run `make` again.
SOURCES = [
    os.path.join(FW, "src", "ui", f) for f in ("standby.rs", "list.rs", "font.rs", "icons.rs", "backdrop.rs", "theme.rs", "scan.rs")
] + [os.path.join(FW, "theme.rs"), os.path.join(FW, "rx_meter.rs"), os.path.join(HERE, "simulator", "screens.rs"), LOGO]


def sources_hash():
    h = hashlib.sha256()
    for p in SOURCES:
        h.update(os.path.basename(p).encode() + b"\0" + open(p, "rb").read())
    return h.hexdigest()[:16]


def make():
    sim = os.path.join(HERE, "simulator")
    target = os.path.join(tempfile.gettempdir(), "uv5rm-sim-target")
    subprocess.run(["cargo", "build", "--release", "--quiet", "--target-dir", target], cwd=sim, check=True)
    with tempfile.TemporaryDirectory() as tmp:
        raw = os.path.join(tmp, "maps.json")
        subprocess.run([os.path.join(target, "release", "sim"), "--rolemap", raw, LOGO], check=True)
        j = json.load(open(raw))
    logo = base64.b64decode(j["logo"])
    out = {
        "note": "Made by theme_screens.py make from the firmware's own drawing code. Do not edit.",
        "sources": sources_hash(),
        "w": W, "h": H,
        "lit": j["lit"],
        "codes": "0-28 theme role, 30+ fixed colour from lit, 100+ logo backdrop at brightness code-100",
    }
    for name in SCREENS:
        px = bytearray(base64.b64decode(j[name]))
        for i, v in enumerate(px):
            if v == 29:
                px[i] = BACKDROP_BASE + logo[i]
        out[name] = base64.b64encode(zlib.compress(bytes(px), 9)).decode()
    with open(JSON_PATH, "w") as f:
        json.dump(out, f, indent=0)
        f.write("\n")
    print("wrote", JSON_PATH)


def load():
    return json.load(open(JSON_PATH))


def check(maps=None):
    """Fails if a screen's code or the logo changed since the maps were made."""
    maps = maps or load()
    if maps["sources"] != sources_hash():
        raise SystemExit(
            "theme_screens.json is out of date: a screen's code or the logo changed. "
            "Run: python3 source-changes/theme_screens.py make"
        )


def _mix(a, b, y):
    """backdrop.rs's dim(): from a to b by y*11/1024, per RGB565 channel, as integers."""
    out = 0
    for shift, mask in ((11, 0x1F), (5, 0x3F), (0, 0x1F)):
        x, z = (a >> shift) & mask, (b >> shift) & mask
        q = (z - x) * y * 11
        q = q // 1024 if q >= 0 else -((-q) // 1024)
        out |= ((x + q) & mask) << shift
    return out


def render(maps, name, cols):
    """The screen `name` as RGB565 pixels, drawn with theme colours `cols` (29 values)."""
    px = zlib.decompress(base64.b64decode(maps[name]))
    lit = [int(v, 16) for v in maps["lit"]]
    out = []
    for v in px:
        if v >= BACKDROP_BASE:
            out.append(_mix(cols[0], cols[ROLE_BACKDROP], v - BACKDROP_BASE))
        elif v >= LIT_BASE:
            out.append(lit[v - LIT_BASE])
        else:
            out.append(cols[v])
    return out


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "make":
        make()
    elif cmd == "check":
        check()
        print("theme_screens.json is up to date")
    else:
        print(__doc__)
