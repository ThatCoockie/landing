#!/usr/bin/env python3
"""Startet NovaOS in QEMU ohne Fenster, steuert Maus/Tastatur fern und macht
Bildschirmfotos. Nuetzlich zum automatischen Testen.

Aufruf: python3 tools/qemu_test.py [bios|uefi] [ausgabeordner]
"""
import os
import socket
import subprocess
import sys
import time

from PIL import Image

mode = sys.argv[1] if len(sys.argv) > 1 else "bios"
out = sys.argv[2] if len(sys.argv) > 2 else "build/shots"
os.makedirs(out, exist_ok=True)
sock_path = os.path.join(out, "monitor.sock")
if os.path.exists(sock_path):
    os.remove(sock_path)

args = [
    "qemu-system-x86_64", "-M", "q35", "-m", "256M", "-cdrom", "build/novaos.iso",
    "-display", "none", "-serial", f"file:{out}/serial.log",
    "-monitor", f"unix:{sock_path},server,nowait", "-rtc", "base=localtime",
    "-vga", "std",
]
if mode == "uefi":
    args += ["-bios", "/usr/share/ovmf/OVMF.fd"]
qemu = subprocess.Popen(args)

for _ in range(100):
    if os.path.exists(sock_path):
        break
    time.sleep(0.1)
mon = socket.socket(socket.AF_UNIX)
mon.connect(sock_path)


def cmd(c, wait=0.15):
    mon.sendall((c + "\n").encode())
    time.sleep(wait)
    try:
        mon.setblocking(False)
        mon.recv(65536)
    except BlockingIOError:
        pass
    finally:
        mon.setblocking(True)


def shot(name):
    ppm = os.path.join(out, name + ".ppm")
    cmd(f"screendump {ppm}", 1.0)
    Image.open(ppm).save(os.path.join(out, name + ".png"))
    os.remove(ppm)


def move(dx, dy):
    """Bewegt in kleinen Schritten (<= 5 Pixel), damit keine Beschleunigung greift."""
    steps = max(abs(dx), abs(dy)) // 5 + 1
    done_x = done_y = 0
    for i in range(1, steps + 1):
        tx, ty = dx * i // steps, dy * i // steps
        cmd(f"mouse_move {tx - done_x} {ty - done_y}", 0.01)
        done_x, done_y = tx, ty


def type_text(keys):
    for k in keys:
        cmd(f"sendkey {k}", 0.06)


time.sleep(float(os.environ.get("BOOT_WAIT", "12")))
shot("01_start")

# Notizen anklicken (holt das Fenster nach vorne) und etwas tippen
move(-440, -150)                      # Zeiger auf (200, 250)
cmd("mouse_button 1", 0.2)
cmd("mouse_button 0", 0.4)
type_text(["shift-h", "a", "l", "l", "o", "spc", "w", "e", "l", "t", "shift-1", "ret",
           "shift-g", "r", "bracket_left", "minus", "e", "spc", "a", "u", "s", "spc",
           "shift-n", "o", "v", "a", "shift-o", "shift-s"])
shot("02_notizen")

# Fenster an der Titelleiste greifen und verschieben
move(40, -162)                        # Titelleiste der Notizen (240, 88)
cmd("mouse_button 1", 0.2)
move(300, 120)
cmd("mouse_button 0", 0.5)
shot("03_verschoben")

# Ueber das Dock fahren (Tooltip zeigt sich) und "Dateien" oeffnen
move(-64, 546)                        # Dateien-Symbol (476, 754)
time.sleep(0.4)
shot("04_dock_hover")
cmd("mouse_button 1", 0.2)
cmd("mouse_button 0", 0.6)
shot("05_dateien")

mon.sendall(b"quit\n")
qemu.wait(timeout=10)
print(open(os.path.join(out, "serial.log"), errors="replace").read())
