#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${PROJECT_ROOT}"

echo "=================================================================="
echo "  Utkarsh Micro-OS — Full Verification Pipeline (Host + QEMU + TC6)"
echo "=================================================================="

echo ""
echo "[1/5] Running host-side Rust unit & mechanism tests (cargo test)..."
cargo test | tee "${PROJECT_ROOT}/results/host_cargo_test.log"

echo ""
echo "[2/5] Building bare-metal x86_64 kernel & hybrid Limine ISO..."
"${SCRIPT_DIR}/build_iso.sh"

echo ""
echo "[3/5] Booting QEMU Run 1 (TC1–TC5 bare-metal integration suite)..."
"${SCRIPT_DIR}/run_qemu.sh" headless "${PROJECT_ROOT}/traces/qemu_boot_run1.log" 30

echo ""
echo "[4/5] Booting QEMU Run 2 (TC6 repeatability verification)..."
"${SCRIPT_DIR}/run_qemu.sh" headless "${PROJECT_ROOT}/traces/qemu_boot_run2.log" 30

echo ""
echo "[5/5] Parsing genuine QEMU traces & generating plots in results/..."
python3 "${SCRIPT_DIR}/analyze_traces.py"

echo ""
echo "=================================================================="
echo "  ALL VERIFICATION STAGES PASSED!"
echo "=================================================================="
