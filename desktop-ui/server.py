#!/usr/bin/env python3
"""
Utkarsh Micro-OS — Modern Desktop Environment Local Bridge Server.

Serves the interactive Desktop Environment UI on http://127.0.0.1:8765 and
exposes real local APIs connected directly to the bare-metal x86_64 Rust
Micro-OS project (real QEMU traces, analysis reports, docs, screenshots,
live QEMU boot trigger, and live `cargo test` runner via WSL).
"""

from __future__ import annotations

import csv
import json
import mimetypes
import os
import re
import subprocess
import sys
import urllib.parse
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

DESKTOP_DIR = Path(__file__).resolve().parent
PROJECT_ROOT = DESKTOP_DIR.parent
PORT = int(os.environ.get("MICROOS_UI_PORT", "8765"))
SUBPROCESS_FLAGS = getattr(subprocess, "CREATE_NO_WINDOW", 0) if os.name == "nt" else 0


def windows_to_wsl_path(p: Path) -> str:
    """Converts any local Windows path (e.g. C:\\Users\\...) to /mnt/c/Users/..."""
    resolved = str(p.resolve())
    if len(resolved) >= 2 and resolved[1] == ":":
        drive = resolved[0].lower()
        rest = resolved[2:].replace("\\", "/")
        return f"/mnt/{drive}{rest}"
    return resolved.replace("\\", "/")


WSL_PROJECT_PATH = windows_to_wsl_path(PROJECT_ROOT)


def safe_resolve_project_file(rel_path: str) -> Path | None:
    """Resolves `rel_path` strictly inside `PROJECT_ROOT` (blocks path traversal)."""
    cleaned = rel_path.lstrip("/\\")
    candidate = (PROJECT_ROOT / cleaned).resolve()
    try:
        candidate.relative_to(PROJECT_ROOT.resolve())
    except ValueError:
        return None
    if candidate.exists() and candidate.is_file():
        return candidate
    return None


def load_kernel_overview() -> dict[str, Any]:
    """Loads genuine measured outputs from the bare-metal Rust Micro-OS kernel."""
    report_path = PROJECT_ROOT / "results" / "analysis_report.json"
    task_csv_path = PROJECT_ROOT / "results" / "task_metrics_run1.csv"
    boot_log_path = PROJECT_ROOT / "traces" / "qemu_boot_run1.log"
    host_test_path = PROJECT_ROOT / "results" / "host_cargo_test.log"

    report: dict[str, Any] = {}
    if report_path.exists():
        report = json.loads(report_path.read_text(encoding="utf-8", errors="replace"))

    tasks: list[dict[str, str]] = []
    if task_csv_path.exists():
        with task_csv_path.open("r", encoding="utf-8", errors="replace") as f:
            tasks = list(csv.DictReader(f))

    boot_lines: list[str] = []
    trace_lines: list[str] = []
    if boot_log_path.exists():
        all_lines = boot_log_path.read_text(encoding="utf-8", errors="replace").splitlines()
        boot_lines = [l for l in all_lines if not l.startswith("TRACE|")][:80]
        trace_lines = [l for l in all_lines if l.startswith("TRACE|")][:120]

    host_tests_text = (
        host_test_path.read_text(encoding="utf-8", errors="replace")
        if host_test_path.exists()
        else ""
    )

    def list_rel(folder: str) -> list[str]:
        p = PROJECT_ROOT / folder
        if not p.exists():
            return []
        return sorted(
            str(f.relative_to(PROJECT_ROOT)).replace("\\", "/")
            for f in p.rglob("*")
            if f.is_file() and "__pycache__" not in str(f)
        )

    return {
        "project_name": "Utkarsh Micro-OS",
        "version": "0.1.0",
        "arch": "x86_64 Long Mode (Limine v8.x + QEMU)",
        "specialization": "Round Robin Scheduler with Dynamic Time Quantum",
        "report": report,
        "tasks": tasks,
        "boot_lines": boot_lines,
        "trace_lines": trace_lines,
        "host_tests_summary": host_tests_text,
        "files": {
            "src": list_rel("src"),
            "docs": list_rel("docs"),
            "traces": list_rel("traces"),
            "results": list_rel("results"),
            "screenshots": list_rel("screenshots"),
            "tests": list_rel("tests"),
        },
    }


