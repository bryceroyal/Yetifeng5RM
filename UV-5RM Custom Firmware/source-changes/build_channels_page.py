"""Build UV-5RM_Channels.html (read, edit, make bands, write) and a test copy that drives it against a
simulated radio.

usage: py build_channels_page.py OUT_DIR [--test]

Everything it needs is in this repo: the default channels and bands (channels_builtin.csv), the
firmware source, the themes (themes/*.txt) and install_themes.py, whose theme rules the page uses.
With --test it also writes channels_test.html next to this script, which drives the page against a
simulated radio: open it in Chrome and check the RESULT line.
"""
import base64, csv, glob, io, json, os, re, sys

here = os.path.dirname(os.path.abspath(__file__))
out_dir = sys.argv[1]
test = sys.argv[2:] == ["--test"]
csv_path = os.path.join(here, "channels_builtin.csv")
firmware_src = os.path.join(here, "..", "firmware-source")
sys.path.insert(0, here)
import install_themes as th


def embed(v):
    return json.dumps(v).replace("</", "<\\/")


csv_text = open(csv_path, encoding="utf-8", newline="").read()

# Tone lists come from the firmware, so the page offers exactly what the radio's menus do.
settings = open(os.path.join(firmware_src, "src", "app", "settings.rs"), encoding="utf-8").read()
dcs = re.findall(r"0o(\d+)", re.search(r"DCS_TABLE\s*:[^=]*=\s*\[(.*?)\];", settings, re.S).group(1))
ctcss = [int(x) for x in re.findall(r"\d+", re.search(r"CTCSS_TABLE\s*:[^=]*=\s*\[(.*?)\];", settings, re.S).group(1))]
assert len(dcs) == 105 and dcs[33] == "205", (len(dcs), dcs[33])
assert len(ctcss) == 50 and ctcss[0] == 670 and ctcss[12] == 1000, ctcss[:13]

# The page and the firmware must agree on where band records live.
modes = open(os.path.join(firmware_src, "src", "app", "modes.rs"), encoding="utf-8").read()
assert "BAND_SLOT: u16 = 1000;" in modes and "MAX_BANDS: u8 = 16;" in modes and "BAND_MARK: u8 = b'B';" in modes

# Quick messages: the built-in ones come from the TEXT app, so the page shows what the radio does.
# The page writes them with the satellite-table command, which must land where TEXT reads them.
text_app = open(os.path.join(firmware_src, "apps", "textapp", "src", "logic.rs"), encoding="utf-8").read()
quick = re.findall(r'b"((?:[^"\\]|\\.)*)"', re.search(r"QUICK_DEFAULTS\s*:[^=]*=\s*\[(.*?)\];", text_app, re.S).group(1))
assert len(quick) == 10 and all(len(q) <= 50 and "\\" not in q for q in quick), quick
assert "QUICK_ADDR: u32 = 0x19_4000;" in text_app and "QUICK_BYTES: u32 = 64;" in text_app and "QUICK_MAGIC: u8 = b'Q';" in text_app
fmap = open(os.path.join(firmware_src, "src", "flash_map.rs"), encoding="utf-8").read()
cps = open(os.path.join(firmware_src, "src", "cps", "mod.rs"), encoding="utf-8").read()
app_addr = int(re.search(r"OVERLAY_APP_ADDR: u32 = (0x[0-9A-Fa-f_]+);", fmap).group(1).replace("_", ""), 16)
slots = int(re.search(r"OVERLAY_SLOT_COUNT: u8 = (\d+);", fmap).group(1))
assert app_addr + slots * 32 * 1024 == 0x194000 and "SAT_TABLE_BASE: u32 = addr::OVERLAY_DATA_ADDR;" in cps

# Themes: the page writes them where the firmware reads them, in the layout install_themes.py uses.
theme_rs = open(os.path.join(firmware_src, "theme.rs"), encoding="utf-8").read()
frame_rs = open(os.path.join(firmware_src, "src", "cps", "frame.rs"), encoding="utf-8").read()
for fragment in (f"THEMES_ADDR: u32 = 0x{th.THEMES_ADDR >> 16:X}_{th.THEMES_ADDR & 0xFFFF:04X};", 'MAGIC: [u8; 4] = *b"THM1";',
                 f"HEADER_BYTES: u32 = {th.HEADER_BYTES};", f"NAME_BYTES: usize = {th.NAME_BYTES};", f"ENTRY_BYTES: u32 = {th.ENTRY_BYTES};",
                 f"MAX_THEMES: u8 = {th.MAX_THEMES};", f"ROLES: usize = {len(th.ROLES) + th.METER_SEGMENTS};", "CMD_THEME_WRITE: u8 = 0x54;"):
    assert fragment in theme_rs + frame_rs, fragment
