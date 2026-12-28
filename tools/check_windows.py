"""Check the Windows GUI ZIP against a local build and its source tree."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]


def check(archive, exe):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--all-features",
        "--format-version", "1", "--filter-platform", "x86_64-pc-windows-gnu",
    ], cwd=ROOT))
    packages = {p["name"] + "-" + p["version"]: p["license"]
                for p in metadata["packages"] if p["source"]}
    version = next(p["version"] for p in metadata["packages"]
                   if p["id"] == metadata["resolve"]["root"])
    names = archive.namelist()
    if len(set(n.casefold() for n in names)) != len(names):
        raise SystemExit("Duplicate ZIP paths")
    if archive.testzip() is not None:
        raise SystemExit("ZIP integrity check failed")
    binaries = [n for n in names if n.lower().endswith((".exe", ".dll"))]
    if binaries != ["AX12/ax12-gui.exe"]:
        raise SystemExit(f"Unexpected binaries: {binaries}")

    def read(name):
        return archive.read("AX12/" + name)

    binary = exe.read_bytes()
    if read("ax12-gui.exe") != binary or version.encode() not in binary:
        raise SystemExit("GUI build or version mismatch")
    digest = hashlib.sha256(binary).hexdigest()
    if read("SHA256SUMS.txt").decode().split() != [digest, "ax12-gui.exe"]:
        raise SystemExit("SHA256SUMS.txt mismatch")

    # The Windows guide omits developer sections but shares user instructions.
    guide = read("README.md").decode()
    if version not in guide.splitlines()[0]:
        raise SystemExit("Windows README version mismatch")
    source = (ROOT / "README.md").read_text(encoding="utf-8")
    intro = source.split("\n## Разработчику", 1)[0].replace(
        " Если скачали исходники, начните со [сборки](docs/dev/build.md).", "")
    if guide.strip() != intro.strip():
        raise SystemExit("Windows README differs from shared instructions")

    files = ["CHANGELOG.md", "tools/uart_peer.py"]
    files.extend(p.relative_to(ROOT).as_posix() for p in (ROOT / "docs").rglob("*")
                 if p.is_file() and "dev" not in p.relative_to(ROOT).parts)
    for folder in ("examples", "proteus", "tests/fixtures"):
        files.extend(p.relative_to(ROOT).as_posix() for p in (ROOT / folder).rglob("*")
                     if p.is_file() and p.suffix in {".asm", ".hex", ".ax12", ".svg", ".md", ".json"})
    for name in files:
        data = read(name)
        if data != (ROOT / name).read_bytes():
            raise SystemExit(f"Source mismatch: {name}")
        # A saved project can silently keep an older copy of its sibling HEX.
        if name.endswith(".ax12"):
            firmware = read(name[:-5] + ".hex").decode("utf-8-sig")
            if json.loads(data)["hex"].splitlines() != firmware.splitlines():
                raise SystemExit(f"Embedded HEX mismatch: {name}")

    listed = {}
    for line in read("licenses/packages.txt").decode().splitlines():
        if " | " in line:
            package, license_id, _ = line.split(" | ")
            if package in listed:
                raise SystemExit(f"Duplicate license entry: {package}")
            listed[package] = license_id
    if listed != packages:
        raise SystemExit("Update licenses/packages.txt using Cargo metadata")
    # Compare bundled notices with the locked crate sources.
    notices = 0
    for package in metadata["packages"]:
        if not package["source"]:
            continue
        folder = package["name"] + "-" + package["version"]
        for path in Path(package["manifest_path"]).parent.iterdir():
            if path.is_file() and path.name.lower().startswith(
                    ("license", "licence", "copyright", "copying", "notice")):
                name = f"licenses/{folder}/{path.name}"
                if "AX12/" + name not in names or read(name) != path.read_bytes():
                    raise SystemExit(f"Missing or modified notice: {name}")
                notices += 1
    # Shared notices and the licenses for fonts embedded by egui.
    for name in ("LICENSE-APACHE", "LICENSE-MIT", "MPL-2.0", "BSL-1.0",
                 "Rust-library.html", "mingw.txt"):
        if not read("licenses/" + name).strip():
            raise SystemExit(f"Empty license file: {name}")
    fonts = next(p for p in metadata["packages"] if p["name"] == "epaint_default_fonts")
    directory = Path(fonts["manifest_path"]).parent / "fonts"
    for name in ("Hack-Regular.txt", "OFL.txt", "UFL.txt", "emoji-icon-font-mit-license.txt"):
        if read("licenses/fonts/" + name) != (directory / name).read_bytes():
            raise SystemExit(f"Font license mismatch: {name}")
    print(f"AX-12 {version}: {len(files)} shared files, {len(packages)} package entries, {notices} notices")
    print(f"SHA256 {digest}  ax12-gui.exe")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("exe", type=Path)
    args = parser.parse_args()
    with ZipFile(args.archive) as release:
        check(release, args.exe)
