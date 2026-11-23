#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
LIMINE_DIR="${PROJECT_ROOT}/limine"

if [ ! -d "${LIMINE_DIR}" ]; then
    echo "[fetch_limine] Cloning Limine v8.x-binary..."
    git clone https://github.com/limine-bootloader/limine.git --branch=v8.x-binary --depth=1 "${LIMINE_DIR}"
else
    echo "[fetch_limine] Limine directory already exists at ${LIMINE_DIR}"
fi

echo "[fetch_limine] Building limine host utility..."
make -C "${LIMINE_DIR}"
echo "[fetch_limine] Done."
