#!/usr/bin/env python3
"""Extract the M725 config-collection frames from a USBPcap pcap.

Reads a pcap written by USBPcapCMD (link type 249, USBPCAP) and writes the
same `.config.txt` layout used by the capture files in `captures/`:

    <1-based frame number>\\t<seconds since first frame>\\t0x05|0x82\\t<128 hex>

Only interrupt packets on the auto-detected (or given) config interface with
a 64-byte payload whose first byte is report id `0x04` are kept. `0x05` is
host-to-device (OUT), `0x82` is device-to-host (IN). Pure read-only helper:
it never talks to USB and never writes anything except the output file.

Usage:
    python tools/capture/extract_config.py captures/<name>.pcap
    python tools/capture/extract_config.py in.pcap -o out.config.txt --dev 1:5
"""
from __future__ import annotations

import argparse
import struct
import sys
from collections import Counter
from pathlib import Path

PCAP_MAGIC_LE = b"\xd4\xc3\xb2\xa1"
PCAP_MAGIC_BE = b"\xa1\xb2\xc3\xd4"
LINKTYPE_USBPCAP = 249


def read_pcap(path: Path):
    """Yield (frame_number, ts_seconds, raw_packet_bytes)."""
    data = path.read_bytes()
    if len(data) < 24:
        raise SystemExit(f"{path}: too short to be a pcap")
    magic = data[:4]
    if magic == PCAP_MAGIC_LE:
        endian = "<"
    elif magic == PCAP_MAGIC_BE:
        endian = ">"
    else:
        raise SystemExit(f"{path}: not a classic pcap (magic {magic.hex()})")
    _magic, _vmaj, _vmin, _tz, _sig, _snap, linktype = struct.unpack(
        endian + "IHHiIII", data[:24]
    )
    if linktype != LINKTYPE_USBPCAP:
        raise SystemExit(f"{path}: link type {linktype}, expected {LINKTYPE_USBPCAP} (USBPcap)")
    off = 24
    frame = 0
    while off + 16 <= len(data):
        ts_s, ts_us, incl, _orig = struct.unpack(endian + "IIII", data[off : off + 16])
        off += 16
        if off + incl > len(data):
            break
        frame += 1
        yield frame, ts_s + ts_us / 1_000_000.0, data[off : off + incl]
        off += incl


def config_frames(path: Path, want_dev: tuple[int, int] | None):
    frames = []
    first_ts = None
    for frame, ts, pkt in read_pcap(path):
        if first_ts is None:
            first_ts = ts
        if len(pkt) < 27:
            continue
        header_len, _irp, _status, _func, info, bus, dev, ep, xfer, dlen = struct.unpack(
            "<HQIHBHHBBI", pkt[:27]
        )
        if xfer != 1 or header_len > len(pkt):
            continue
        payload = pkt[header_len : header_len + dlen]
        if len(payload) != 64 or payload[0] != 0x04:
            continue
        frames.append((frame, ts, info, bus, dev, ep, payload))
    if want_dev is None:
        counts = Counter((bus, dev) for _f, _t, _i, bus, dev, _e, _p in frames)
        if not counts:
            raise SystemExit(f"{path}: no 64-byte 0x04 report frames found")
        want_dev = counts.most_common(1)[0][0]
    out = []
    for frame, ts, info, bus, dev, ep, payload in frames:
        if (bus, dev) != want_dev:
            continue
        direction = 0x82 if (info & 0x01) else 0x05
        # Match the existing `.config.txt` files: timestamps are relative to
        # the first captured packet, rounded to microseconds and written with
        # nine decimal places.
        rel = ts - first_ts
        out.append(f"{frame}\t{rel:.6f}000\t0x{direction:02X}\t{payload.hex().upper()}")
    return want_dev, out


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("pcap", type=Path)
    ap.add_argument("-o", "--output", type=Path, help="output .config.txt (default: next to pcap)")
    ap.add_argument("--dev", help="config interface as BUS:DEV (default: auto-detect)")
    args = ap.parse_args(argv)
    want = None
    if args.dev:
        parts = args.dev.split(":")
        if len(parts) != 2:
            ap.error("--dev must be BUS:DEV, e.g. 1:5")
        want = (int(parts[0], 0), int(parts[1], 0))
    dev, lines = config_frames(args.pcap, want)
    output = args.output or args.pcap.with_suffix(".config.txt")
    output.write_text("\n".join(lines) + ("\n" if lines else ""), encoding="ascii", newline="\n")
    print(f"{args.pcap}: bus {dev[0]} dev {dev[1]}, {len(lines)} config frames -> {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