def run_wsl_command(bash_cmd: str, timeout: int = 45) -> dict[str, Any]:
    """Executes a real command inside Ubuntu 22.04 WSL for live QEMU/cargo actions."""
    try:
        proc = subprocess.run(
            ["wsl", "-d", "Ubuntu-22.04", "--", "bash", "-lc", bash_cmd],
            capture_output=True,
            text=True,
            timeout=timeout,
            encoding="utf-8",
            errors="replace",
            creationflags=SUBPROCESS_FLAGS,
        )
        return {
            "ok": proc.returncode == 0,
            "returncode": proc.returncode,
            "stdout": proc.stdout[-12000:],
            "stderr": proc.stderr[-4000:],
        }
    except subprocess.TimeoutExpired:
        return {"ok": False, "returncode": 124, "stdout": "", "stderr": "Command timed out."}
    except Exception as exc:
        return {"ok": False, "returncode": -1, "stdout": "", "stderr": str(exc)}


def _clean_ssid(name: str) -> str:
    """Strips surrounding whitespace and invisible filler characters from SSIDs."""
    return name.strip(" \t\r\n\u3164\u200b\u200c\u200d\ufeff")


def _run_hidden(cmd: list[str], timeout: int = 8) -> tuple[int, str, str]:
    """Runs a command without flashing a console window and returns (rc, stdout, stderr)."""
    try:
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout,
            encoding="utf-8",
            errors="replace",
            creationflags=SUBPROCESS_FLAGS,
        )
        return proc.returncode, (proc.stdout or ""), (proc.stderr or "")
    except Exception as exc:
        return -1, "", str(exc)


def _get_windows_wifi_profiles() -> list[str]:
    """Returns real saved Windows Wi-Fi profiles (works without Location permission)."""
    profiles: list[str] = []
    seen: set[str] = set()
    _, out, _ = _run_hidden(["netsh", "wlan", "show", "profiles"], timeout=6)
    for line in out.splitlines():
        m = re.match(r"^\s*(?:All|Current)\s+User\s+Profile\s*:\s*(.+)$", line)
        if not m:
            continue
        ssid = _clean_ssid(m.group(1))
        if ssid and ssid not in seen:
            seen.add(ssid)
            profiles.append(ssid)
    return profiles


