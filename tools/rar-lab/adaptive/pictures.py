"""Lossless transfer of selected, audited QMP scanouts to the branch guide.

The default path reads only the gallery and its committed measurements. The
optional export reads only launch.out files from the isolated synthetic lab.
No display connection or guest scripts. Never scale, crop or draw on pixels.
"""
import base64
from hashlib import sha256
import json
from pathlib import Path
import re
import struct
import sys
import zlib

ROOT = Path(__file__).resolve().parents[3]
LEDGERS = ROOT / "docs/evidence/adaptive"
GALLERY = LEDGERS / "screens"
WORK = ROOT.parent / "work/rar-evidence"
PNG = b"\x89PNG\r\n\x1a\n"
MIB = 1024 * 1024
# Filename, ledger, machine, scenario, boot, frame. Both numbers start at one.
PICKS = (
    ("notes", "seat", "arm64", "seat", 1, 1),
    ("docked", "seat", "arm64", "seat", 1, 4),
    ("return", "seat", "arm64", "seat", 2, 1),
    ("calculator", "clients", "x86_64", "clients", 2, 10),
    ("desktop", "clients", "x86_64", "clients", 2, 6),
    ("apps", "location", "arm64", "look_x64", 1, 1),
    ("permission", "location", "arm64", "look_x64", 1, 4),
    ("check", "location", "arm64", "look_x64", 1, 9),
    ("postcard", "postcard-selection", "x86_64", "cards_arm64", 1, 1),
    ("trail", "density-apps", "arm64", "apps_x64", 1, 4),
    ("journal", "density-apps", "arm64", "apps_x64", 1, 12),
    ("coast", "density-apps", "arm64", "apps_x64", 1, 14),
    ("copy", "sends", "x86_64", "send_arm64", 1, 8),
    ("selected", "forwarding", "arm64", "forward", 2, 1),
    ("receive", "forwarding", "arm64", "forward", 3, 4),
    ("arrived", "forwarding", "arm64", "forward", 3, 7),
    ("rename", "packing", "arm64", "pack_x64", 1, 5),
    ("pack", "packing", "arm64", "pack_x64", 1, 8),
    ("original", "packing", "arm64", "pack_x64", 2, 1),
    ("ready", "packing", "arm64", "pack_x64", 2, 7),
)


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def read(path, cap):
    check(path.is_file() and not path.is_symlink(), "regular file required")
    with path.open("rb") as src:
        data = src.read(cap + 1)
    check(0 < len(data) <= cap, "file size")
    return data


def header(w):
    check(w in (320, 640), "width")
    return f"P6\n{w} 480\n255\n".encode()


def chunk(tag, payload):
    return (struct.pack(">I", len(payload)) + tag + payload
            + struct.pack(">I", zlib.crc32(tag + payload)))


def encode(ppm):
    width = {len(header(w)) + w * 480 * 3: w for w in (320, 640)}.get(len(ppm))
    prefix = header(width)
    check(ppm.startswith(prefix), "guest image type")
    row = 3 * width
    pixels = b"".join(b"\0" + ppm[i:i + row] for i in range(len(prefix), len(ppm), row))
    dims = struct.pack(">IIBBBBB", width, 480, 8, 2, 0, 0, 0)
    return PNG + chunk(b"IHDR", dims) + chunk(b"IDAT", zlib.compress(pixels, 9)) + chunk(b"IEND", b"")


def decode(data):
    """Accept only the exact non-interlaced, unfiltered RGB subset emitted here."""
    check(len(data) <= MIB and data.startswith(PNG), "PNG signature")
    pos = len(PNG)

    def take(tag):
        nonlocal pos
        check(len(data) >= pos + 12 and data[pos + 4:pos + 8] == tag, "PNG chunk type")
        size = struct.unpack_from(">I", data, pos)[0]
        end = pos + 12 + size
        check(end <= len(data), "PNG chunk length")
        payload = data[pos + 8:end - 4]
        check(chunk(tag, payload) == data[pos:end], "PNG checksum")
        pos = end
        return payload

    dims = take(b"IHDR")
    check(len(dims) == 13, "PNG header size")
    width = struct.unpack_from(">I", dims)[0]
    prefix = header(width)
    check(dims == struct.pack(">IIBBBBB", width, 480, 8, 2, 0, 0, 0), "PNG profile")
    compressed = take(b"IDAT")
    check(not take(b"IEND") and pos == len(data), "PNG trailer")
    row = width * 3 + 1
    inflater = zlib.decompressobj()
    scan = inflater.decompress(compressed, row * 480 + 1)
    check(inflater.eof and not inflater.unused_data and not inflater.unconsumed_tail
          and len(scan) == row * 480 and scan[::row] == bytes(480), "PNG scanlines")
    return prefix + b"".join(scan[i + 1:i + row] for i in range(0, len(scan), row))


def source(row, boot, frame):
    check(ROOT == Path("/workspace/RAR-OS") and not WORK.is_symlink(), "cloud lab only")
    rev, arch, profile = row["source"], row["arch"], row["scenario"]
    pattern = f"{rev[:12]}-{arch}-{profile}-"
    for base in WORK.glob(pattern + "????????"):
        launch = base / "launch.out"
        if (base.is_symlink() or not re.fullmatch("[0-9a-f]{8}", base.name[len(pattern):])
                or not launch.is_file() or launch.stat().st_size == 0):
            continue
        raw = read(launch, 48 * MIB)
        if sha256(raw).hexdigest() != row["launch_sha256"]:
            continue
        data = json.loads(raw)[boot - 1]["frames"][frame - 1]
        return base64.b64decode(data, validate=True)
    raise ValueError("missing audited launch " + pattern)


def verify(export=False):
    check(not GALLERY.is_symlink(), "gallery path")
    if export:
        GALLERY.mkdir(exist_ok=True)
    seen = set()
    total = 0
    for name, ledger, arch, profile, boot, frame in PICKS:
        path = GALLERY / (name + ".png")
        check(name not in seen and boot > 0 and frame > 0, "gallery index")
        seen.add(name)
        rows = json.loads(read(LEDGERS / (ledger + ".json"), 4 * MIB))
        row, = [r for r in rows if r["arch"] == arch and r["scenario"] == profile]
        check(re.fullmatch("[a-f0-9]{40}", row["source"]) and row.get("verified_inputs"),
              "audited source")
        expected = row["episodes"][boot - 1]["frames"][frame - 1]
        if export:
            original = source(row, boot, frame)
            check(sha256(original).hexdigest() == expected, "unverified scanout")
            encoded = encode(original)
            check(decode(encoded) == original, "lossy transfer")
            if not path.exists():
                with path.open("xb") as dst:
                    dst.write(encoded)
        raw = read(path, MIB)
        actual = sha256(decode(raw)).hexdigest()
        check(actual == expected, "frame mismatch for " + name)
        print(name, ledger, row["source"][:12], arch, profile, boot, frame, actual)
        total += len(raw)
    images = {GALLERY / (name + ".png") for name in seen}
    check(set(GALLERY.rglob("*.png")) == images and total <= MIB, "gallery inventory")
    print(len(seen), "unchanged displays,", total, "bytes")


if __name__ == "__main__":
    check(sys.argv[1:] in ([], ["--export"]), "expected no arguments or --export")
    verify(len(sys.argv) == 2)
