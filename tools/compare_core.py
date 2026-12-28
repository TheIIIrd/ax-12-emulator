"""Compare two trusted source trees with the same firmware and timed inputs."""
import argparse
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("baseline", type=Path, help="AX12 folder of a trusted old release")
parser.add_argument("--current", type=Path, default=root)
args = parser.parse_args()
with tempfile.TemporaryDirectory() as work:
    exe = Path(work) / "compare.exe"
    flags = ["rustc", "--edition=2021", "-O"]
    deps = []
    for name, folder in [("old", args.baseline), ("new", args.current)]:
        lib = Path(work) / f"lib{name}.rlib"
        subprocess.run(flags + ["--crate-name", name, "--crate-type", "lib",
                                folder / "src/lib.rs", "-o", lib], check=True)
        deps.extend(["--extern", f"{name}={lib}"])
    subprocess.run(flags + [root / "tools/compare_core.rs", *deps, "-o", exe], check=True)
    subprocess.run([exe], cwd=root, check=True)
