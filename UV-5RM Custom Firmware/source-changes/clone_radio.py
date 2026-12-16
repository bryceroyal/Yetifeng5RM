"""Copy one radio's setup to another over the programming cable.

  clone_radio.py PORT read FOLDER    read-only: save the radio's setup to FOLDER
  clone_radio.py PORT write FOLDER   write FOLDER's setup to the radio, then read it back

The setup is every channel record (0-1015, which includes the bands made on the PC
page), the VFO state, the settings, the 20 DTMF contacts and the FM stations. Apps,
the logo and the calibration aren't touched.

Writing keeps the target's own battery calibration (settings bytes 21-22), which
belongs to that radio's hardware. Channels are written all at once, because the
radio erases a whole 128-channel sector the first time a session writes into it.
Run with the radio on at its main screen.
"""
import os, sys

here = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(here, "cps_tool.py"), encoding="utf-8").read()
exec(source[:source.index("def do_logo")])

READ, WRITE = 0x52, 0x57
CHANNELS, RECORD = 1016, 32
VFO_ADDR, VFO_BYTES = 0x8000, 64
SETTINGS_ADDR, SETTINGS_BYTES = 0x9000, 168
CONTACT_ADDR, CONTACTS, CONTACT_BYTES = 0xA020, 20, 16
FM_ADDR = 0xC000
BATTERY_CAL = slice(21, 23)
SLOW = 20.0  # a write that erases a flash sector first


def parts():
    """(file name, wire address, length) of every piece of the setup, channels first."""
    out = [(f"ch{n:04d}", n * RECORD, RECORD) for n in range(CHANNELS)]
    out.append(("vfo", VFO_ADDR, VFO_BYTES))
    out.append(("settings", SETTINGS_ADDR, SETTINGS_BYTES))
    out += [(f"contact{i:02d}", CONTACT_ADDR + i * CONTACT_BYTES, CONTACT_BYTES) for i in range(CONTACTS)]
    out.append(("fm", FM_ADDR, None))
    return out


def read_all(cps):
    data = {}
    for name, addr, size in parts():
        got = cps.send(READ, addr)[2]
        assert size is None or len(got) == size, (name, len(got))
        data[name] = got
    return data


def save(folder, data):
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "channels.bin"), "wb") as f:
        for n in range(CHANNELS):
            f.write(data[f"ch{n:04d}"])
    for name in ("vfo", "settings", "fm"):
        open(os.path.join(folder, name + ".bin"), "wb").write(data[name])
    with open(os.path.join(folder, "contacts.bin"), "wb") as f:
        for i in range(CONTACTS):
            f.write(data[f"contact{i:02d}"])


def load(folder):
    data = {}
    ch = open(os.path.join(folder, "channels.bin"), "rb").read()
    assert len(ch) == CHANNELS * RECORD, len(ch)
    for n in range(CHANNELS):
        data[f"ch{n:04d}"] = ch[n * RECORD:(n + 1) * RECORD]
    for name in ("vfo", "settings", "fm"):
        data[name] = open(os.path.join(folder, name + ".bin"), "rb").read()
    co = open(os.path.join(folder, "contacts.bin"), "rb").read()
    for i in range(CONTACTS):
        data[f"contact{i:02d}"] = co[i * CONTACT_BYTES:(i + 1) * CONTACT_BYTES]
    return data


def summary(data):
    used = sum(data[f"ch{n:04d}"] != b"\xff" * RECORD for n in range(1000))
    bands = sum(data[f"ch{n:04d}"] != b"\xff" * RECORD for n in range(1000, CHANNELS))
    return f"{used} channels, {bands} band records, VFO, settings, {CONTACTS} contacts, FM stations"


port, mode, folder = sys.argv[1:4]
cps = Cps(port)
if mode == "read":
    data = read_all(cps)
    cps.end()
    save(folder, data)
    print(f"saved {summary(data)} to {folder}")
elif mode == "write":
    data = load(folder)
    target = cps.send(READ, SETTINGS_ADDR)[2]
    settings = bytearray(data["settings"])
    settings[BATTERY_CAL] = target[BATTERY_CAL]
    data["settings"] = bytes(settings)
    erased = set()
    for name, addr, size in parts():
        sector = addr // 4096
        slow = name.startswith("ch") and sector not in erased or not name.startswith("ch")
        erased.add(sector)
        cps.send(WRITE, addr, data[name], SLOW if slow else FRAME_TIMEOUT)
    back = read_all(cps)
    cps.end()
    bad = [name for name, _, _ in parts() if back[name] != data[name]]
    if bad:
        raise SystemExit(f"READ-BACK MISMATCH in {len(bad)} part(s): {', '.join(bad[:10])}")
    print(f"wrote and verified {summary(data)}; kept this radio's battery calibration")
else:
    raise SystemExit("mode must be read or write")
print("done; radio restarting")