theme_files = [[os.path.basename(f), open(f, encoding="utf-8").read()] for f in sorted(glob.glob(os.path.join(th.THEMES_DIR, "*.txt")))]
for name, text in theme_files:  # the page parses these itself; fail here if the installer wouldn't take them
    th.load(os.path.join(th.THEMES_DIR, name))
theme_format = {"roles": th.ROLES, "defaults": {k: v for k, v in th.DEFAULTS.items()}, "meter_segments": th.METER_SEGMENTS,
                "addr": th.THEMES_ADDR, "sector": th.SECTOR, "magic": list(th.MAGIC), "header_bytes": th.HEADER_BYTES,
                "name_bytes": th.NAME_BYTES, "entry_bytes": th.ENTRY_BYTES, "max_themes": th.MAX_THEMES}

# The preview screens, drawn from the firmware's own code; fails if a screen's code changed since.
import theme_screens
screens = theme_screens.load()
theme_screens.check(screens)
screens_embed = {k: screens[k] for k in ("w", "h", "lit", "main", "menu")}

page = open(os.path.join(here, "channels_template.html"), encoding="utf-8").read()
for key, val in (("__THEME_SCREENS__", embed(screens_embed)), ("__THEME_FILES__", embed(theme_files)), ("__THEME_FORMAT__", embed(theme_format)), ("__CSV__", embed(csv_text)), ("__DCS__", embed(dcs)), ("__CTCSS__", embed(ctcss)), ("__QUICK__", embed(quick))):
    assert key in page, key
    page = page.replace(key, val)
out = os.path.join(out_dir, "UV-5RM_Channels.html")
with open(out, "w", encoding="utf-8", newline="\n") as f:
    f.write(page)
print("wrote", out, os.path.getsize(out), "bytes")

if test:
    # The tests' list: the defaults, then filler channels to 349 so writes span several flash
    # sectors. 100-349 are repeater-style (+600 kHz, 100.0 tone) in REPEATERS; 51-99 are in no band.
    # 234 has a DCS tone and 303 transmits outside the transmit plan.
    rows = list(csv.reader(io.StringIO(csv_text)))
    head = rows[0]
    col = {h: i for i, h in enumerate(head)}
    for n in range(len(rows), 350):
        f = rows[1][:]
        mhz = 144.0 + (n - 51) * 0.0125
        vals = {"Location": str(n), "Name": f"TEST {n}", "Frequency": f"{mhz:.6f}", "Duplex": "", "Offset": "0.000000",
                "Tone": "", "Mode": "FM", "Power": "5.0W", "Comment": f"Test channel {n}", "Bands": "", "BandList": ""}
        if n >= 100:
            vals.update(Duplex="+", Offset="0.600000", Tone="Tone", rToneFreq="100.0", Bands="REPEATERS")
        if n == 234:
            vals.update(Name="SKY/ARES", Frequency="147.180000", Tone="DTCS", DtcsCode="244", RxDtcsCode="244")
        if n == 303:
            vals.update(Frequency="445.625000", Offset="5.000000", Tone="")
        for k, v in vals.items():
            f[col[k]] = v
        rows.append(f)
    buf = io.StringIO(); csv.writer(buf, lineterminator="\r\n").writerows(rows)
    packed = th.pack([th.load(os.path.join(th.THEMES_DIR, f)) for f, _ in theme_files])
    # Checksums of each built-in theme's preview screens as theme_screens.py draws them.
    screens_py = [[sum((i * 31 + 1) * v for i, v in enumerate(theme_screens.render(screens, name, cols))) % 2**32
                   for name in ("main", "menu")]
                  for _, cols in (th.load(os.path.join(th.THEMES_DIR, f)) for f, _ in theme_files)]
    tests = open(os.path.join(here, "channels_tests.js"), encoding="utf-8").read()
    inject = ("<script>const TEST_CSV = " + embed(buf.getvalue()) + ";\n"
              + "const THEMES_PACKED_B64 = " + embed(base64.b64encode(packed).decode()) + ";\n"
              + "const SCREENS_PY = " + embed(screens_py) + ";\n" + tests + "</script>\n</body>")
    test_out = os.path.join(here, "channels_test.html")
    with open(test_out, "w", encoding="utf-8", newline="\n") as f:
        f.write(page.replace("</body>", '<pre id="testout"></pre>\n' + inject))
    print("wrote", test_out)
