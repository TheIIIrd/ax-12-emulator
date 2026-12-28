"""Optional independent measurements with gpsim 0.32.1. Run from the source root."""
from pathlib import Path
import re
import subprocess
import tempfile


def simulate(example, commands):
    with tempfile.TemporaryDirectory() as work:
        script = Path(work) / "measure.stc"
        script.write_text(commands + "quit\n", encoding="ascii")
        image = Path("examples") / (example + ".hex")
        result = subprocess.run(
            ["gpsim", "-i", "-p", "p12f675", str(image.resolve()), "-c", str(script)],
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            timeout=30, check=True, encoding="utf-8", errors="replace")
        if "***ERROR" in result.stdout or "Exiting gpsim" not in result.stdout:
            raise ValueError(result.stdout[-1000:])
        return result.stdout


def tone():
    # Address 0008h is RETFIE immediately after XORWF GPIO,F in piezo_tone.
    text = simulate("piezo_tone", "break e 8\n" + "run\ncycles\ngpio\n" * 4097)
    times = [int(x) for x in re.findall(r"^(?:\*\*gpsim> )?(\d+) = 0x", text, re.M)]
    levels = [int(x, 16) & 1 for x in re.findall(r"gpio = 0x(\w+)", text)]
    if len(times) != 4097 or levels != [1, 0] * 2048 + [1]:
        raise ValueError("Incomplete edge trace or unexpected GP0 polarity")
    for i, t in enumerate(times):
        if t != times[0] + i * 512:
            raise ValueError(f"Unexpected GP0 timing at edge {i}: {t}")
    print(f"GP0: first {times[0]}, last {times[-1]}, 4096 intervals of 512 cycles")


def counter():
    checks = (1, 255, 256, 257, 4096, 65535, 65536, 65537)
    script = """stimulus asynchronous_stimulus
initial_state 1
start_cycle 0
period 500
{ 200, 0, 400, 1 }
name key_s3
end
node n5
attach n5 key_s3 gpio5
"""
    for n in checks:
        script += f"break c {500*n+50}\nrun\ntmr1h\ntmr1l\nreg(0x22)\npir1\n"
    text = simulate("timer1_counter", script)
    rows = re.findall(r"tmr1h = 0x(\w+)\s+tmr1l = 0x(\w+)\s+REG022\[0x22\] = 0x(\w+)\s+pir1 = 0x(\w+)", text)
    if len(rows) != len(checks):
        raise ValueError("Incomplete Timer1 trace")
    for n, row in zip(checks, rows):
        hi, lo, saved, flags = (int(x, 16) for x in row)
        if (hi * 256 + lo, saved, flags & 1) != (n & 65535, n & 255, int(n >= 65536)):
            raise ValueError(f"Timer1 mismatch after {n} releases: {row}")
    print("Timer1: 8 checkpoints matched through 65537 releases")


if __name__ == "__main__":
    tone()
    counter()
