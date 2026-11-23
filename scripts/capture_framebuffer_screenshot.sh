#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
ISO_PATH="${PROJECT_ROOT}/utkarsh-micro-os.iso"
OUT_DIR="${PROJECT_ROOT}/screenshots"
PPM_PATH="${OUT_DIR}/qemu_boot_framebuffer.ppm"
PNG_PATH="${OUT_DIR}/qemu_boot_framebuffer.png"
MON_SOCK="/tmp/utkarsh_qemu_mon.sock"

mkdir -p "${OUT_DIR}"
rm -f "${MON_SOCK}" "${PPM_PATH}" "${PNG_PATH}"

if [ ! -f "${ISO_PATH}" ]; then
    "${SCRIPT_DIR}/build_iso.sh"
fi

echo "[screenshot] Booting Utkarsh Micro-OS in QEMU to capture real Limine framebuffer..."
qemu-system-x86_64 \
    -M q35 \
    -m 128M \
    -cdrom "${ISO_PATH}" \
    -boot d \
    -no-reboot \
    -no-shutdown \
    -display none \
    -serial null \
    -monitor "unix:${MON_SOCK},server,nowait" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 &
QEMU_PID=$!

python3 - "${MON_SOCK}" "${PPM_PATH}" "${PNG_PATH}" <<'PY'
import socket, sys, time
from pathlib import Path
from PIL import Image

sock_path, ppm_path, png_path = sys.argv[1], sys.argv[2], sys.argv[3]

# Wait for QEMU monitor socket to appea
deadline = time.time() + 5.0
while time.time() < deadline and not Path(sock_path).exists():
    time.sleep(0.05)

# Wait for Limine + kernel boot logs to render onto the 1024x768 framebuffe
time.sleep(3.5)

s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3.0)
s.connect(sock_path)
s.recv(4096)
s.sendall(f"screendump {ppm_path}\n".encode("utf-8"))
time.sleep(0.5)
s.close()

img = Image.open(ppm_path)
img.save(png_path)
print(f"[screenshot] Captured real QEMU framebuffer: {png_path} ({img.size[0]}x{img.size[1]})")
PY

wait "${QEMU_PID}" || true
rm -f "${PPM_PATH}" "${MON_SOCK}"
