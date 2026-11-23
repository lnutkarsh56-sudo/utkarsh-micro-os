#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
ISO_PATH="${PROJECT_ROOT}/utkarsh-micro-os.iso"

MODE="${1:-headless}"
LOG_OUT="${2:-${PROJECT_ROOT}/traces/qemu_boot.log}"
TIMEOUT_SEC="${3:-30}"

mkdir -p "$(dirname "${LOG_OUT}")"

if [ ! -f "${ISO_PATH}" ]; then
    "${SCRIPT_DIR}/build_iso.sh"
fi

QEMU_COMMON=(
    -M q35
    -m 128M
    -cdrom "${ISO_PATH}"
    -boot d
    -no-reboot
    -no-shutdown
    -device isa-debug-exit,iobase=0xf4,iosize=0x04
)

echo "[run_qemu] Launching Utkarsh Micro-OS in QEMU (mode=${MODE}, log=${LOG_OUT})..."

set +e
if [ "${MODE}" = "uefi" ] && [ -f /usr/share/OVMF/OVMF_CODE.fd ]; then
    timeout "${TIMEOUT_SEC}s" qemu-system-x86_64 \
        "${QEMU_COMMON[@]}" \
        -drive if=pflash,unit=0,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE.fd \
        -display none \
        -serial stdio \
        > "${LOG_OUT}" 2>&1
    EXIT_CODE=$?
elif [ "${MODE}" = "gui" ]; then
    qemu-system-x86_64 \
        "${QEMU_COMMON[@]}" \
        -serial "file:${LOG_OUT}"
    EXIT_CODE=$?
else
    timeout "${TIMEOUT_SEC}s" qemu-system-x86_64 \
        "${QEMU_COMMON[@]}" \
        -display none \
        -serial stdio \
        > "${LOG_OUT}" 2>&1
    EXIT_CODE=$?
fi
set -e

# Strip carriage returns for clean Unix logs
sed -i 's/\r$//' "${LOG_OUT}" || true

echo "[run_qemu] QEMU exited with code ${EXIT_CODE} (expected 33 for QemuExitCode::Success)"
if [ "${EXIT_CODE}" -eq 33 ]; then
    echo "[run_qemu] PASS: Bare-metal kernel suite succeeded!"
    exit 0
else
    echo "[run_qemu] FAIL: Unexpected QEMU exit code ${EXIT_CODE}. Tail of log:"
    tail -n 40 "${LOG_OUT}" || true
    exit 1
fi
