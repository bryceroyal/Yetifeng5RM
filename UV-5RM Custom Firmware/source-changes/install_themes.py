"""Install colour themes on a radio running the custom firmware.

    python3 source-changes/install_themes.py /dev/ttyUSB0            # all of themes/
    python3 source-changes/install_themes.py /dev/ttyUSB0 themes/05-light.txt ...
    python3 source-changes/install_themes.py --check                 # validate only
    python3 source-changes/install_themes.py --preview DIR           # PNG mock-ups

Each theme is a text file (see themes/README.md): its name, then one colour per
role. The radio keeps them all and SETTINGS > DISP > THEME picks one. With the
radio at its main screen, this replaces every installed theme (up to 50), reads
them back to check, and restarts the radio. It writes nothing else.
"""
import glob
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
THEMES_DIR = os.path.join(HERE, "..", "themes")

# Must match firmware-source/theme.rs.
THEMES_ADDR, SECTOR = 0x1E0000, 4096
MAGIC, HEADER_BYTES, NAME_BYTES, ENTRY_BYTES, MAX_THEMES = b"THM1", 16, 16, 80, 50
ROLES = [
    "background", "text", "bright", "dim", "line", "list_text", "second", "alert", "red",
    "green", "gray", "select_bg", "select_text", "title_bg", "title_text", "backdrop",
]
METER_SEGMENTS = 13
# Roles a theme may leave out, and what they copy.
DEFAULTS = {
    "list_text": "text", "second": "dim", "red": "alert", "gray": "dim",
    "select_bg": "bright", "select_text": "background",
    "title_bg": "background", "title_text": "bright", "backdrop": "line",
    "meter_low": "line", "meter_high": "bright", "meter_top": "green",
}
THEME_WRITE, READ_RAW, RAW_CHUNK, CHUNK = 0x54, 0x44, 64, 512


def colour(text, where):
    """'RRGGBB' (24-bit) or 'XXXX' (the radio's own RGB565), '#' optional."""
    h = text.lstrip("#")
    if re.fullmatch(r"[0-9A-Fa-f]{6}", h):
        r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
        return (round(r * 31 / 255) << 11) | (round(g * 63 / 255) << 5) | round(b * 31 / 255)
    if re.fullmatch(r"[0-9A-Fa-f]{4}", h):
        return int(h, 16)
    raise SystemExit(f"{where}: {text!r} is not a colour (use RRGGBB, or RGB565 as XXXX)")


def rgb(c):
    r, g, b = c >> 11, (c >> 5) & 0x3F, c & 0x1F
    return (r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2)


def blend(a, b, t):
    """RGB565 colour `t` (0..1) of the way from a to b."""
    pa, pb = rgb(a), rgb(b)
    r, g, bl = (round(x + (y - x) * t) for x, y in zip(pa, pb))
    return colour(f"{r:02X}{g:02X}{bl:02X}", "blend")


def load(path):
    vals, name = {}, None
    for n, raw in enumerate(open(path, encoding="utf-8"), 1):
        # '#' starts a comment only at a line's start or after a space, so
        # '#RRGGBB' colours still work.
        line = re.split(r"\s#", raw.strip(), maxsplit=1)[0].strip() if not raw.strip().startswith("#") else ""
        if not line:
            continue
        key, _, rest = line.partition(" ")
        key, rest, where = key.lower(), rest.strip(), f"{os.path.basename(path)}:{n}"
        if key == "name":
            name = rest.upper()
            if not name or len(name) > NAME_BYTES or not all(32 <= ord(ch) < 127 for ch in name):
                raise SystemExit(f"{where}: the name must be 1 to {NAME_BYTES} plain characters")
        elif key == "meter":
            parts = rest.split()
            if len(parts) != METER_SEGMENTS:
                raise SystemExit(f"{where}: meter needs {METER_SEGMENTS} colours, weakest first")
            vals["meter"] = [colour(p, where) for p in parts]
        elif key in ROLES or key in ("meter_low", "meter_high", "meter_top"):
            vals[key] = colour(rest, where)
        else:
            raise SystemExit(f"{where}: unknown setting {key!r}")
    if not name:
        raise SystemExit(f"{path}: no 'name' line")
    for key in ("background", "text", "bright", "dim", "line", "alert", "green"):
        if key not in vals:
            raise SystemExit(f"{path}: '{key}' is required")
    for key, src in DEFAULTS.items():
        vals.setdefault(key, vals[src])
    if "meter" not in vals:
        lo, hi, top = vals["meter_low"], vals["meter_high"], vals["meter_top"]
        vals["meter"] = [blend(lo, hi, i / 9) for i in range(10)] + [blend(hi, top, i / 3) for i in (1, 2, 3)]
    return name, [vals[r] for r in ROLES] + vals["meter"]


