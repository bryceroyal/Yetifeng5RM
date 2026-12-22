#!/usr/bin/env python3
"""Log the diagnostic firmware's output (UV-5RM_Diagnostic_Firmware.BF).

    diag_log.py PORT OUT.log [HOURS] [--cmd "C 51"] [--cmd "R 4E"] ...

Writes every line the radio sends to OUT.log, each prefixed with the PC's
time ("1734700000.123,H,..."), for HOURS (default 12), and prints a summary
line every minute. Commands given with --cmd are sent once at the start, in
order; see the top of firmware-source/src/app/diag.rs for the commands and
the line formats. Stop early with Ctrl-C: the file is complete up to then.

Watch it live from another terminal with:  tail -f OUT.log
"""
import sys
import time

import serial


def main():
    args = sys.argv[1:]
    cmds = []
    while "--cmd" in args:
        i = args.index("--cmd")
        cmds.append(args[i + 1])
        del args[i:i + 2]
    if len(args) < 2:
        sys.exit(__doc__)
    port, out = args[0], args[1]
    hours = float(args[2]) if len(args) > 2 else 12.0

    s = serial.Serial(port, 115200, timeout=0.5)
    s.reset_input_buffer()
    for c in cmds:
        s.write((c + "\n").encode())
        time.sleep(0.2)

    end = time.time() + hours * 3600
    counts = {}
    last_report = time.time()
    buf = b""
    with open(out, "a", buffering=1) as f:
        try:
            while time.time() < end:
                buf += s.read(4096)
                *lines, buf = buf.split(b"\n")
                now = time.time()
                for raw in lines:
                    line = raw.decode("ascii", "replace").strip()
                    if not line:
                        continue
                    f.write(f"{now:.3f},{line}\n")
                    tag = line.split(",", 1)[0]
                    # Garbled bytes (a cable glitch) count as one tag, not as
                    # a new tag each, so the summary stays readable.
                    if tag not in ("I", "H", "E0", "E", "E1", "B", "R"):
                        tag = "?"
                    counts[tag] = counts.get(tag, 0) + 1
                    if tag in ("I", "R", "E1", "B"):
                        print(time.strftime("%H:%M:%S"), line, flush=True)
                if now - last_report >= 60:
                    last_report = now
                    print(time.strftime("%H:%M:%S"), "lines so far:",
                          " ".join(f"{k}={v}" for k, v in sorted(counts.items())), flush=True)
        except KeyboardInterrupt:
            pass
    print("done:", " ".join(f"{k}={v}" for k, v in sorted(counts.items())))


if __name__ == "__main__":
    main()
