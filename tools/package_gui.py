"""Pack a Cargo release for one Rust target and verify its ZIP."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]


def check_version(version, guide, binary):
    # A stable version is also the prefix of its release candidates.
    if guide.partition("\n")[0] != f"# AX-12 · {version}":
        raise SystemExit(f"Expected README.md for AX-12 {version}")
    if f"AX-12 ({version})".encode() not in binary:
        raise SystemExit(f"Expected GUI build for AX-12 {version}")


def manifest(target, binary):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--all-features",
        "--format-version", "1", "--filter-platform", target,
    ], cwd=ROOT))
    packages = metadata["packages"]
    version = next(p["version"] for p in packages if p["id"] == metadata["resolve"]["root"])
    guide = (ROOT / "README.md").read_text(encoding="utf-8").split("\n## Разработчику", 1)[0]
    guide = guide.replace(" Если скачали исходники, начните со [сборки](docs/dev/build.md).", "")
    data = binary.read_bytes()
    check_version(version, guide, data)
    files = {binary.name: data, "README.md": (guide.rstrip() + "\n").encode(),
             "SHA256SUMS.txt": f"{hashlib.sha256(data).hexdigest()}  {binary.name}\n".encode()}
    for name in ("CHANGELOG.md", "tools/uart_peer.py"):
        files[name] = (ROOT / name).read_bytes()
    for folder in ("docs", "examples", "proteus", "tests/fixtures"):
        for path in (ROOT / folder).rglob("*"):
            rel = path.relative_to(ROOT)
            if path.is_file() and "dev" not in rel.parts and path.suffix in {
                    ".asm", ".hex", ".ax12", ".svg", ".md", ".json", ".pdf"}:
                files[rel.as_posix()] = path.read_bytes()
    for name, content in files.items():
        if name.endswith(".ax12"):
            firmware = files[name[:-5] + ".hex"].decode("utf-8-sig")
            if json.loads(content)["hex"].splitlines() != firmware.splitlines():
                raise SystemExit(f"Embedded HEX mismatch: {name}")

    licenses = []
    for p in packages:
        if not p["source"]:
            continue
        key = p["name"] + "-" + p["version"]
        licenses.append(f"{key} | {p['license']} | https://crates.io/crates/{p['name']}/{p['version']}")
        root = Path(p["manifest_path"]).parent
        for path in root.iterdir():
            if path.is_file() and path.name.lower().startswith(
                    ("license", "licence", "copyright", "copying", "notice")):
                files[f"licenses/{key}/{path.name}"] = path.read_bytes()
        if p["name"] == "epaint_default_fonts":
            for name in ("Hack-Regular.txt", "OFL.txt", "UFL.txt", "emoji-icon-font-mit-license.txt"):
                files["licenses/fonts/" + name] = (root / "fonts" / name).read_bytes()
    files["licenses/packages.txt"] = ("\n".join(sorted(licenses)) + "\n").encode()
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    files["licenses/Rust-library.html"] = (sysroot / "share/doc/rust/COPYRIGHT-library.html").read_bytes()
    for name in ("BSL-1.0", "LICENSE-APACHE", "LICENSE-MIT", "MPL-2.0", "mingw.txt"):
        if name != "mingw.txt" or target.endswith("windows-gnu"):
            files["licenses/" + name] = (ROOT / "tools/notices" / name).read_bytes()
    return version, files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target")
    parser.add_argument("--target-dir", type=Path, default=ROOT / "target")
    args = parser.parse_args()
    target = args.target
    arch = {"aarch64": "arm64", "x86_64": "x64"}[target.split("-")[0]]
    system = {"linux": "Linux", "windows": "Windows", "darwin": "macOS"}[target.split("-")[2]]
    exe = "ax12-gui.exe" if system == "Windows" else "ax12-gui"
    host = subprocess.check_output(["rustc", "-vV"], text=True).split("host: ")[1].splitlines()[0]
    folder = args.target_dir if target == host else args.target_dir / target
    version, files = manifest(target, folder / "release" / exe)
    archive = ROOT / "dist" / f"AX12-{version}-{system}-{arch}-GUI.zip"
    archive.parent.mkdir(exist_ok=True)
    with ZipFile(archive, "w", ZIP_DEFLATED) as z:
        for name, data in sorted(files.items()):
            z.writestr("AX12/" + name, data)
            if name == exe and system != "Windows":
                z.getinfo("AX12/" + name).external_attr = 0o100755 << 16
    with ZipFile(archive) as z:
        if len(set(n.casefold() for n in z.namelist())) != len(files):
            raise SystemExit("Duplicate ZIP paths")
        for name, data in files.items():
            if z.read("AX12/" + name) != data:
                raise SystemExit(f"ZIP mismatch: {name}")
    print(archive.name, len(files), "files")


if __name__ == "__main__":
    main()
