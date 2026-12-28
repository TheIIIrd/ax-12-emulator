"""Local Linux PTY for uart_echo.hex or compim_loopback.hex."""
import argparse
import os
import select
import time
import tty


def receive(fd, size, seconds):
    deadline = time.monotonic() + seconds
    data = bytearray()
    while len(data) < size:
        remaining = max(0, deadline - time.monotonic())
        if not select.select([fd], [], [], remaining)[0]:
            raise SystemExit(f"Timeout: {len(data)}/{size} bytes")
        data.extend(os.read(fd, size - len(data)))
    return bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--loopback", action="store_true", help="Return A and B once for compim_loopback.hex")
    args = parser.parse_args()
    master, slave = os.openpty()
    try:
        tty.setraw(slave)
        print(os.ttyname(slave), flush=True)
        if args.loopback:
            for expected in [b"A", b"B"]:
                value = receive(master, 1, 120)
                if value != expected:
                    raise SystemExit(f"Expected {expected!r}, got {value!r}. Reset compim_loopback.hex.")
                if os.write(master, value) != 1:
                    raise SystemExit("Short write")
                print(f"Returned {value!r}", flush=True)
            input("Check RAM 20: 01 42 42. Disconnect in AX-12, then press Enter. ")
            return
        if receive(master, 5, 120) != b"AX-12":
            raise SystemExit("Expected AX-12 at 9600 baud")
        data = bytes(range(256)) * 4
        if os.write(master, data) != len(data):
            raise SystemExit("Short write")
        if receive(master, len(data), 10) != data:
            raise SystemExit("Echo mismatch")
        print("OK: 1024 bytes", flush=True)
        input("Disconnect in AX-12, then press Enter. ")
    finally:
        os.close(slave)
        os.close(master)


if __name__ == "__main__":
    main()
