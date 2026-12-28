"""Optional PIC12F675 cross-check. Run from the source root, with gpsim on PATH."""
import argparse
from pathlib import Path
import re
import subprocess

DEMOS = ("led_pattern", "piezo_tone", "timer1_counter", "uart_echo",
         "display_counter", "reset_counter", "adc_leds")


def run(command, commands=""):
    return subprocess.run(command, input=commands, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=True,
                          timeout=15, encoding="utf-8", errors="replace").stdout


def gpsim(path, commands):
    text = run(["gpsim", "-i", "-p", "p12f675", path], commands + "quit\n")
    if "***ERROR" in text or "Exiting gpsim" not in text:
        raise ValueError(f"{path}: gpsim command failed\n{text[-1200:]}")
    return text


def trace(cli, name, steps):
    path = Path("examples") / (name + ".hex")
    ours = run([cli, path, "--cpu-steps", str(steps)])
    other = gpsim(path, "step 1\nW\nstatus\ncycles\n" * steps)
    rows = [line.split() for line in ours.splitlines() if re.match(r"^[0-9A-F]{4}  ", line)]
    fields = [r"^0x\w+ p12f675 0x(\w+)", r"^0x\w+ p12f675 0x\w+ 0x(\w+)",
              r"^W = 0x(\w+)", r"^status = 0x(\w+)", r"^\d+ = 0x(\w+)"]
    columns = [re.findall(pattern, other, re.M) for pattern in fields]
    if len(rows) != steps or any(len(c) != steps for c in columns):
        raise ValueError(f"{name}: incomplete or unrecognized trace")
    for step, (row, values) in enumerate(zip(rows, zip(*columns)), 1):
        a = [int(x, 16) for x in row[:2] + row[-4:-2]] + [int(row[-1])]
        b = [int(x, 16) for x in values]
        if a != b:
            raise ValueError(f"{name} step {step} (PC, opcode, W, STATUS, cycles): AX-12 {a}, gpsim {b}")
    print(f"{name}: {steps} instructions matched")


def comparator(cli, mv, version):
    path = Path("tests/fixtures/comparator_modes.hex")
    ours = run([cli, path, "--board"], f"jp1 ain\njp5 off\nvr1 {mv}\nstep 200\nram\nquit\n")
    row = next(line for line in ours.splitlines() if line.startswith("RAM 20:"))
    a = bytes.fromhex(row[7:])[:7]
    commands = f"""module library libgpsim_modules
module load pullup pu
pu.voltage = {mv/1000}
pu.resistance = 100
node n0
attach n0 pu.pin gpio0
node n1
attach n1 gpio1
step 200
gpio0
"""
    other = gpsim(path, commands + "".join(f"reg(0x{i:X})\n" for i in range(32, 39)))
    voltage = re.search(r"nodeVoltage=\s*([\d.]+)V", other)
    if not voltage or abs(float(voltage[1])*1000-mv) > 1:
        raise ValueError("Check gpsim pullup module and GP0 voltage")
    b = bytes(int(x, 16) for x in re.findall(r"^REG02[0-6]\[0x2[0-6]\] = 0x(\w+)", other, re.M))
    expected = bytes.fromhex("42 44 02 04 00 01 0E" if mv == 3750 else "42 44 02 04 00 00 4E")
    print(f"{mv} mV: AX-12 {a.hex(' ')} | gpsim {b.hex(' ')}")
    if a != expected:
        raise ValueError("AX-12 differs from DS41190G Fig. 6-2")
    if a == b:
        print("Comparator results matched")
    elif "0.32.1 " in version and b == bytes.fromhex("02 44 42 04") + expected[4:]:
        print("DIFFERENCE: gpsim 0.32.1 reverses COUT in mode 010 (20h and 22h)")
    else:
        raise ValueError("Unclassified comparator difference")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path, help="Path to the AX-12 console executable")
    parser.add_argument("--steps", type=int, default=120, help="Instructions per demo (1..10000)")
    args = parser.parse_args()
    if not 1 <= args.steps <= 10000:
        parser.error("--steps must be in 1..10000")
    cli = args.cli.resolve()
    version = run(["gpsim", "--version"]).strip()
    print(version)
    failed = False
    for demo in DEMOS:
        try:
            trace(cli, demo, args.steps)
        except ValueError as error:
            print(error)
            failed = True
    for level in (750, 3750):
        comparator(cli, level, version)
    raise SystemExit(int(failed))