def scan_windows_wifi() -> dict[str, Any]:
    """Scans real Windows Wi-Fi adapter state, live nearby SSIDs, and saved profiles."""
    adapter_info: dict[str, str] = {
        "connected": "",
        "connectivity": "",
        "adapter": "",
        "adapter_name": "Wi-Fi",
        "status": "Unknown",
        "link_speed": "",
        "ip": "",
    }
    raw_chunks: list[str] = []
    location_required = False

    if os.name == "nt":
        ps_script = (
            "$prof = Get-NetConnectionProfile -ErrorAction SilentlyContinue "
            "| Where-Object { $_.InterfaceAlias -like '*Wi-Fi*' -or $_.InterfaceAlias -like '*WLAN*' } "
            "| Select-Object -First 1; "
            "$adp = Get-NetAdapter -ErrorAction SilentlyContinue "
            "| Where-Object { $_.Name -like '*Wi-Fi*' -or $_.Name -like '*WLAN*' -or $_.InterfaceDescription -like '*Wi-Fi*' -or $_.InterfaceDescription -like '*Wireless*' } "
            "| Select-Object -First 1; "
            "$ip = if ($adp) { (Get-NetIPAddress -InterfaceIndex $adp.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -First 1).IPAddress } else { '' }; "
            "[pscustomobject]@{"
            "connected = if ($prof) { [string]$prof.Name } else { '' };"
            "connectivity = if ($prof) { [string]$prof.IPv4Connectivity } else { '' };"
            "adapter = if ($adp) { [string]$adp.InterfaceDescription } else { '' };"
            "adapter_name = if ($adp) { [string]$adp.Name } else { 'Wi-Fi' };"
            "status = if ($adp) { [string]$adp.Status } else { 'Unknown' };"
            "link_speed = if ($adp) { [string]$adp.LinkSpeed } else { '' };"
            "ip = if ($ip) { [string]$ip } else { '' }"
            "} | ConvertTo-Json -Compress"
        )
        rc, out, _ = _run_hidden(["powershell", "-NoProfile", "-Command", ps_script], timeout=8)
        if rc == 0 and out.strip():
            try:
                parsed_info = json.loads(out.strip())
                if isinstance(parsed_info, dict):
                    for k in adapter_info:
                        if parsed_info.get(k) is not None:
                            adapter_info[k] = str(parsed_info[k]).strip()
            except Exception:
                pass

    # 1. Inspect current WLAN interface (gives live signal/auth when Location permission is enabled)
    active_ssid = _clean_ssid(adapter_info["connected"])
    active_signal = ""
    active_auth = ""
    active_radio = ""
    iface_state = ""

    _, iface_out, iface_err = _run_hidden(["netsh", "wlan", "show", "interfaces"], timeout=6)
    iface_text = (iface_out + "\n" + iface_err).strip()
    if iface_text:
        raw_chunks.append(iface_text)
    if "location permission" in iface_text.lower():
        location_required = True
    for line in iface_out.splitlines():
        s = line.strip()
        m_ssid = re.match(r"^SSID\s*:\s*(.+)$", s)
        if m_ssid:
            cleaned = _clean_ssid(m_ssid.group(1))
            if cleaned:
                active_ssid = cleaned
        elif re.match(r"^State\s*:\s*(.+)$", s):
            iface_state = s.split(":", 1)[1].strip()
        elif re.match(r"^Signal\s*:\s*(.+)$", s):
            active_signal = s.split(":", 1)[1].strip()
        elif re.match(r"^Authentication\s*:\s*(.+)$", s):
            active_auth = s.split(":", 1)[1].strip()
        elif re.match(r"^Radio type\s*:\s*(.+)$", s):
            active_radio = s.split(":", 1)[1].strip()

    # 2. Saved Windows Wi-Fi profiles (always available on Windows)
    saved_profiles = _get_windows_wifi_profiles()
    saved_set = set(saved_profiles)

    # 3. Live nearby Wi-Fi scan (returns all visible SSIDs + signal % when Location permission is enabled)
    _, net_out, net_err = _run_hidden(["netsh", "wlan", "show", "networks", "mode=bssid"], timeout=8)
    net_text = (net_out + "\n" + net_err).strip()
    if net_text:
        raw_chunks.append(net_text)
    if "location permission" in net_text.lower():
        location_required = True

    live_by_ssid: dict[str, dict[str, Any]] = {}
    cur_ssid = ""
    cur_auth = "Unknown"
    cur_enc = ""
    cur_sig = -1

    def flush_cur() -> None:
        nonlocal cur_ssid, cur_auth, cur_enc, cur_sig
        if not cur_ssid:
            return
        existing = live_by_ssid.get(cur_ssid)
        sig_val = cur_sig
        auth_label = cur_auth if cur_auth != "Unknown" else (cur_enc or "Wi-Fi")
        if existing is None or sig_val > existing["_sig_num"]:
            live_by_ssid[cur_ssid] = {
                "ssid": cur_ssid,
                "auth": auth_label,
                "signal": f"{sig_val}%" if sig_val >= 0 else "—",
                "_sig_num": sig_val,
                "connected": cur_ssid == active_ssid,
                "saved": cur_ssid in saved_set,
                "source": "live",
            }
        cur_ssid = ""
        cur_auth = "Unknown"
        cur_enc = ""
        cur_sig = -1

    for line in net_out.splitlines():
        s = line.strip()
        m_ssid = re.match(r"^SSID\s+\d+\s*:\s*(.*)$", s)
        if m_ssid:
            flush_cur()
            cleaned = _clean_ssid(m_ssid.group(1))
            cur_ssid = cleaned  # skip completely hidden/blank SSIDs in UI clutter
            continue
        if not cur_ssid:
            continue
        if s.startswith("Authentication") and ":" in s:
            cur_auth = s.split(":", 1)[1].strip() or cur_auth
        elif s.startswith("Encryption") and ":" in s:
            cur_enc = s.split(":", 1)[1].strip() or cur_enc
        elif s.startswith("Signal") and ":" in s:
            m_sig = re.search(r"(\d+)\s*%", s)
            if m_sig:
                cur_sig = max(cur_sig, int(m_sig.group(1)))
    flush_cur()

    networks: list[dict[str, Any]] = []
    if live_by_ssid:
        scan_mode = "live"
        if active_ssid and active_ssid not in live_by_ssid:
            live_by_ssid[active_ssid] = {
                "ssid": active_ssid,
                "auth": active_auth or "Active Wi-Fi",
                "signal": active_signal or "Connected",
                "_sig_num": 101,
                "connected": True,
                "saved": active_ssid in saved_set,
                "source": "connected",
            }
        ordered = sorted(
            live_by_ssid.values(),
            key=lambda n: (0 if n["connected"] else 1, -n["_sig_num"], n["ssid"].lower()),
        )
        for item in ordered:
            item.pop("_sig_num", None)
            networks.append(item)
    else:
        scan_mode = "profiles_only"
        seen_names: set[str] = set()
        if active_ssid:
            seen_names.add(active_ssid)
            networks.append(
                {
                    "ssid": active_ssid,
                    "auth": active_auth or (adapter_info["connectivity"] or "Active Wi-Fi"),
                    "signal": active_signal or "Connected",
                    "connected": True,
                    "saved": True,
                    "source": "connected",
                }
            )
        for prof_name in saved_profiles:
            if prof_name in seen_names:
                continue
            seen_names.add(prof_name)
            networks.append(
                {
                    "ssid": prof_name,
                    "auth": "Saved Profile",
                    "signal": "Saved",
                    "connected": False,
                    "saved": True,
                    "source": "saved",
                }
            )

    adapter_up = adapter_info["status"].lower() == "up" or iface_state.lower() == "connected" or bool(active_ssid)
    return {
        "ok": True,
        "enabled": adapter_up,
        "connected": active_ssid,
        "connectivity": adapter_info["connectivity"],
        "adapter": adapter_info["adapter"] or adapter_info["adapter_name"],
        "link_speed": adapter_info["link_speed"],
        "ip": adapter_info["ip"] or "127.0.0.1 (Local Bridge)",
        "signal": active_signal,
        "radio": active_radio,
        "scan_mode": scan_mode,
        "location_permission_required": location_required and scan_mode != "live",
        "networks": networks,
        "raw": "\n\n".join(raw_chunks)[:3000],
    }


