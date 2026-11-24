#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${PROJECT_ROOT}"

export DISPLAY="${DISPLAY:-:0}"
export GDK_BACKEND=x11
export LIBGL_ALWAYS_SOFTWARE=1

echo "=================================================================="
echo "  Launching Utkarsh Micro-OS (x86_64 Limine Kernel) on Desktop..."
echo "  - Graphical 1024x768 Framebuffer: QEMU GTK Window (X11, gl=off)"
echo "  - Live Serial Trace: Printed below & saved to traces/qemu_desktop_gui.log"
echo "  - Close the QEMU window (or press Ctrl+C here) when finished."
echo "=================================================================="

qemu-system-x86_64 \
    -M q35 \
    -m 128M \
    -cdrom "${PROJECT_ROOT}/utkarsh-micro-os.iso" \
    -boot d \
    -no-reboot \
    -no-shutdown \
    -display gtk,gl=off \
    -name "Utkarsh Micro-OS (x86_64 Limine Kernel)" \
    -serial stdio \
    | tee "${PROJECT_ROOT}/traces/qemu_desktop_gui.log"