def pack(themes):
    if not 1 <= len(themes) <= MAX_THEMES:
        raise SystemExit(f"install 1 to {MAX_THEMES} themes")
    names = [n for n, _ in themes]
    if len(set(names)) != len(names):
        raise SystemExit("two themes have the same name")
    blob = MAGIC + bytes([len(themes)]) + b"\xff" * (HEADER_BYTES - 5)
    for name, cols in themes:
        rec = name.ljust(NAME_BYTES).encode() + struct.pack(f"<{len(cols)}H", *cols)
        blob += rec.ljust(ENTRY_BYTES, b"\xff")
    return blob.ljust(SECTOR, b"\xff")


def preview(themes, out_dir):
    """A rough mock-up per theme: a menu over a plain backdrop, and the main screen's colours."""
    from PIL import Image, ImageDraw
    os.makedirs(out_dir, exist_ok=True)
    sheet = Image.new("RGB", (len(themes) * 170 + 10, 300), (40, 40, 40))
    for k, (name, c) in enumerate(themes):
        r = dict(zip(ROLES, map(rgb, c)))
        im = Image.new("RGB", (160, 128), r["background"])
        d = ImageDraw.Draw(im)
        for y in range(16, 128):  # backdrop: a gradient standing in for the logo
            t = (y - 16) / 112 * 0.8
            d.line([(0, y), (159, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(r["background"], r["backdrop"])))
        d.rectangle([0, 0, 159, 13], fill=r["title_bg"])
        d.text((4, 2), "SETTINGS", fill=r["title_text"])
        for i, row in enumerate(["CURRENT CHANNEL", "ALL CHANNELS", "AUDIO", "DISP", "KEYS"]):
            y = 16 + i * 14
            if i == 1:
                d.rectangle([0, y, 159, y + 13], fill=r["select_bg"])
            d.text((4, y + 2), row, fill=r["select_text"] if i == 1 else r["list_text"])
        main = Image.new("RGB", (160, 128), r["background"])
        d = ImageDraw.Draw(main)
        d.text((4, 2), "12:34", fill=r["text"])
        for i in range(4):
            d.rectangle([120 + i * 8, 3, 125 + i * 8, 10], fill=r["green"])
        d.text((70, 2), "7.9V", fill=r["gray"])
        d.line([(0, 13), (159, 13)], fill=r["line"])
        d.rectangle([0, 16, 159, 62], fill=r["select_bg"])
        d.text((4, 18), "A  VFO", fill=r["select_text"])
        d.text((4, 34), "146.520 00", fill=r["select_text"])
        d.text((4, 70), "B  CH 001", fill=r["dim"])
        d.text((4, 86), "162.550 00", fill=r["second"])
        for i, col in enumerate(c[len(ROLES):]):
            d.rectangle([4 + i * 9, 112, 10 + i * 9, 120], fill=rgb(col))
        d.text((128, 112), "TX", fill=r["alert"])
        x = 10 + k * 170
        sheet.paste(im, (x, 24))
        sheet.paste(main, (x, 160))
        ImageDraw.Draw(sheet).text((x, 6), name, fill=(230, 230, 230))
    path = os.path.join(out_dir, "themes_preview.png")
    sheet.save(path)
    print("preview:", path)


def install(port, blob):
    sys.path.insert(0, HERE)
    from cps_tool import Cps, ERASE_TIMEOUT
    cps = Cps(port)
    for off in range(0, SECTOR, CHUNK):
        cps.send(THEME_WRITE, off, blob[off:off + CHUNK], ERASE_TIMEOUT if off == 0 else 2.0)
    back = bytearray()
    for i in range(SECTOR // RAW_CHUNK):
        back += cps.send(READ_RAW, THEMES_ADDR // RAW_CHUNK + i)[2]
    cps.end()
    if bytes(back) != blob:
        raise SystemExit(f"VERIFY FAILED: {sum(a != b for a, b in zip(back, blob))} bytes differ")
    print("themes written and verified; the radio is restarting")


def main():
    args = sys.argv[1:]
    out_dir = None
    if "--preview" in args:
        i = args.index("--preview")
        out_dir = args[i + 1]
        del args[i:i + 2]
    check = "--check" in args
    args = [a for a in args if a != "--check"]
    port = None
    if args and not args[0].endswith(".txt"):
        port = args.pop(0)
    files = args or sorted(glob.glob(os.path.join(THEMES_DIR, "*.txt")))
    themes = [load(f) for f in files]
    blob = pack(themes)
    for i, (name, _) in enumerate(themes):
        print(f"{i + 1:2}. {name}")
    if out_dir:
        preview(themes, out_dir)
    if port and not check:
        install(port, blob)
    elif not out_dir:
        print("checked; give a serial port to install")


if __name__ == "__main__":
    main()
