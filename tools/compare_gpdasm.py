"""Optional cross-check. Run from the repository root with Python 3 and gpdasm."""
from collections import Counter
from pathlib import Path
import os
import re
import subprocess
import tempfile

CLI = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release" / ("ax12.exe" if os.name == "nt" else "ax12")


def record(address, data):
    raw = bytes([len(data), address >> 8, address & 255, 0]) + data
    return ":" + raw.hex().upper() + f"{-sum(raw) & 255:02X}\n"


def operand(s):
    if s in ("f", "w"):
        return int(s == "f")
    return int(s, 0)


def listing(command):
    text = subprocess.check_output(command, encoding="utf-8")
    result = {}
    for line in text.splitlines():
        match = re.match(r"^([0-9a-f]{4}):?\s+([0-9a-f]{4})\s+(\w+)\s*(.*)", line.lower())
        if not match:
            continue
        a, word, op, args = match.groups()
        address = int(a, 16)
        # CONFIG and ID words are outside the instruction area.
        if address < 1024:
            args = args.split(";")[0].strip()
            result[address] = (int(word, 16), op, *[operand(v.strip()) for v in args.split(",") if v.strip()])
    return result


def compare(path):
    ours = listing([CLI, path])
    other = listing(["gpdasm", "-p12f675", path])
    if not ours or ours.keys() != other.keys():
        raise ValueError(f"{path}: address mismatch")
    return len(ours), [(v, other[k]) for k, v in ours.items() if v != other[k]]


def main():
    for path in sorted(Path("examples").glob("*.hex")):
        size, diff = compare(path)
        print(path, size, "words,", len(diff), "differences")
        if diff:
            raise ValueError(diff[:5])
    differences = []
    with tempfile.TemporaryDirectory() as tmp:
        block = Path(tmp) / "block.hex"
        for start in range(0, 16384, 1024):
            data = b"".join(i.to_bytes(2, "little") for i in range(start, start + 1024))
            block.write_text("".join(record(a, data[a:a+16]) for a in range(0, len(data), 16))
                             + ":00000001FF\n", encoding="ascii")
            size, diff = compare(block)
            if size != 1024:
                raise ValueError("Incomplete block")
            differences.extend(diff)
    print("All 16384 encodings:", len(differences), "differences")
    for pair, count in Counter((a[1], b[1]) for a, b in differences).most_common():
        print(pair, count)


if __name__ == "__main__":
    main()