class MicroOSHandler(BaseHTTPRequestHandler):
    def log_message(self, format: str, *args: Any) -> None:
        # Keep console output tidy
        pass

    def _read_json_body(self) -> dict[str, Any]:
        try:
            length = min(int(self.headers.get("Content-Length", "0")), 8192)
        except ValueError:
            length = 0
        if length <= 0:
            return {}
        try:
            raw = self.rfile.read(length).decode("utf-8", errors="replace")
            parsed = json.loads(raw)
            return parsed if isinstance(parsed, dict) else {}
        except Exception:
            return {}

    def _send_json(self, data: Any, status: int = 200) -> None:
        body = json.dumps(data).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_file(self, path: Path) -> None:
        mime, _ = mimetypes.guess_type(str(path))
        if not mime:
            mime = "text/plain; charset=utf-8"
        raw = path.read_bytes()
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        qs = urllib.parse.parse_qs(parsed.query)

        if path == "/" or path == "/index.html":
            self._send_file(DESKTOP_DIR / "index.html")
            return

        if path == "/favicon.ico":
            self.send_response(HTTPStatus.NO_CONTENT)
            self.end_headers()
            return

        if path in ("/style.css", "/app.js", "/games.js"):
            target = DESKTOP_DIR / path.lstrip("/")
            if target.exists():
                self._send_file(target)
                return

        if path == "/api/overview":
            self._send_json(load_kernel_overview())
            return

        if path == "/api/file":
            rel = qs.get("path", [""])[0]
            target = safe_resolve_project_file(rel)
            if not target:
                self._send_json({"error": "File not found"}, status=404)
                return
            try:
                content = target.read_text(encoding="utf-8", errors="replace")
                self._send_json({"path": rel, "size": target.stat().st_size, "content": content[:60000]})
            except Exception as exc:
                self._send_json({"error": str(exc)}, status=500)
            return

        if path == "/api/ping":
            host = qs.get("host", ["google.com"])[0].strip() or "google.com"
            if len(host) > 120 or not re.match(r"^[A-Za-z0-9.:_-]+$", host):
                self._send_json({"ok": False, "output": f"ping: invalid host '{host}'"}, status=400)
                return
            try:
                # Run genuine ICMP ping (preferring WSL Linux ping for sub-ms precision,
                # falling back to native Windows PING.EXE -n 3 -l 56) and format in
                # standard Unix/BusyBox style.
                resolved_ip = host
                replies: list[tuple[int, int, float]] = []  # (seq, ttl, time_ms)
                raw_err = ""

                # Try WSL Linux ping first for real sub-millisecond timing
                wsl_ok = False
                try:
                    proc = subprocess.run(
                        ["wsl", "-d", "Ubuntu-22.04", "--", "ping", "-n", "-c", "3", "-W", "3", host],
                        capture_output=True,
                        text=True,
                        timeout=12,
                        encoding="utf-8",
                        errors="replace",
                        creationflags=SUBPROCESS_FLAGS,
                    )
                    out = proc.stdout or ""
                    raw_err = (proc.stderr or "").strip()
                    m_ip = re.search(r"PING\s+\S+\s+\(([^)]+)\)", out)
                    if m_ip:
                        resolved_ip = m_ip.group(1)
                    for idx, m in enumerate(
                        re.finditer(r"from\s+([^\s:]+):.*ttl=(\d+)\s+time=([\d.]+)\s*ms", out)
                    ):
                        resolved_ip = m.group(1)
                        replies.append((idx, int(m.group(2)), float(m.group(3))))
                    if replies or proc.returncode == 0:
                        wsl_ok = True
                except Exception:
                    wsl_ok = False

                if not wsl_ok and not replies:
                    ping_exe = r"C:\Windows\System32\PING.EXE" if os.name == "nt" else "ping"
                    flag = "-n" if os.name == "nt" else "-c"
                    cmd = [ping_exe, flag, "3", "-l", "56", host] if os.name == "nt" else [ping_exe, flag, "3", host]
                    proc = subprocess.run(
                        cmd,
                        capture_output=True,
                        text=True,
                        timeout=14,
                        encoding="utf-8",
                        errors="replace",
                        creationflags=SUBPROCESS_FLAGS,
                    )
                    out = proc.stdout or ""
                    raw_err = (proc.stderr or out).strip()
                    m_ip = re.search(r"\[([0-9a-fA-F:.]+)\]", out)
                    if m_ip:
                        resolved_ip = m_ip.group(1)
                    for idx, m in enumerate(
                        re.finditer(r"Reply from ([^:]+):.*time[=<]([\d.]+)ms\s+TTL=(\d+)", out, re.IGNORECASE)
                    ):
                        resolved_ip = m.group(1)
                        replies.append((idx, int(m.group(3)), float(m.group(2))))

                transmitted = 3
                received = len(replies)
                loss_pct = int(round(((transmitted - received) / transmitted) * 100))

                if received == 0 and raw_err and "could not find" in raw_err.lower() or (received == 0 and "unknown" in raw_err.lower()):
                    self._send_json({"ok": False, "output": f"ping: bad address '{host}'"})
                    return

                lines = [f"PING {host} ({resolved_ip}): 56 data bytes"]
                for seq, ttl, t_ms in replies:
                    lines.append(f"64 bytes from {resolved_ip}: seq={seq} ttl={ttl} time={t_ms:.3f} ms")
                lines.append("")
                lines.append(f"--- {host} ping statistics ---")
                lines.append(
                    f"{transmitted} packets transmitted, {received} packets received, {loss_pct}% packet loss"
                )
                if replies:
                    times = [t for _, _, t in replies]
                    t_min = min(times)
                    t_avg = sum(times) / len(times)
                    t_max = max(times)
                    lines.append(f"round-trip min/avg/max = {t_min:.3f}/{t_avg:.3f}/{t_max:.3f} ms")

                self._send_json(
                    {
                        "ok": received > 0,
                        "host": host,
                        "ip": resolved_ip,
                        "lines": lines,
                        "output": "\n".join(lines),
                    }
                )
            except subprocess.TimeoutExpired:
                self._send_json({"ok": False, "output": f"ping: request to {host} timed out."})
            except Exception as exc:
                self._send_json({"ok": False, "output": f"ping: {exc}"}, status=500)
            return

        if path == "/api/wifi-scan":
            self._send_json(scan_windows_wifi())
            return

        if path.startswith("/project-files/"):
            rel = urllib.parse.unquote(path[len("/project-files/"):])
            target = safe_resolve_project_file(rel)
            if target:
                self._send_file(target)
                return

        self.send_error(HTTPStatus.NOT_FOUND, "Not Found")

    def do_POST(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path

        if path == "/api/run-qemu":
            cmd = (
                f'cd "{WSL_PROJECT_PATH}" && '
                f"./scripts/run_qemu.sh headless traces/qemu_desktop_live.log 30 && "
                f"cat traces/qemu_desktop_live.log"
            )
            res = run_wsl_command(cmd, timeout=40)
            self._send_json(res)
            return

        if path == "/api/open-qemu-window":
            try:
                bat_path = str(PROJECT_ROOT / "Launch-Utkarsh-Micro-OS.bat")
                subprocess.Popen(
                    ["cmd.exe", "/c", "start", "", "cmd.exe", "/k", bat_path],
                    cwd=str(PROJECT_ROOT),
                )
                self._send_json({"ok": True, "message": "Launched live QEMU framebuffer window on Windows Desktop."})
            except Exception as exc:
                self._send_json({"ok": False, "error": str(exc)}, status=500)
            return

        if path == "/api/run-tests":
            cmd = f'cd "{WSL_PROJECT_PATH}" && cargo test'
            res = run_wsl_command(cmd, timeout=60)
            self._send_json(res)
            return

        if path == "/api/wifi-connect":
            body = self._read_json_body()
            ssid = _clean_ssid(str(body.get("ssid", "")))
            if not ssid or len(ssid) > 64 or any(ord(ch) < 32 for ch in ssid):
                self._send_json({"ok": False, "message": "Invalid Wi-Fi network name."}, status=400)
                return
            saved = set(_get_windows_wifi_profiles())
            if ssid not in saved:
                self._send_json(
                    {
                        "ok": False,
                        "needs_windows_ui": True,
                        "message": f"'{ssid}' has no saved Windows profile yet. Click 'Windows Wi-Fi' to connect once and save its credentials.",
                    }
                )
                return
            rc, out, err = _run_hidden(["netsh", "wlan", "connect", f"name={ssid}"], timeout=8)
            msg = (out or err).strip() or (f"Connection request sent for '{ssid}'." if rc == 0 else "Failed to connect.")
            self._send_json({"ok": rc == 0, "ssid": ssid, "message": msg})
            return

        if path == "/api/wifi-disconnect":
            rc, out, err = _run_hidden(["netsh", "wlan", "disconnect"], timeout=8)
            msg = (out or err).strip() or ("Disconnected from Wi-Fi." if rc == 0 else "Failed to disconnect.")
            self._send_json({"ok": rc == 0, "message": msg})
            return

        if path == "/api/wifi-open-settings":
            body = self._read_json_body()
            page = str(body.get("page", "wifi")).strip().lower()
            uris = {
                "location": "ms-settings:privacy-location",
                "wifi": "ms-settings:network-wifi",
            }
            uri = uris.get(page)
            if not uri:
                self._send_json({"ok": False, "message": "Unknown settings page."}, status=400)
                return
            try:
                if os.name == "nt":
                    os.startfile(uri)  # type: ignore[attr-defined]
                self._send_json({"ok": True, "uri": uri, "message": f"Opened Windows Settings ({uri})."})
            except Exception as exc:
                self._send_json({"ok": False, "message": str(exc)}, status=500)
            return

        self.send_error(HTTPStatus.NOT_FOUND, "Not Found")


def _ensure_windowless_streams() -> None:
    """Ensures sys.stdout/sys.stderr are valid writable streams under pythonw.exe."""
    if sys.stdout is not None and sys.stderr is not None:
        return
    try:
        log_dir = Path(os.environ.get("LOCALAPPDATA") or os.environ.get("TEMP") or str(DESKTOP_DIR)) / "UtkarshMicroOS"
        log_dir.mkdir(parents=True, exist_ok=True)
        log_stream = open(log_dir / "bridge-server.log", "a", encoding="utf-8", buffering=1)
    except Exception:
        log_stream = open(os.devnull, "w", encoding="utf-8")
    if sys.stdout is None:
        sys.stdout = log_stream
    if sys.stderr is None:
        sys.stderr = log_stream


def main() -> None:
    _ensure_windowless_streams()
    try:
        server = ThreadingHTTPServer(("127.0.0.1", PORT), MicroOSHandler)
    except OSError as exc:
        if getattr(exc, "winerror", None) == 10048 or exc.errno in (98, 10048):
            print(f"[Utkarsh Micro-OS Desktop UI] Port {PORT} is already active; exiting duplicate instance.", flush=True)
            return
        raise
    print(f"[Utkarsh Micro-OS Desktop UI] Serving at http://127.0.0.1:{PORT}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
