#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
PROFILE="${1:-debug}"

cd "${PROJECT_ROOT}"

if [ ! -x "${PROJECT_ROOT}/limine/limine" ]; then
    echo "[build_iso] Limine not found; running scripts/fetch_limine.sh..."
    "${SCRIPT_DIR}/fetch_limine.sh"
fi

echo "[build_iso] Building bare-metal x86_64 kernel (${PROFILE})..."
if [ "${PROFILE}" = "release" ]; then
    cargo build --release --target x86_64-unknown-none --features kernel --bin utkarsh-micro-os
    KERNEL_ELF="${PROJECT_ROOT}/target/x86_64-unknown-none/release/utkarsh-micro-os"
else
    cargo build --target x86_64-unknown-none --features kernel --bin utkarsh-micro-os
    KERNEL_ELF="${PROJECT_ROOT}/target/x86_64-unknown-none/debug/utkarsh-micro-os"
fi

ISO_ROOT="${PROJECT_ROOT}/target/iso_root"
ISO_PATH="${PROJECT_ROOT}/utkarsh-micro-os.iso"

rm -rf "${ISO_ROOT}"
mkdir -p "${ISO_ROOT}/boot/limine" "${ISO_ROOT}/EFI/BOOT"

cp -v "${KERNEL_ELF}" "${ISO_ROOT}/boot/utkarsh-micro-os"
cp -v "${PROJECT_ROOT}/limine.conf" "${ISO_ROOT}/boot/limine/limine.conf"
cp -v "${PROJECT_ROOT}/limine.conf" "${ISO_ROOT}/limine.conf"

cp -v "${PROJECT_ROOT}/limine/limine-bios.sys" "${ISO_ROOT}/boot/limine/"
cp -v "${PROJECT_ROOT}/limine/limine-bios-cd.bin" "${ISO_ROOT}/boot/limine/"
cp -v "${PROJECT_ROOT}/limine/limine-uefi-cd.bin" "${ISO_ROOT}/boot/limine/"
cp -v "${PROJECT_ROOT}/limine/BOOTX64.EFI" "${ISO_ROOT}/EFI/BOOT/"

echo "[build_iso] Packaging hybrid BIOS+UEFI ISO via xorriso..."
xorriso -as mkisofs \
    -b boot/limine/limine-bios-cd.bin \
    -no-emul-boot -boot-load-size 4 -boot-info-table \
    --efi-boot boot/limine/limine-uefi-cd.bin \
    -efi-boot-part --efi-boot-image --protective-msdos-label \
    "${ISO_ROOT}" -o "${ISO_PATH}"

echo "[build_iso] Installing Limine BIOS stages onto ${ISO_PATH}..."
"${PROJECT_ROOT}/limine/limine" bios-install "${ISO_PATH}"

echo "[build_iso] Successfully created ${ISO_PATH}"
