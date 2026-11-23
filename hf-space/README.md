---
title: Utkarsh Micro-OS — Round Robin & Dynamic Quantum Simulator
emoji: ⚙️
colorFrom: blue
colorTo: indigo
sdk: gradio
sdk_version: 4.44.0
python_version: "3.10"
app_file: app.py
pinned: false
short_description: Interactive Round Robin & Dynamic Time Quantum scheduler simulator (companion to Utkarsh Micro-OS CA-6).
---

# Utkarsh Micro-OS — Interactive Scheduler Simulator (Hugging Face Space)

> **Important Educational Notice:** This Hugging Face Space is an **interactive Python scheduler simulator** built as a visual companion to **Utkarsh Micro-OS** (Operating Systems CA-6). It models the exact same Round Robin and Dynamic Time Quantum algorithms used by the kernel so students can explore ready-queue dynamics, quantum adaptation, waiting time, and turnaround time interactively. **It is NOT the actual bare-metal x86_64 Rust kernel** (which runs on Limine + QEMU in the parent repository).

## What You Can Explore

- **Multiple tasks** with configurable arrival times, total CPU burst lengths, and interactive yield intervals.
- **FIFO Ready Queue** state transitions at every scheduling decision.
- **Static Round Robin** vs **Dynamic Time Quantum Round Robin** side-by-side comparison.
- **Live Dynamic Quantum evolution** (`HIGH_LOAD_TIGHTEN`, `INTERACTIVE_BURST_FIT`, `BALANCED_BASE`, `LOW_LOAD_CPU_EXPAND`).
- **Quantitative metrics:** Context-switch count, waiting time, turnaround time, response time, quantum adjustments, and Jain's fairness index.
- **Visual Scheduling Timeline (Gantt Chart)** and ready-queue depth trace.

## Deploy to Hugging Face Spaces

1. Create a new Space on [huggingface.co/spaces](https://huggingface.co/spaces) with **Gradio** SDK.
2. Upload all files inside `hf-space/` (`README.md`, `app.py`, `simulator.py`, `requirements.txt`) to the Space repository (or push via `git push`).
3. Hugging Face automatically installs `requirements.txt` and launches `app.py`.

## Run Locally

```bash
cd hf-space
pip install -r requirements.txt
python3 app.py
```
