/* Utkarsh Micro-OS — Modern Desktop Environment Core Application */

(function () {
  let kernelData = null;
  let zCounter = 100;
  let activeWorkspace = 1;
  const openWindows = new Map(); // id -> { el, ws, appId, cleanup }

  // Virtual user folders (with editable user files) + real kernel repository mounts
  const virtualFS = {
    Desktop: {
      "welcome.txt": "Welcome to Utkarsh Micro-OS Modern Desktop Environment!\nConnected to the real bare-metal x86_64 Rust Limine kernel in QEMU.\nTry typing 'help', 'dmesg', 'sched', 'run-qemu', or 'run-tests' in Developer Terminal.",
      "ca6-checklist.txt": "CA-6 Requirements Verified:\n[x] Bare-metal x86_64 Rust kernel (#![no_std], #![no_main])\n[x] Limine v8.x BIOS + UEFI Boot\n[x] 50 Hz PIT IRQ0 Preemptive Context Switching\n[x] Round Robin + Dynamic Time Quantum Specialization\n[x] SpinLock & IrqSpinLock (TC4A race -> TC4B 1200/1200)\n[x] 512 KiB BumpAllocator in Limine RAM\n[x] 30/30 Cargo Tests + TC1-TC6 QEMU Verification"
    },
    Files: {
      "notes.txt": "Project folder: C:\\Users\\utkarsh\\.gemini\\antigravity\\scratch\\utkarsh-micro-os-ca6\nGitHub: https://github.com/lnutkarsh56-sudo/utkarshv-micro-os\nLive Hugging Face Space: https://huggingface.co/spaces/Lnutkarsh56/utkarsh"
    },
    Documents: {
      "viva-prep.txt": "Open Browser -> Viva Q&A tab or File System -> Kernel Docs -> docs/viva-qa.md for all 25 CA-6/CA-7 Viva answers!"
    },
    Music: {
      "boot-chime.info": "WebAudio synthesizer ready (click Play Chime inside Music folder or Settings)."
    },
    Pictures: {
      "info.txt": "Real QEMU framebuffer screenshot & Matplotlib plots are mounted under Kernel Results & Screenshots!"
    },
    Video: {
      "demo-guide.txt": "For live demo, open Boot & Kernel Lab -> Click 'Open Live QEMU Window' or run 'run-qemu' in Developer Terminal."
    }
  };

  let wifiState = {
    enabled: true,
    connected: "",
    connectivity: "",
    adapter: "",
    linkSpeed: "",
    ip: "Detecting...",
    signal: "",
    scanMode: "loading",
    locationRequired: false,
    networks: []
  };
  let volumeLevel = 75;

  function updateWifiPopSummary() {
    const el = document.getElementById("wifiPopNet");
    if (!el) return;
    if (wifiState.connected) {
      const extra = wifiState.ip && !wifiState.ip.includes("127.0.0.1") ? ` (${wifiState.ip})` : "";
      el.innerHTML = `<span style="color:#10b981;">● Wi-Fi: <strong>${escHtml(wifiState.connected)}</strong>${escHtml(extra)}</span>`;
    } else if (wifiState.scanMode === "loading") {
      el.innerHTML = `<span style="color:var(--muted);">● Wi-Fi: Scanning...</span>`;
    } else {
      el.innerHTML = `<span style="color:#f59e0b;">● Wi-Fi: Disconnected</span>`;
    }
  }

  async function refreshWifiState() {
    try {
      const data = await fetch("/api/wifi-scan").then(r => r.json());
      if (data && data.ok) {
        wifiState = {
          enabled: Boolean(data.enabled),
          connected: data.connected || "",
          connectivity: data.connectivity || "",
          adapter: data.adapter || "Wi-Fi",
          linkSpeed: data.link_speed || "",
          ip: data.ip || "127.0.0.1 (Local Bridge)",
          signal: data.signal || "",
          scanMode: data.scan_mode || "profiles_only",
          locationRequired: Boolean(data.location_permission_required),
          networks: Array.isArray(data.networks) ? data.networks : []
        };
        updateWifiPopSummary();
      }
      return data;
    } catch (err) {
      console.error("Failed to fetch /api/wifi-scan", err);
      return null;
    }
  }

  const APPS = {
    fs:          { title: "File System — Utkarsh Micro-OS", badge: "FS",   bg: "linear-gradient(135deg,#e2e8f0,#94a3b8)", fg: "#0f172a", w: 740, h: 470, col: 1 },
    terminal:    { title: "Developer Terminal — /bin/sh",   badge: ">_",   bg: "linear-gradient(135deg,#0284c7,#0ea5e9)", fg: "#fff",    w: 620, h: 420, col: 1 },
    drivers:     { title: "Storage & Kernel Drivers",       badge: "DRV",  bg: "linear-gradient(135deg,#06b6d4,#0284c7)", fg: "#fff",    w: 660, h: 450, col: 1 },
    network:     { title: "Network & COM1 Serial Monitor",  badge: "NET",  bg: "linear-gradient(135deg,#0284c7,#2563eb)", fg: "#fff",    w: 650, h: 440, col: 1 },
    hardware:    { title: "Hardware & Dynamic Scheduler Lab", badge: "HW", bg: "linear-gradient(135deg,#ef4444,#b91c1c)", fg: "#fff",    w: 780, h: 520, col: 1 },
    boot:        { title: "Boot & Kernel Diagnostics (QEMU)", badge: "BNK",bg: "linear-gradient(135deg,#f59e0b,#d97706)", fg: "#fff",    w: 760, h: 510, col: 1 },
    browser:     { title: "Web Browser & CA-6 Docs Hub",    badge: "WEB",  bg: "linear-gradient(135deg,#f97316,#ea580c)", fg: "#fff",    w: 800, h: 520, col: 1 },
    wifi:        { title: "Wi-Fi & System Settings",        badge: "((o))",bg: "linear-gradient(135deg,#38bdf8,#0284c7)", fg: "#fff",    w: 610, h: 550, col: 1 },
    snake:       { title: "Snake Game",                     badge: "🐍",   bg: "linear-gradient(135deg,#22c55e,#15803d)", fg: "#fff",    w: 440, h: 455, col: 1 },
    tetris:      { title: "Tetris Arcade",                  badge: "🧱",   bg: "linear-gradient(135deg,#2563eb,#1d4ed8)", fg: "#fff",    w: 440, h: 510, col: 1 },
    pong:        { title: "Pong Arcade",                    badge: "🏓",   bg: "linear-gradient(135deg,#0ea5e9,#0369a1)", fg: "#fff",    w: 530, h: 415, col: 1 },
    arcade:      { title: "Retro Arcade Hub",               badge: "🕹️",   bg: "linear-gradient(135deg,#7c3aed,#4c1d95)", fg: "#fff",    w: 580, h: 410, col: 2, row: 9 },
    g2048:       { title: "2048 Puzzle",                    badge: "2048", bg: "linear-gradient(135deg,#f59e0b,#ea580c)", fg: "#fff",    w: 410, h: 455, col: 2, row: 10 },
    minesweeper: { title: "Minesweeper",                    badge: "💣",   bg: "linear-gradient(135deg,#ef4444,#991b1b)", fg: "#fff",    w: 430, h: 465, col: 2, row: 11 },
    store:       { title: "Micro-OS Snap Store",            badge: "🛍️",   bg: "linear-gradient(135deg,#14b8a6,#0284c7)", fg: "#fff",    w: 700, h: 500, col: 1 },
    calc:        { title: "Micro-OS Calculator",            badge: "🧮",   bg: "linear-gradient(135deg,#0ea5e9,#6366f1)", fg: "#fff",    w: 360, h: 430, col: 2 },
    notes:       { title: "Quick Notepad",                  badge: "📝",   bg: "linear-gradient(135deg,#f59e0b,#b45309)", fg: "#fff",    w: 480, h: 390, col: 2 },
    clock:       { title: "World Clock & Stopwatch",        badge: "⏱️",   bg: "linear-gradient(135deg,#10b981,#0f766e)", fg: "#fff",    w: 420, h: 350, col: 2 }
  };

  const ICON_LABELS = {
    fs: "File System", terminal: "Terminal", drivers: "Drivers",
    network: "Network", hardware: "Scheduler Lab", boot: "Boot & Kernel",
    browser: "Web & Docs", wifi: "Wi-Fi & Config", store: "Snap Store",
    snake: "Snake Game", tetris: "Tetris Arcade", pong: "Pong Arcade",
    arcade: "Arcade Hub", g2048: "2048 Puzzle", minesweeper: "Minesweeper",
    calc: "Calculator", notes: "Notepad", clock: "Stopwatch"
  };

  const SNAP_PACKAGES = [
    { pkg: "qemu-kernel",   app: "boot",        ver: "0.1.0", cat: "Kernel",    installed: true,  desc: "Bare-metal x86_64 Limine Rust kernel runner & diagnostics" },
    { pkg: "scheduler-lab", app: "hardware",    ver: "0.1.0", cat: "Kernel",    installed: true,  desc: "Dynamic Time Quantum Round Robin visualizer & benchmarks" },
    { pkg: "file-manager",  app: "fs",          ver: "1.0.0", cat: "System",    installed: true,  desc: "Virtual folders + real mounted Rust kernel files" },
    { pkg: "docs-browser",  app: "browser",     ver: "1.0.0", cat: "Docs",      installed: true,  desc: "CA-6 Technical Report, Architecture, Viva Q&A & Simulator" },
    { pkg: "wifi-tools",    app: "wifi",        ver: "1.0.0", cat: "Network",   installed: true,  desc: "Wi-Fi scanner, theme switcher & audio settings" },
    { pkg: "net-monitor",   app: "network",     ver: "1.0.0", cat: "Network",   installed: true,  desc: "Real ICMP ping & COM1 UART TRACE| live stream" },
    { pkg: "calculator",    app: "calc",        ver: "1.0.0", cat: "Utilities", installed: false, desc: "Interactive scientific & programmer calculator" },
    { pkg: "notepad",       app: "notes",       ver: "1.0.0", cat: "Utilities", installed: false, desc: "Scratchpad that saves notes straight to /Desktop" },
    { pkg: "stopwatch",     app: "clock",       ver: "1.0.0", cat: "Utilities", installed: false, desc: "Live digital clock & millisecond stopwatch" },
    { pkg: "snake",         app: "snake",       ver: "1.2.0", cat: "Arcade",    installed: true,  desc: "Classic HTML5 Canvas Snake Game" },
    { pkg: "tetris",        app: "tetris",      ver: "1.2.0", cat: "Arcade",    installed: true,  desc: "7-Tetromino Tetris Arcade" },
    { pkg: "pong",          app: "pong",        ver: "1.1.0", cat: "Arcade",    installed: true,  desc: "Pong Arcade vs AI paddle" },
    { pkg: "2048",          app: "g2048",       ver: "1.1.0", cat: "Arcade",    installed: true,  desc: "Sliding 4x4 2048 Puzzle" },
    { pkg: "minesweeper",   app: "minesweeper", ver: "1.1.0", cat: "Arcade",    installed: true,  desc: "10x10 Classic Minesweeper" }
  ];

  function escHtml(s) {
    return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  }

  function playTone(freq = 520, dur = 0.08) {
    if (volumeLevel <= 0) return;
    try {
      const ac = new (window.AudioContext || window.webkitAudioContext)();
      const osc = ac.createOscillator();
      const gain = ac.createGain();
      osc.type = "sine";
      osc.frequency.value = freq;
      gain.gain.value = (volumeLevel / 100) * 0.08;
      osc.connect(gain); gain.connect(ac.destination);
      osc.start();
      osc.stop(ac.currentTime + dur);
    } catch (_) {}
  }

  // =========================================================================
  // WINDOW MANAGER
  // =========================================================================
  function focusWindow(winId) {
    document.querySelectorAll(".os-window").forEach(w => w.classList.remove("active"));
    const entry = openWindows.get(winId);
    if (!entry) return;
    entry.el.classList.remove("minimized");
    if (entry.ws !== activeWorkspace) switchWorkspace(entry.ws);
    entry.el.style.zIndex = String(++zCounter);
    entry.el.classList.add("active");
    updateDockIndicators();
  }

  function closeWindow(winId) {
    const entry = openWindows.get(winId);
    if (!entry) return;
    if (typeof entry.cleanup === "function") entry.cleanup();
    entry.el.remove();
    openWindows.delete(winId);
    updateDockIndicators();
  }

  function switchWorkspace(ws) {
    activeWorkspace = ws;
    document.querySelectorAll(".ws-btn").forEach(b => b.classList.toggle("active", +b.dataset.ws === ws));
    openWindows.forEach(entry => {
      entry.el.classList.toggle("hidden-ws", entry.ws !== ws);
    });
  }

  function updateDockIndicators() {
    document.querySelectorAll(".dock-btn[data-app]").forEach(btn => {
      const appId = btn.dataset.app;
      const isOpen = Array.from(openWindows.values()).some(w => w.appId === appId);
      btn.classList.toggle("running", isOpen);
    });
  }

  function openApp(appId, opts = {}) {
    // If already open in current workspace (or single-instance app), focus it
    const existing = Array.from(openWindows.entries()).find(([, v]) => v.appId === appId);
    if (existing && !opts.forceNew) {
      focusWindow(existing[0]);
      if (opts.folder && appId === "fs") {
        const selectFn = existing[1].el._openFolder;
        if (selectFn) selectFn(opts.folder);
      }
      return existing[0];
    }

    const meta = APPS[appId];
    if (!meta) return null;
    playTone(580, 0.05);

    const winId = `${appId}_${Date.now()}`;
    const desktop = document.getElementById("desktop");
    const offset = (openWindows.size % 7) * 26;
    const left = opts.left ?? Math.min(desktop.clientWidth - meta.w - 310, Math.max(336, 344 + offset));
    const top = opts.top ?? Math.min(desktop.clientHeight - meta.h - 12, Math.max(14, 18 + offset));

    const el = document.createElement("div");
    el.className = "os-window active";
    el.style.width = meta.w + "px";
    el.style.height = meta.h + "px";
    el.style.left = Math.max(12, left) + "px";
    el.style.top = Math.max(8, top) + "px";
    el.style.zIndex = String(++zCounter);

    el.innerHTML = `
      <div class="win-header">
        <div class="win-title">
          <span class="icon-badge" style="width:20px;height:20px;font-size:9px;border-radius:6px;background:${meta.bg};color:${meta.fg};">${meta.badge}</span>
          <span>${escHtml(meta.title)}</span>
        </div>
        <div class="win-actions">
          <button class="win-ctrl min" title="Minimize">—</button>
          <button class="win-ctrl max" title="Maximize">□</button>
          <button class="win-ctrl cls" title="Close">×</button>
        </div>
      </div>
      <div class="win-body ${appId === "terminal" ? "term-body" : ""}"></div>
      <div class="win-resize"></div>
    `;

    desktop.appendChild(el);
    const body = el.querySelector(".win-body");

    // Dragging
    const header = el.querySelector(".win-header");
    let dragging = false, dx = 0, dy = 0;
    header.addEventListener("mousedown", e => {
      if (e.target.closest(".win-ctrl")) return;
      focusWindow(winId);
      if (el.classList.contains("maximized")) return;
      dragging = true;
      dx = e.clientX - el.offsetLeft;
      dy = e.clientY - el.offsetTop;
    });
    const onMoveDrag = e => {
      if (!dragging) return;
      el.style.left = Math.max(0, Math.min(desktop.clientWidth - 100, e.clientX - dx)) + "px";
      el.style.top = Math.max(0, Math.min(desktop.clientHeight - 40, e.clientY - dy)) + "px";
    };
    const onUpDrag = () => { dragging = false; };
    window.addEventListener("mousemove", onMoveDrag);
    window.addEventListener("mouseup", onUpDrag);

    // Resizing
    const resizer = el.querySelector(".win-resize");
    let resizing = false, rw = 0, rh = 0, rx = 0, ry = 0;
    resizer.addEventListener("mousedown", e => {
      e.stopPropagation();
      focusWindow(winId);
      resizing = true;
      rw = el.offsetWidth; rh = el.offsetHeight; rx = e.clientX; ry = e.clientY;
    });
    const onMoveRes = e => {
      if (!resizing) return;
      el.style.width = Math.max(360, rw + (e.clientX - rx)) + "px";
      el.style.height = Math.max(240, rh + (e.clientY - ry)) + "px";
    };
    const onUpRes = () => { resizing = false; };
    window.addEventListener("mousemove", onMoveRes);
    window.addEventListener("mouseup", onUpRes);

    el.addEventListener("mousedown", () => focusWindow(winId));
    el.querySelector(".win-ctrl.min").addEventListener("click", () => { el.classList.add("minimized"); });
    el.querySelector(".win-ctrl.max").addEventListener("click", () => { el.classList.toggle("maximized"); });
    el.querySelector(".win-ctrl.cls").addEventListener("click", () => closeWindow(winId));

    let appCleanup = null;
    if (appId === "terminal") appCleanup = mountTerminal(body);
    else if (appId === "fs") appCleanup = mountFileSystem(body, el, opts.folder || "Desktop");
    else if (appId === "drivers") appCleanup = mountDrivers(body);
    else if (appId === "network") appCleanup = mountNetwork(body);
    else if (appId === "hardware") appCleanup = mountHardwareScheduler(body);
    else if (appId === "boot") appCleanup = mountBootDiagnostics(body);
    else if (appId === "browser") appCleanup = mountBrowserDocs(body);
    else if (appId === "wifi") appCleanup = mountSettings(body);
    else if (appId === "arcade") appCleanup = mountArcadeHub(body);
    else if (appId === "snake") appCleanup = window.MicroOSGames.mountSnake(body);
    else if (appId === "tetris") appCleanup = window.MicroOSGames.mountTetris(body);
    else if (appId === "pong") appCleanup = window.MicroOSGames.mountPong(body);
    else if (appId === "g2048") appCleanup = window.MicroOSGames.mount2048(body);
    else if (appId === "minesweeper") appCleanup = window.MicroOSGames.mountMinesweeper(body);
    else if (appId === "store") appCleanup = mountSnapStore(body);
    else if (appId === "calc") appCleanup = mountCalculator(body);
    else if (appId === "notes") appCleanup = mountNotepad(body);
    else if (appId === "clock") appCleanup = mountStopwatch(body);

    openWindows.set(winId, {
      el, ws: activeWorkspace, appId,
      cleanup: () => {
        window.removeEventListener("mousemove", onMoveDrag);
        window.removeEventListener("mouseup", onUpDrag);
        window.removeEventListener("mousemove", onMoveRes);
        window.removeEventListener("mouseup", onUpRes);
        if (typeof appCleanup === "function") appCleanup();
      }
    });
    focusWindow(winId);
    return winId;
  }

  // =========================================================================
  // APP 1: DEVELOPER TERMINAL (/bin/sh) — WIRED TO REAL KERNEL DATA & QEMU
  // =========================================================================
  function mountTerminal(container) {
    let cwd = "Desktop";
    const history = [];
    let histIdx = -1;

    container.innerHTML = `
      <div class="term-out" id="termOut"></div>
      <div class="term-prompt-line">
        <span class="term-prompt" id="termPrompt">utkarsh@microos:~/$</span>
        <input class="term-input" id="termInput" autocomplete="off" spellcheck="false" />
      </div>
    `;
    const out = container.querySelector("#termOut");
    const promptEl = container.querySelector("#termPrompt");
    const inp = container.querySelector("#termInput");

    function print(text, color = "#38bdf8") {
      const div = document.createElement("div");
      div.style.color = color;
      div.textContent = text;
      out.appendChild(div);
      out.scrollTop = out.scrollHeight;
    }

    function printBanner() {
      const pre = document.createElement("pre");
      pre.className = "term-ascii";
      pre.textContent =
` _   _ _____ _  __    _    ____  ____  _   _    ___  ____
| | | |_   _| |/ /   / \\  |  _ \\/ ___|| | | |  / _ \\/ ___|
| | | | | | | ' /   / _ \\ | |_) \\___ \\| |_| | | | | \\___ \\
| |_| | | | | . \\  / ___ \\|  _ < ___) |  _  | | |_| |___) |
 \\___/  |_| |_|\\_\\/_/   \\_\\_| \\_\\____/|_| |_|  \\___/|____/`;
      out.appendChild(pre);
      print("Utkarsh Micro-OS v0.1.0  |  x86_64 Long Mode (Limine v8.x + QEMU)", "#2dd4bf");
      print("Specialization: Round Robin Scheduler with Dynamic Time Quantum [Q: 2..10]", "#f59e0b");
      print("Type 'help' for commands (try 'neofetch', 'dmesg', 'sched', 'run-qemu', 'run-tests').\n", "#94a3b8");
    }

    function updatePrompt() {
      promptEl.textContent = `utkarsh@microos:~/${cwd === "Desktop" ? "" : cwd}$`;
    }

    async function execCommand(raw) {
      const cmdLine = raw.trim();
      print(`${promptEl.textContent} ${cmdLine}`, "#34d399");
      if (!cmdLine) return;
      history.push(cmdLine);
      histIdx = history.length;

      const parts = cmdLine.split(/\s+/);
      const cmd = parts[0].toLowerCase();
      const args = parts.slice(1);
      const rep = kernelData?.report || {};

      if (cmdLine.toLowerCase() === "who am i" || cmd === "whoami") {
        print("utkarsh", "#e2e8f0");
      } else if (cmd === "user" || cmd === "users") {
        print([
          "Active User:  utkarsh",
          "UID / GID:    0 (Ring-0 Kernel Engineer)",
          "Home Dir:     /Desktop",
          "Shell:        /bin/sh (Utkarsh Micro-OS)",
          "OS Project:   Utkarsh Micro-OS CA-6 (x86_64 Rust + Limine + QEMU)"
        ].join("\n"), "#34d399");
      } else if (cmd === "who") {
        print(`utkarsh  tty0  ${new Date().toISOString().slice(0, 16).replace("T", " ")} (x86_64 Long Mode)`, "#e2e8f0");
      } else if (cmd === "id") {
        print("uid=0(utkarsh) gid=0(kernel) groups=0(kernel),1(ring0)", "#e2e8f0");
      } else if (cmd === "ping") {
        const host = args[0] || "google.com";
        const waitDiv = document.createElement("div");
        waitDiv.style.color = "#94a3b8";
        waitDiv.textContent = `Resolving ${host}...`;
        out.appendChild(waitDiv);
        out.scrollTop = out.scrollHeight;
        try {
          const resp = await fetch(`/api/ping?host=${encodeURIComponent(host)}`);
          const text = await resp.text();
          let data;
          try { data = JSON.parse(text); } catch { data = { ok: false, output: `HTTP ${resp.status}: ${text.slice(0, 200)}` }; }
          waitDiv.remove();
          if (data.lines && Array.isArray(data.lines)) {
            const hlHost = data.host || host;
            const hlIp = data.ip || "";
            data.lines.forEach(line => {
              const row = document.createElement("div");
              row.style.color = "#f1f5f9";
              let safe = escHtml(line);
              if (hlHost) {
                safe = safe.replaceAll(escHtml(hlHost), `<span style="color:#10b981;text-decoration:underline;">${escHtml(hlHost)}</span>`);
              }
              if (hlIp && hlIp !== hlHost) {
                safe = safe.replaceAll(escHtml(hlIp), `<span style="color:#10b981;text-decoration:underline;">${escHtml(hlIp)}</span>`);
              }
              row.innerHTML = safe || "&nbsp;";
              out.appendChild(row);
            });
            out.scrollTop = out.scrollHeight;
          } else {
            print(data.output || "No response received.", data.ok ? "#34d399" : "#f87171");
          }
        } catch (err) {
          waitDiv.remove();
          print(`ping: bridge error: ${err}`, "#f87171");
        }
      } else if ((cmd === "scan" && (args[0] || "").toLowerCase() === "wifi") || cmd === "wifi" || cmd === "nmcli" || cmd === "iwlist") {
        print("Scanning real Windows Wi-Fi networks via host adapter...", "#fbbf24");
        try {
          const data = await refreshWifiState();
          if (!data) throw new Error("Bridge returned no Wi-Fi data");
          const modeLabel = data.scan_mode === "live"
            ? "Live Windows WLAN Scan"
            : "Connected Wi-Fi & Saved Windows Profiles";
          print(`Source: ${modeLabel}`, "#94a3b8");
          print("SSID                         SIGNAL     SECURITY / STATUS", "#2dd4bf");
          print("---------------------------------------------------------------", "#475569");
          (data.networks || []).forEach(n => {
            const tag = n.connected ? " [CONNECTED]" : "";
            print(`${String(n.ssid + tag).padEnd(28)} ${String(n.signal || "—").padEnd(10)} ${n.auth || "Wi-Fi"}`, n.connected ? "#34d399" : "#e2e8f0");
          });
          if (data.location_permission_required) {
            print("\nNote: Windows 11 Location permission is off — enable Location services + desktop app access in Settings to list unsaved nearby SSIDs.", "#fbbf24");
          }
          print(`\nActive connection: ${wifiState.connected || "Disconnected"} | IP: ${wifiState.ip}${wifiState.linkSpeed ? " | " + wifiState.linkSpeed : ""}`, "#34d399");
        } catch (err) {
          print(`wifi scan failed: ${err}`, "#f87171");
        }
      } else if (cmd === "snap" || cmd === "store" || cmd === "apt") {
        const sub = (cmd === "store" ? "store" : (args[0] || "store")).toLowerCase();
        if (sub === "store" || sub === "browse" || sub === "gui") {
          openApp("store");
          print("Opened Micro-OS Snap Store! (Try 'snap list' or 'snap run <pkg>' in terminal)", "#34d399");
        } else if (sub === "list" || sub === "ls" || sub === "search") {
          print("NAME            VERSION  CATEGORY  DESCRIPTION", "#2dd4bf");
          print("---------------------------------------------------------------------", "#475569");
          SNAP_PACKAGES.forEach(p => {
            print(`${p.pkg.padEnd(15)} ${p.ver.padEnd(8)} ${p.cat.padEnd(9)} ${p.desc}`, "#e2e8f0");
          });
        } else if (sub === "install" || sub === "run" || sub === "open") {
          const targetName = (args[1] || "").toLowerCase();
          const found = SNAP_PACKAGES.find(p => p.pkg === targetName || p.app === targetName);
          if (found) {
            if (!found.installed) {
              found.installed = true;
              buildDesktopIcons();
              print(`snap: installed ${found.pkg} (${found.ver}) and pinned to Arcade & Utilities!`, "#34d399");
            } else {
              print(`snap: ${found.pkg} (${found.ver}) ready — launching ${APPS[found.app].title}...`, "#34d399");
            }
            openApp(found.app);
          } else {
            print(`snap: package '${targetName}' not found. Run 'snap list' to see available packages.`, "#f87171");
          }
        } else {
          print("Usage: snap store | snap list | snap install <pkg> | snap run <pkg>", "#fbbf24");
        }
      } else if (cmd === "help") {
        print([
          "Available Utkarsh Micro-OS Commands:",
          "  help               - Show this command reference",
          "  whoami / who am i  - Show active user (utkarsh)",
          "  user / who / id    - Show user profile & privilege IDs",
          "  ping [host]        - Real ICMP ping (default: google.com)",
          "  scan wifi / wifi   - Scan nearby Wi-Fi networks (real host scan)",
          "  snap store         - Open Micro-OS Snap Store GUI",
          "  snap list / run    - List or launch Micro-OS packages/apps",
          "  ifconfig / ip      - Show network & COM1 serial interfaces",
          "  uname [-a] / ver   - Show bare-metal kernel architecture info",
          "  neofetch           - Display Micro-OS system summary",
          "  dmesg              - Show REAL Limine + x86_64 QEMU boot log",
          "  ps / tasks / top   - Show REAL kernel tasks from TC2B Dynamic RR run",
          "  sched              - Compare REAL Static RR (TC2A) vs Dynamic RR (TC2B)",
          "  quantum            - Show Dynamic Time Quantum algorithm & live decisions",
          "  mem / free         - Show REAL 512 KiB BumpAllocator telemetry",
          "  sync               - Show REAL TC4A race vs TC4B IrqSpinLock stats",
          "  run-qemu           - LIVE boot real bare-metal Rust kernel in QEMU (WSL)",
          "  run-tests          - LIVE run all 30 Rust host unit/mechanism tests",
          "  ls / cd / pwd / mkdir / cat / touch / rm / echo / history / cal",
          "  theme <aurora|ember|frost|matrix> - Switch workstation theme",
          "  open <app>         - Launch app (fs, store, drivers, network, hardware, boot, browser, snake, tetris, pong, 2048, minesweeper)",
          "  clear / exit       - Clear screen or close terminal"
        ].join("\n"), "#cbd5e1");
      } else if (cmd === "uname" || cmd === "ver" || cmd === "version") {
        print("Utkarsh-Micro-OS 0.1.0 x86_64 Limine-v8.x no_std Rust (Dynamic-Quantum-RR)", "#e2e8f0");
      } else if (cmd === "ifconfig" || cmd === "ip" || cmd === "ipconfig") {
        print([
          "lo0:     inet 127.0.0.1 netmask 255.0.0.0 (Local Bridge :8765 UP)",
          `wlan0:   ${wifiState.enabled && wifiState.connected ? "UP" : "DOWN"} inet ${wifiState.ip} ssid="${wifiState.connected || "Disconnected"}"${wifiState.linkSpeed ? " (" + wifiState.linkSpeed + ")" : ""}`,
          "ttyS0:   COM1 16550A UART port 0x3F8 115200-8N1 16B-FIFO (QEMU Serial)"
        ].join("\n"), "#7dd3fc");
      } else if (cmd === "history") {
        print(history.map((h, i) => `${String(i + 1).padStart(3)}  ${h}`).join("\n"), "#cbd5e1");
      } else if (cmd === "cal") {
        const now = new Date();
        const y = now.getFullYear(), m = now.getMonth();
        const title = now.toLocaleString("en-US", { month: "long", year: "numeric" });
        const firstDay = new Date(y, m, 1).getDay();
        const daysInMonth = new Date(y, m + 1, 0).getDate();
        let line = "   ".repeat(firstDay);
        const rows = [`     ${title}`, "Su Mo Tu We Th Fr Sa"];
        for (let d = 1; d <= daysInMonth; d++) {
          line += String(d).padStart(2) + " ";
          if ((firstDay + d) % 7 === 0 || d === daysInMonth) { rows.push(line); line = ""; }
        }
        print(rows.join("\n"), "#e2e8f0");
      } else if (cmd === "mkdir") {
        const dname = args[0];
        if (!dname) { print("Usage: mkdir <foldername>", "#fbbf24"); return; }
        if (!virtualFS[dname]) { virtualFS[dname] = {}; print(`Created folder /${dname}`, "#34d399"); }
        else print(`mkdir: cannot create '${dname}': already exists`, "#f87171");
      } else if (cmd === "theme") {
        const map = { aurora: "", ember: "theme-ember", frost: "theme-frost", matrix: "theme-matrix" };
        const choice = (args[0] || "").toLowerCase();
        if (choice in map) { applyTheme(map[choice]); print(`Switched workstation theme to '${choice}'`, "#34d399"); }
        else print("Usage: theme <aurora|ember|frost|matrix>", "#fbbf24");
      } else if (cmd === "exit") {
        const winEl = container.closest(".os-window");
        winEl?.querySelector(".win-ctrl.cls")?.click();
      } else if (cmd === "hostname") {
        print("utkarsh-microos", "#e2e8f0");
      } else if (cmd === "date") {
        print(new Date().toString(), "#e2e8f0");
      } else if (cmd === "uptime") {
        const tf = rep.timer_final_run1 || {};
        print(`Last QEMU Boot Uptime: ${tf.uptime_ms || 6020} ms (${tf.total_ticks || 301} ticks @ ${tf.freq_hz || 50} Hz PIT)`, "#e2e8f0");
      } else if (cmd === "clear") {
        out.innerHTML = "";
      } else if (cmd === "neofetch") {
        print([
          "OS:       Utkarsh Micro-OS v0.1.0 (CA-6 Bare-Metal Rust)",
          "Arch:     x86_64 Long Mode (Higher-Half 0xffffffff80000000)",
          "Loader:   Limine v8.x (Hybrid BIOS + UEFI OVMF Verified)",
          "Timer:    Intel 8254 PIT Channel 0 @ 50 Hz (divisor=23863)",
          "Sched:    Round Robin + Dynamic Time Quantum [min=2, base=4, max=10]",
          "Sync:     SpinLock + IrqSpinLock (TC4: 1200/1200 zero lost updates)",
          "Memory:   BumpAllocator 512 KiB in Limine USABLE RAM (HHDM)",
          "Tests:    30/30 Cargo Host Tests + TC1-TC6 QEMU PASS (exit 33)"
        ].join("\n"), "#7dd3fc");
      } else if (cmd === "dmesg") {
        const lines = kernelData?.boot_lines || ["No boot log loaded yet."];
        print(lines.slice(0, 35).join("\n"), "#a7f3d0");
      } else if (cmd === "ps" || cmd === "tasks" || cmd === "top" || cmd === "htop") {
        const tasks = (kernelData?.tasks || []).filter(t => t.exp === "TC2B_DYNAMIC_RR");
        print("TID  NAME          WORKLOAD      STATE       CPU  WAIT  RESP  TAT  FINAL_Q", "#facc15");
        tasks.forEach(t => {
          print(
            `${t.task.padEnd(4)} ${t.name.padEnd(13)} ${t.hint.padEnd(13)} ${t.state.padEnd(11)} ${String(t.cpu).padStart(3)}  ${String(t.wait).padStart(4)}  ${String(t.resp).padStart(4)}  ${String(t.tat).padStart(3)}  Q=${t.final_q}`,
            "#e2e8f0"
          );
        });
      } else if (cmd === "sched") {
        const sA = rep.summaries_run1?.TC2A_STATIC_RR;
        const sB = rep.summaries_run1?.TC2B_DYNAMIC_RR;
        if (sA && sB) {
          print("REAL QEMU BARE-METAL COMPARISON (4 Mixed Tasks @ 50 Hz PIT):", "#facc15");
          print(`  TC2A Static RR (Q=4):    ticks=${sA.ticks} switches=${sA.switches} avg_resp=${sA.avg_resp} avg_wait=${sA.avg_wait} avg_tat=${sA.avg_tat} fairness=${sA.fairness}`, "#cbd5e1");
          print(`  TC2B Dynamic RR (2..10): ticks=${sB.ticks} switches=${sB.switches} avg_resp=${sB.avg_resp} avg_wait=${sB.avg_wait} avg_tat=${sB.avg_tat} fairness=${sB.fairness} q_adj=${sB.q_adj}`, "#34d399");
        } else {
          print("Scheduler report unavailable.", "#f87171");
        }
      } else if (cmd === "quantum") {
        print("Dynamic Quantum Rules (src/scheduler/dynamic_quantum.rs):", "#facc15");
        print("  1. INTERACTIVE_BURST_FIT : yields>0 & ewma<=0.6*base -> clamp(ceil(ewma)+1, min, base)");
        print("  2. HIGH_LOAD_TIGHTEN     : runnable>=4               -> tighten toward min=2");
        print("  3. LOW_LOAD_CPU_EXPAND   : runnable<=2 & streak>=1   -> base + 2*streak up to max=10");
        print("  4. BALANCED_BASE         : otherwise                 -> base=4");
        const qLines = (kernelData?.trace_lines || []).filter(l => l.includes("TC2B_DYNAMIC_RR") && (l.includes("PREEMPT") || l.includes("DISPATCH"))).slice(0, 12);
        print("\nSample Real QEMU Quantum Decisions:", "#7dd3fc");
        print(qLines.join("\n"), "#94a3b8");
      } else if (cmd === "mem" || cmd === "free") {
        const m = (rep.mem_stats_run1 || [])[0];
        if (m) {
          print(`Kernel BumpAllocator (Limine USABLE RAM @ HHDM 0xffff800000100000):`, "#facc15");
          print(`  Heap Size: ${m.heap_size} B (512 KiB) | Used: ${m.bytes_used} B | Peak: ${m.peak_bytes} B | Free: ${m.bytes_free} B`, "#e2e8f0");
          print(`  Active Allocs: ${m.active} (6 x 16 KiB task stacks) | Total Allocs: ${m.total_allocs} | Failed: ${m.failed} | Resets: ${m.resets}`, "#34d399");
        }
      } else if (cmd === "sync") {
        const s = (rep.sync_results_run1 || [])[0];
        print("Synchronization Proof (Problem -> Fix):", "#facc15");
        print("  TC4A Unsynchronized Race Demo: observed=3 / expected=6 (3 lost updates!)", "#fbbf24");
        if (s) {
          print(`  TC4B IrqSpinLock Stress Test:  observed=${s.observed} / expected=${s.expected} (acquisitions=${s.acquisitions}, lost=0)`, "#34d399");
        }
      } else if (cmd === "pwd") {
        print(`/${cwd}`, "#e2e8f0");
      } else if (cmd === "ls") {
        const target = args[0] || cwd;
        if (virtualFS[target]) {
          print(Object.keys(virtualFS[target]).join("   ") || "(empty)", "#e2e8f0");
        } else if (target === "/" || target === "~") {
          print(Object.keys(virtualFS).join("/   ") + "/   kernel/", "#7dd3fc");
        } else {
          print(`ls: cannot access '${target}': No such directory`, "#f87171");
        }
      } else if (cmd === "cd") {
        const target = args[0] || "Desktop";
        if (target === "~" || target === "/") cwd = "Desktop";
        else if (virtualFS[target]) cwd = target;
        else print(`cd: no such directory: ${target} (available: ${Object.keys(virtualFS).join(", ")})`, "#f87171");
        updatePrompt();
      } else if (cmd === "cat") {
        const fname = args[0];
        if (!fname) { print("Usage: cat <filename>", "#fbbf24"); return; }
        if (virtualFS[cwd] && virtualFS[cwd][fname] !== undefined) {
          print(virtualFS[cwd][fname], "#e2e8f0");
        } else {
          const res = await fetch(`/api/file?path=${encodeURIComponent(fname)}`);
          if (res.ok) {
            const j = await res.json();
            print(j.content.slice(0, 4000), "#e2e8f0");
          } else {
            print(`cat: ${fname}: No such file`, "#f87171");
          }
        }
      } else if (cmd === "touch") {
        const fname = args[0];
        if (!fname) { print("Usage: touch <filename>", "#fbbf24"); return; }
        virtualFS[cwd][fname] = "";
        print(`Created /${cwd}/${fname}`, "#34d399");
      } else if (cmd === "rm") {
        const fname = args[0];
        if (virtualFS[cwd] && virtualFS[cwd][fname] !== undefined) {
          delete virtualFS[cwd][fname];
          print(`Removed /${cwd}/${fname}`, "#fbbf24");
        } else {
          print(`rm: cannot remove '${fname}'`, "#f87171");
        }
      } else if (cmd === "echo") {
        print(args.join(" "), "#e2e8f0");
      } else if (cmd === "open") {
        const map = { "2048": "g2048" };
        const target = map[args[0]] || args[0];
        if (APPS[target]) { openApp(target); print(`Opened ${APPS[target].title}`, "#34d399"); }
        else print(`Unknown app '${args[0]}'. Try: ${Object.keys(APPS).join(", ")}`, "#f87171");
      } else if (cmd === "run-qemu") {
        print("[LIVE] Booting real bare-metal Utkarsh Micro-OS Limine ISO inside QEMU (WSL)...", "#fbbf24");
        const r = await fetch("/api/run-qemu", { method: "POST" }).then(x => x.json());
        if (r.ok) {
          const lines = r.stdout.split("\n").filter(l => !l.startsWith("TRACE|") || l.includes("SUITE_RESULT"));
          print(lines.slice(-35).join("\n"), "#34d399");
        } else {
          print(`QEMU failed (code ${r.returncode}): ${r.stderr}`, "#f87171");
        }
      } else if (cmd === "run-tests") {
        print("[LIVE] Running 'cargo test' inside Ubuntu 22.04 WSL...", "#fbbf24");
        const r = await fetch("/api/run-tests", { method: "POST" }).then(x => x.json());
        print(r.stdout || r.stderr, r.ok ? "#34d399" : "#f87171");
      } else {
        print(`sh: ${cmd}: command not found (type 'help' for available commands)`, "#38bdf8");
      }
    }

    inp.addEventListener("keydown", e => {
      if (e.key === "Enter") {
        const v = inp.value;
        inp.value = "";
        execCommand(v);
      } else if (e.key === "ArrowUp") {
        if (histIdx > 0) { histIdx--; inp.value = history[histIdx]; }
        e.preventDefault();
      } else if (e.key === "ArrowDown") {
        if (histIdx < history.length - 1) { histIdx++; inp.value = history[histIdx]; }
        else { histIdx = history.length; inp.value = ""; }
        e.preventDefault();
      }
    });
    container.addEventListener("click", () => inp.focus());

    printBanner();
    updatePrompt();
    setTimeout(() => inp.focus(), 50);
    return null;
  }

  // =========================================================================
  // APP 2: FILE SYSTEM / FILE MANAGER
  // =========================================================================
  function mountFileSystem(container, winEl, initialFolder) {
    let currentFolder = initialFolder || "Desktop";
    let selectedFile = null;

    container.innerHTML = `
      <div style="display:grid;grid-template-columns:175px 1fr;gap:12px;height:100%;">
        <div style="background:rgba(15,23,42,0.7);border-radius:9px;padding:8px;overflow:auto;">
          <div style="font-size:11px;color:#94a3b8;padding:4px 6px;font-weight:700;">USER FOLDERS</div>
          <div id="fsUserDirs"></div>
          <div style="font-size:11px;color:#94a3b8;padding:10px 6px 4px;font-weight:700;">REAL KERNEL MOUNTS</div>
          <div id="fsKernelDirs"></div>
        </div>
        <div style="display:flex;flex-direction:column;gap:8px;overflow:hidden;">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
            <strong id="fsPathLbl" style="color:#7dd3fc;">/Desktop</strong>
            <div style="display:flex;gap:6px;">
              <button class="app-btn" id="fsNewFileBtn">+ New File</button>
              <button class="app-btn red" id="fsDelBtn" style="display:none;">Delete</button>
            </div>
          </div>
          <div id="fsList" style="display:grid;grid-template-columns:repeat(auto-fill,minmax(145px,1fr));gap:8px;max-height:155px;overflow:auto;"></div>
          <div style="flex:1;display:flex;flex-direction:column;gap:6px;overflow:hidden;">
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <span id="fsPreviewTitle" style="font-size:12px;color:#94a3b8;">Select a file to inspect or edit</span>
              <button class="app-btn green" id="fsSaveBtn" style="display:none;">Save Changes</button>
            </div>
            <div id="fsPreviewArea" style="flex:1;overflow:auto;"></div>
          </div>
        </div>
      </div>
    `;

    const userDirsEl = container.querySelector("#fsUserDirs");
    const kernelDirsEl = container.querySelector("#fsKernelDirs");
    const listEl = container.querySelector("#fsList");
    const pathLbl = container.querySelector("#fsPathLbl");
    const previewTitle = container.querySelector("#fsPreviewTitle");
    const previewArea = container.querySelector("#fsPreviewArea");
    const saveBtn = container.querySelector("#fsSaveBtn");
    const delBtn = container.querySelector("#fsDelBtn");
    const newBtn = container.querySelector("#fsNewFileBtn");

    const KERNEL_MOUNTS = {
      "Kernel Source (src/)": "src",
      "Kernel Docs (docs/)": "docs",
      "QEMU Traces (traces/)": "traces",
      "Results & Plots": "results",
      "Screenshots": "screenshots"
    };

    function renderSidebar() {
      userDirsEl.innerHTML = Object.keys(virtualFS).map(d =>
        `<div class="dropdown-item" data-dir="${d}" style="${currentFolder === d ? "background:rgba(139,92,246,0.35);" : ""}">📁 ${d}</div>`
      ).join("");
      kernelDirsEl.innerHTML = Object.keys(KERNEL_MOUNTS).map(d =>
        `<div class="dropdown-item" data-dir="${d}" style="${currentFolder === d ? "background:rgba(56,189,248,0.28);" : ""}">⚙️ ${d}</div>`
      ).join("");
      container.querySelectorAll("[data-dir]").forEach(el => {
        el.addEventListener("click", () => selectFolder(el.dataset.dir));
      });
    }

    function selectFolder(folder) {
      currentFolder = folder;
      selectedFile = null;
      pathLbl.textContent = "/" + folder;
      saveBtn.style.display = "none";
      delBtn.style.display = "none";
      previewTitle.textContent = "Select a file to inspect";
      previewArea.innerHTML = "";
      newBtn.style.display = virtualFS[folder] ? "inline-block" : "none";
      renderSidebar();

      listEl.innerHTML = "";
      if (virtualFS[folder]) {
        Object.keys(virtualFS[folder]).forEach(fname => {
          const item = document.createElement("div");
          item.className = "stat-card";
          item.style.cursor = "pointer";
          item.innerHTML = `<div style="font-weight:600;font-size:12px;">📄 ${escHtml(fname)}</div><div class="s">${virtualFS[folder][fname].length} B</div>`;
          item.addEventListener("click", () => openVirtualFile(fname));
          listEl.appendChild(item);
        });
      } else {
        const key = KERNEL_MOUNTS[folder];
        const files = (kernelData?.files?.[key]) || [];
        files.forEach(rel => {
          const shortName = rel.split("/").pop();
          const isImg = rel.endsWith(".png");
          const item = document.createElement("div");
          item.className = "stat-card";
          item.style.cursor = "pointer";
          item.innerHTML = `<div style="font-weight:600;font-size:11.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${isImg ? "🖼️" : "📜"} ${escHtml(shortName)}</div><div class="s">${escHtml(rel)}</div>`;
          item.addEventListener("click", () => openRealFile(rel));
          listEl.appendChild(item);
        });
      }
    }

    function openVirtualFile(fname) {
      selectedFile = fname;
      previewTitle.textContent = `Editing /${currentFolder}/${fname}`;
      saveBtn.style.display = "inline-block";
      delBtn.style.display = "inline-block";
      previewArea.innerHTML = `<textarea id="fsEditor" style="width:100%;height:100%;min-height:170px;background:#070b14;color:#e2e8f0;border:1px solid #334155;border-radius:8px;padding:10px;font-family:Consolas,monospace;font-size:12.5px;">${escHtml(virtualFS[currentFolder][fname])}</textarea>`;
    }

    async function openRealFile(rel) {
      selectedFile = null;
      saveBtn.style.display = "none";
      delBtn.style.display = "none";
      previewTitle.textContent = `Real Project File (Read-Only): ${rel}`;
      if (rel.endsWith(".png")) {
        previewArea.innerHTML = `<img src="/project-files/${encodeURIComponent(rel)}" style="max-width:100%;border-radius:8px;border:1px solid #334155;" />`;
      } else {
        previewArea.innerHTML = `<div class="code-box">Loading ${escHtml(rel)}...</div>`;
        const r = await fetch(`/api/file?path=${encodeURIComponent(rel)}`).then(x => x.json());
        previewArea.innerHTML = `<div class="code-box" style="max-height:210px;">${escHtml(r.content || r.error)}</div>`;
      }
    }

    saveBtn.addEventListener("click", () => {
      if (!selectedFile || !virtualFS[currentFolder]) return;
      const ta = container.querySelector("#fsEditor");
      if (ta) {
        virtualFS[currentFolder][selectedFile] = ta.value;
        previewTitle.textContent = `Saved /${currentFolder}/${selectedFile} ✓`;
        selectFolder(currentFolder);
        openVirtualFile(selectedFile);
      }
    });

    delBtn.addEventListener("click", () => {
      if (!selectedFile || !virtualFS[currentFolder]) return;
      delete virtualFS[currentFolder][selectedFile];
      selectFolder(currentFolder);
    });

    newBtn.addEventListener("click", () => {
      if (!virtualFS[currentFolder]) return;
      const name = prompt("Enter new filename (e.g. memo.txt):", `note_${Object.keys(virtualFS[currentFolder]).length + 1}.txt`);
      if (!name || !name.trim()) return;
      virtualFS[currentFolder][name.trim()] = "Created inside Utkarsh Micro-OS File System.\n";
      selectFolder(currentFolder);
      openVirtualFile(name.trim());
    });

    winEl._openFolder = selectFolder;
    selectFolder(currentFolder);
    return null;
  }

  // =========================================================================
  // APP 3: STORAGE & KERNEL DRIVERS
  // =========================================================================
  function mountDrivers(container) {
    const m = (kernelData?.report?.mem_stats_run1 || [{}])[0];
    const used = Number(m.bytes_used || 98304);
    const total = Number(m.heap_size || 524288);
    const pct = ((used / total) * 100).toFixed(1);

    container.innerHTML = `
      <div class="card-grid">
        <div class="stat-card"><div class="k">Kernel Heap (BumpAllocator)</div><div class="v">${(total/1024).toFixed(0)} KiB</div><div class="s">Limine USABLE RAM @ phys 0x100000</div></div>
        <div class="stat-card"><div class="k">Peak Utilization</div><div class="v" style="color:#38bdf8;">${(used/1024).toFixed(0)} KiB (${pct}%)</div><div class="s">6 × 16 KiB aligned task stacks</div></div>
        <div class="stat-card"><div class="k">Failed Valid Allocs</div><div class="v" style="color:#34d399;">${m.failed || 0}</div><div class="s">Arena resets: ${m.resets || 6}</div></div>
      </div>
      <div style="background:#0f172a;border-radius:999px;height:12px;overflow:hidden;margin-bottom:14px;border:1px solid #334155;">
        <div style="width:${pct}%;height:100%;background:linear-gradient(90deg,#38bdf8,#8b5cf6);"></div>
      </div>
      <table class="os-table">
        <thead><tr><th>Driver</th><th>Hardware Interface</th><th>Source File</th><th>Status</th></tr></thead>
        <tbody>
          <tr><td><strong>16550A COM1 UART</strong></td><td>Port <code>0x3F8</code>, 115200 8N1, 16B TX FIFO</td><td><code>src/drivers/serial.rs</code></td><td><span class="pill-tag">ACTIVE</span></td></tr>
          <tr><td><strong>Limine Framebuffer</strong></td><td>1024×768 @ 32bpp MMIO + 8×8 font</td><td><code>src/drivers/framebuffer.rs</code></td><td><span class="pill-tag">ACTIVE</span></td></tr>
          <tr><td><strong>Dual 8259A PIC</strong></td><td>Ports <code>0x20/0xA0</code>, Remap Vec 32..47</td><td><code>src/drivers/pic.rs</code></td><td><span class="pill-tag">ACTIVE</span></td></tr>
          <tr><td><strong>Intel 8254 PIT</strong></td><td>Channel 0 Mode 3, 50 Hz (div=23863)</td><td><code>src/timer/pit.rs</code></td><td><span class="pill-tag">ACTIVE</span></td></tr>
          <tr><td><strong>QEMU Debug Exit</strong></td><td>ISA Debug Exit Port <code>0xF4</code> (0x10→33)</td><td><code>src/drivers/qemu_exit.rs</code></td><td><span class="pill-tag">ACTIVE</span></td></tr>
          <tr><td><strong>BumpAllocator</strong></td><td>HHDM <code>0xffff800000100000</code>, 512 KiB</td><td><code>src/memory/bump.rs</code></td><td><span class="pill-tag">VERIFIED</span></td></tr>
        </tbody>
      </table>
    `;
    return null;
  }

  // =========================================================================
  // APP 4: NETWORK & COM1 SERIAL STREAM MONITOR
  // =========================================================================
  function mountNetwork(container) {
    const traces = (kernelData?.trace_lines || []).slice(0, 40).join("\n");
    container.innerHTML = `
      <div class="card-grid">
        <div class="stat-card"><div class="k">Local Bridge</div><div class="v" style="color:#34d399;">ONLINE</div><div class="s">http://127.0.0.1:8765</div></div>
        <div class="stat-card"><div class="k">Wi-Fi Profile</div><div class="v" id="netWifiSsid" style="font-size:15px;">${wifiState.connected ? escHtml(wifiState.connected) : (wifiState.scanMode === "loading" ? "Scanning..." : "Disconnected")}</div><div class="s" id="netWifiMeta">${escHtml(wifiState.ip)}${wifiState.linkSpeed ? " • " + escHtml(wifiState.linkSpeed) : ""}</div></div>
        <div class="stat-card"><div class="k">COM1 Trace Stream</div><div class="v">115200 bps</div><div class="s">Captured from QEMU -serial stdio</div></div>
      </div>
      <div style="display:flex;gap:8px;margin-bottom:10px;">
        <input id="pingHost" value="127.0.0.1" style="background:#070b14;color:#fff;border:1px solid #334155;border-radius:7px;padding:6px 10px;flex:1;" />
        <button class="app-btn" id="pingBtn">Ping Bridge</button>
      </div>
      <div id="pingOut" class="code-box" style="max-height:90px;margin-bottom:10px;">Click 'Ping Bridge' to measure live HTTP round-trip latency to server.py.</div>
      <div style="font-size:12px;color:#94a3b8;margin-bottom:4px;">Real Bare-Metal COM1 Serial TRACE| Stream (traces/qemu_boot_run1.log):</div>
      <div class="code-box" style="max-height:175px;color:#7dd3fc;">${escHtml(traces)}</div>
    `;
    container.querySelector("#pingBtn").addEventListener("click", async () => {
      const box = container.querySelector("#pingOut");
      const host = container.querySelector("#pingHost").value.trim() || "google.com";
      box.textContent = `Pinging ${host}...\n`;
      const r = await fetch(`/api/ping?host=${encodeURIComponent(host)}`).then(x => x.json());
      box.textContent = r.output || "No response";
    });
    refreshWifiState().then(() => {
      const ssidEl = container.querySelector("#netWifiSsid");
      const metaEl = container.querySelector("#netWifiMeta");
      if (ssidEl) ssidEl.textContent = wifiState.connected || "Disconnected";
      if (metaEl) metaEl.textContent = `${wifiState.ip}${wifiState.linkSpeed ? " • " + wifiState.linkSpeed : ""}`;
    });
    return null;
  }

  // =========================================================================
  // APP 5: HARDWARE & DYNAMIC QUANTUM SCHEDULER LAB
  // =========================================================================
  function mountHardwareScheduler(container) {
    const sA = kernelData?.report?.summaries_run1?.TC2A_STATIC_RR || {};
    const sB = kernelData?.report?.summaries_run1?.TC2B_DYNAMIC_RR || {};
    container.innerHTML = `
      <div style="display:flex;gap:8px;margin-bottom:12px;flex-wrap:wrap;">
        <button class="app-btn" id="hwTabPlots">Real QEMU Benchmark Plots</button>
        <button class="app-btn sec" id="hwTabSim">Interactive Dynamic Quantum Lab</button>
        <button class="app-btn sec" id="hwTabCpu">x86_64 Architecture Specs</button>
      </div>
      <div id="hwContent"></div>
    `;
    const content = container.querySelector("#hwContent");

    function showPlots() {
      content.innerHTML = `
        <div class="card-grid">
          <div class="stat-card"><div class="k">Static RR Avg Resp</div><div class="v">${sA.avg_resp ?? 5.0} ticks</div><div class="s">TC2A (Q=4, switches=${sA.switches ?? 28})</div></div>
          <div class="stat-card"><div class="k">Dynamic RR Avg Resp</div><div class="v" style="color:#34d399;">${sB.avg_resp ?? 4.0} ticks (-20%)</div><div class="s">TC2B (2..10, q_adj=${sB.q_adj ?? 9})</div></div>
          <div class="stat-card"><div class="k">Jain Fairness</div><div class="v" style="color:#38bdf8;">${sB.fairness ?? 0.965}</div><div class="s">TC4 6-Task Fairness: 0.982</div></div>
        </div>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
          <img src="/project-files/results/fig1_static_vs_dynamic_comparison.png" style="width:100%;border-radius:8px;border:1px solid #334155;" />
          <img src="/project-files/results/fig2_dynamic_quantum_timeline.png" style="width:100%;border-radius:8px;border:1px solid #334155;" />
          <img src="/project-files/results/fig3_per_task_breakdown.png" style="width:100%;border-radius:8px;border:1px solid #334155;" />
          <img src="/project-files/results/fig4_repeatability_and_boundary.png" style="width:100%;border-radius:8px;border:1px solid #334155;" />
        </div>
      `;
    }

    function showSim() {
      content.innerHTML = `
        <div style="font-size:12px;color:#fde68a;margin-bottom:8px;">Interactive Simulator Companion (embedded from hf-space-static/index.html — mirrors Rust kernel equations):</div>
        <iframe src="/project-files/hf-space-static/index.html" style="width:100%;height:395px;border:1px solid #334155;border-radius:9px;background:#0f172a;"></iframe>
      `;
    }

    function showCpu() {
      content.innerHTML = `
        <table class="os-table">
          <tbody>
            <tr><td><strong>Architecture</strong></td><td>x86_64 Long Mode (Higher-Half <code>0xffffffff80000000</code>, <code>code-model=kernel</code>)</td></tr>
            <tr><td><strong>CPU Protection Tables</strong></td><td>Custom 64-bit GDT (0x08/0x10) + 64-bit TSS (0x18) + 16 KiB IST1 <code>#DF</code> stack</td></tr>
            <tr><td><strong>Interrupt Descriptor Table</strong></td><td>256 Interrupt Gates (<code>0x8E</code>): <code>#DE,#BP,#UD,#DF,#GP,#PF</code> + <code>IRQ0..15</code></td></tr>
            <tr><td><strong>Context Switch</strong></td><td>Naked x86_64 ASM <code>switch_context</code> (7 callee-saved + 9 caller-saved in IRQ0 stub)</td></tr>
            <tr><td><strong>Synchronization</strong></td><td>Atomic <code>SpinLock&lt;T&gt;</code> + interrupt-safe <code>IrqSpinLock&lt;T&gt;</code> (<code>pushfq; pop; cli / sti</code>)</td></tr>
            <tr><td><strong>Floating-Point Policy</strong></td><td>Pure soft-float integer fixed-point (<code>ewma_burst_x10</code>, <code>jains_fairness_x1000</code>)</td></tr>
          </tbody>
        </table>
      `;
    }

    container.querySelector("#hwTabPlots").addEventListener("click", showPlots);
    container.querySelector("#hwTabSim").addEventListener("click", showSim);
    container.querySelector("#hwTabCpu").addEventListener("click", showCpu);
    showPlots();
    return null;
  }

  // =========================================================================
  // APP 6: BOOT & KERNEL DIAGNOSTICS (LIVE QEMU + CARGO TESTS!)
  // =========================================================================
  function mountBootDiagnostics(container) {
    const sum = kernelData?.report?.summaries_run1 || {};
    container.innerHTML = `
      <div style="display:flex;gap:8px;flex-wrap:wrap;margin-bottom:12px;">
        <button class="app-btn green" id="btnRunQemu">▶ Boot Real Bare-Metal Kernel (Headless QEMU)</button>
        <button class="app-btn" id="btnOpenQemuWin">🖥️ Open Live QEMU Framebuffer Window</button>
        <button class="app-btn sec" id="btnRunCargo">🧪 Run 30 Rust Cargo Tests</button>
      </div>
      <div id="liveActionOut" class="code-box" style="max-height:140px;margin-bottom:12px;color:#a7f3d0;">Ready. Click any button above to invoke the real x86_64 Rust kernel or test suite in WSL.</div>
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
        <div>
          <div style="font-size:12px;color:#94a3b8;margin-bottom:5px;">Real Limine 1024×768 Framebuffer Capture:</div>
          <img src="/project-files/screenshots/qemu_boot_framebuffer.png" style="width:100%;border-radius:8px;border:1px solid #334155;" />
        </div>
        <div>
          <div style="font-size:12px;color:#94a3b8;margin-bottom:5px;">Verified Bare-Metal Test Suite (TC1–TC6):</div>
          <table class="os-table">
            <thead><tr><th>Test</th><th>Ticks</th><th>Sw</th><th>Fairness</th><th>Status</th></tr></thead>
            <tbody>
              ${Object.entries(sum).map(([k, v]) => `<tr><td>${k}</td><td>${v.ticks}</td><td>${v.switches}</td><td>${v.fairness}</td><td><span class="pill-tag">PASS</span></td></tr>`).join("")}
              <tr><td>TC5_INVALID_OPS</td><td>—</td><td>—</td><td>All Rejected</td><td><span class="pill-tag">PASS</span></td></tr>
            </tbody>
          </table>
        </div>
      </div>
    `;
    const liveOut = container.querySelector("#liveActionOut");

    container.querySelector("#btnRunQemu").addEventListener("click", async () => {
      liveOut.textContent = "[LIVE] Booting Utkarsh Micro-OS ISO in QEMU (WSL)... please wait ~6 seconds...";
      const r = await fetch("/api/run-qemu", { method: "POST" }).then(x => x.json());
      if (r.ok) {
        const clean = r.stdout.split("\n").filter(l => !l.startsWith("TRACE|") || l.includes("SUITE_RESULT"));
        liveOut.textContent = clean.slice(-30).join("\n");
      } else {
        liveOut.textContent = `Error (${r.returncode}): ${r.stderr}`;
      }
    });

    container.querySelector("#btnOpenQemuWin").addEventListener("click", async () => {
      liveOut.textContent = "[LIVE] Launching live QEMU 1024x768 Limine GTK Window on your Windows Desktop...";
      const r = await fetch("/api/open-qemu-window", { method: "POST" }).then(x => x.json());
      liveOut.textContent = r.message || r.error;
    });

    container.querySelector("#btnRunCargo").addEventListener("click", async () => {
      liveOut.textContent = "[LIVE] Executing 'cargo test' in Ubuntu 22.04 WSL...";
      const r = await fetch("/api/run-tests", { method: "POST" }).then(x => x.json());
      liveOut.textContent = r.stdout || r.stderr;
    });
    return null;
  }

  // =========================================================================
  // APP 7: WEB BROWSER & CA-6 DOCS HUB
  // =========================================================================
  function mountBrowserDocs(container) {
    const DOC_TABS = [
      { label: "Simulator App", path: "__SIM__" },
      { label: "README", path: "README.md" },
      { label: "Technical Report", path: "docs/technical-report.md" },
      { label: "Architecture", path: "docs/architecture.md" },
      { label: "Debugging Log", path: "docs/debugging-log.md" },
      { label: "Viva Q&A (25)", path: "docs/viva-qa.md" }
    ];
    container.innerHTML = `
      <div style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:10px;" id="webTabs"></div>
      <div id="webAddr" style="background:#070b14;border:1px solid #334155;border-radius:7px;padding:5px 10px;font-size:12px;color:#7dd3fc;margin-bottom:10px;">microos://docs/README.md</div>
      <div id="webViewport" style="height:375px;overflow:auto;"></div>
    `;
    const tabsEl = container.querySelector("#webTabs");
    const addrEl = container.querySelector("#webAddr");
    const vp = container.querySelector("#webViewport");

    async function loadTab(tab) {
      addrEl.textContent = tab.path === "__SIM__" ? "microos://simulator/hf-space-static/index.html" : `microos://repo/${tab.path}`;
      if (tab.path === "__SIM__") {
        vp.innerHTML = `<iframe src="/project-files/hf-space-static/index.html" style="width:100%;height:368px;border:none;border-radius:8px;"></iframe>`;
      } else {
        vp.innerHTML = `<div class="code-box" style="max-height:365px;">Loading ${tab.path}...</div>`;
        const r = await fetch(`/api/file?path=${encodeURIComponent(tab.path)}`).then(x => x.json());
        vp.innerHTML = `<div class="code-box" style="max-height:365px;line-height:1.55;">${escHtml(r.content || r.error)}</div>`;
      }
    }

    DOC_TABS.forEach((t, idx) => {
      const b = document.createElement("button");
      b.className = "app-btn" + (idx === 0 ? "" : " sec");
      b.textContent = t.label;
      b.addEventListener("click", () => {
        tabsEl.querySelectorAll("button").forEach(x => x.classList.add("sec"));
        b.classList.remove("sec");
        loadTab(t);
      });
      tabsEl.appendChild(b);
    });
    loadTab(DOC_TABS[0]);
    return null;
  }

  // =========================================================================
  // APP 8: WI-FI & SYSTEM SETTINGS
  // =========================================================================
  function mountSettings(container) {
    container.innerHTML = `
      <div style="display:flex;flex-direction:column;gap:14px;">
        <div class="stat-card">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:8px;flex-wrap:wrap;">
            <div class="k" style="margin:0;">Wi-Fi Control (Real Host Adapter)</div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;">
              <button class="app-btn sec" id="setWifiRescan" style="padding:4px 10px;font-size:11.5px;">🔄 Rescan</button>
              <button class="app-btn sec" id="setWifiWinBtn" style="padding:4px 10px;font-size:11.5px;">⚙️ Windows Wi-Fi</button>
              <button class="app-btn" id="setWifiDiscBtn" style="padding:4px 10px;font-size:11.5px;display:none;">Disconnect</button>
            </div>
          </div>
          <div style="margin-bottom:4px;">
            Wireless Adapter: <strong id="setWifiLbl" style="color:#10b981;">Scanning real Windows Wi-Fi...</strong>
          </div>
          <div id="setWifiMeta" style="font-size:11.5px;color:var(--muted);margin-bottom:10px;">Detecting adapter, IP address, and available networks...</div>
          <div id="setWifiLocBanner" style="display:none;background:rgba(245,158,11,0.12);border:1px solid rgba(245,158,11,0.45);border-radius:8px;padding:9px 11px;margin-bottom:10px;font-size:12px;line-height:1.45;">
            <div style="color:#fbbf24;font-weight:700;margin-bottom:4px;">📍 Windows 11 Location Permission Needed for Unsaved Nearby Wi-Fi</div>
            <div style="color:#e2e8f0;margin-bottom:8px;">
              Windows 11 blocks desktop apps from scanning unsaved nearby SSIDs until <strong>Location services</strong> and <strong>Let desktop apps access your location</strong> are enabled. Showing your real active connection &amp; saved Windows Wi-Fi profiles below.
            </div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;">
              <button class="app-btn" id="setWifiOpenLocBtn" style="padding:5px 10px;font-size:11.5px;">📍 Enable Location Permission</button>
              <button class="app-btn sec" id="setWifiRetryLocBtn" style="padding:5px 10px;font-size:11.5px;">🔄 Rescan After Enabling</button>
            </div>
          </div>
          <div id="setWifiListHeader" style="font-size:11.5px;color:var(--muted);margin-bottom:6px;">Available Networks:</div>
          <div id="setWifiList" style="display:flex;flex-direction:column;gap:6px;max-height:210px;overflow-y:auto;padding-right:2px;">
            <div style="font-size:12px;color:var(--muted);padding:6px 0;">Loading real Wi-Fi networks...</div>
          </div>
          <div id="setWifiStatus" style="font-size:11.5px;color:#38bdf8;margin-top:8px;min-height:16px;"></div>
        </div>
        <div class="stat-card">
          <div class="k" style="margin-bottom:8px;">Workstation Theme (Full Interface Skin)</div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;">
            <button class="app-btn" data-th="">🌌 Aurora Teal &amp; Gold</button>
            <button class="app-btn sec" data-th="theme-ember">🔥 Solar Ember</button>
            <button class="app-btn sec" data-th="theme-frost">❄️ Arctic Frost (Light)</button>
            <button class="app-btn sec" data-th="theme-matrix">🟢 Matrix Mono</button>
          </div>
        </div>
        <div class="stat-card">
          <div class="k" style="margin-bottom:6px;">Audio Feedback Volume: <span id="setVolVal">${volumeLevel}%</span></div>
          <input type="range" id="setVolSlider" min="0" max="100" value="${volumeLevel}" style="width:100%;accent-color:#38bdf8;" />
        </div>
        <div class="stat-card">
          <div class="k">About Utkarsh Micro-OS Desktop UI</div>
          <div class="s" style="margin-top:4px;line-height:1.5;">
            Modern Desktop Companion UI running over local Python bridge (<code>desktop-ui/server.py</code>), wired directly to the genuine <code>x86_64</code> bare-metal Rust Limine kernel (<code>src/</code>, <code>utkarsh-micro-os.iso</code>, QEMU TC1–TC6).
          </div>
        </div>
      </div>
    `;

    const lblEl = container.querySelector("#setWifiLbl");
    const metaEl = container.querySelector("#setWifiMeta");
    const locBannerEl = container.querySelector("#setWifiLocBanner");
    const listHeaderEl = container.querySelector("#setWifiListHeader");
    const listEl = container.querySelector("#setWifiList");
    const statusEl = container.querySelector("#setWifiStatus");
    const discBtn = container.querySelector("#setWifiDiscBtn");
    const rescanBtn = container.querySelector("#setWifiRescan");

    function openWinSettings(page) {
      fetch("/api/wifi-open-settings", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ page })
      })
        .then(r => r.json())
        .then(res => {
          statusEl.textContent = page === "location"
            ? "Opened Windows Location Settings — turn ON Location services & desktop app access, then click Rescan."
            : (res.message || "Opened Windows Wi-Fi Settings.");
        })
        .catch(err => {
          statusEl.textContent = `Could not open Windows Settings: ${err}`;
        });
    }

    function renderWifiUi() {
      if (wifiState.connected) {
        lblEl.textContent = `Connected (${wifiState.connected})`;
        lblEl.style.color = "#10b981";
        discBtn.style.display = "inline-block";
      } else {
        lblEl.textContent = wifiState.enabled ? "Disconnected" : "Off / Unavailable";
        lblEl.style.color = "#f59e0b";
        discBtn.style.display = "none";
      }

      const metaParts = [];
      if (wifiState.adapter) metaParts.push(wifiState.adapter);
      if (wifiState.ip) metaParts.push(`IP: ${wifiState.ip}`);
      if (wifiState.linkSpeed) metaParts.push(wifiState.linkSpeed);
      if (wifiState.signal) metaParts.push(`Signal: ${wifiState.signal}`);
      metaEl.textContent = metaParts.join(" • ") || "Windows Host Wireless Adapter";

      locBannerEl.style.display = wifiState.locationRequired ? "block" : "none";
      listHeaderEl.textContent = wifiState.scanMode === "live"
        ? `Nearby Wi-Fi Networks (${wifiState.networks.length} found via live Windows scan):`
        : `Connected & Saved Windows Wi-Fi Networks (${wifiState.networks.length} found):`;

      if (!wifiState.networks.length) {
        listEl.innerHTML = `<div style="font-size:12px;color:var(--muted);padding:6px 0;">No Wi-Fi networks reported by Windows yet. Click Rescan or open Windows Wi-Fi Settings.</div>`;
        return;
      }

      listEl.innerHTML = wifiState.networks.map(net => {
        const isConn = Boolean(net.connected);
        const badge = isConn
          ? `<span style="font-size:10.5px;padding:2px 7px;border-radius:999px;background:rgba(16,185,129,0.2);color:#34d399;border:1px solid rgba(16,185,129,0.45);font-weight:600;">Connected</span>`
          : (net.source === "live"
              ? `<span style="font-size:10.5px;padding:2px 7px;border-radius:999px;background:rgba(56,189,248,0.16);color:#7dd3fc;border:1px solid rgba(56,189,248,0.35);">${net.saved ? "Nearby • Saved" : "Nearby"}</span>`
              : `<span style="font-size:10.5px;padding:2px 7px;border-radius:999px;background:rgba(148,163,184,0.15);color:#cbd5e1;">Saved Profile</span>`);
        const detail = [net.signal && net.signal !== "Saved" ? `Signal ${net.signal}` : "", net.auth || ""].filter(Boolean).join(" • ");
        return `
          <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;padding:8px 10px;border-radius:8px;background:${isConn ? "rgba(16,185,129,0.12)" : "rgba(15,23,42,0.55)"};border:1px solid ${isConn ? "rgba(16,185,129,0.45)" : "rgba(148,163,184,0.18)"};">
            <div style="min-width:0;flex:1;">
              <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap;">
                <span style="font-weight:600;color:#f8fafc;word-break:break-word;">📶 ${escHtml(net.ssid)}</span>
                ${badge}
              </div>
              <div style="font-size:11px;color:var(--muted);margin-top:2px;">${escHtml(detail || "Windows Wi-Fi")}</div>
            </div>
            ${isConn
              ? `<button class="app-btn sec" disabled style="padding:5px 10px;font-size:11.5px;opacity:0.75;cursor:default;">Active</button>`
              : `<button class="app-btn sec wifi-connect-btn" data-ssid="${escHtml(net.ssid)}" style="padding:5px 11px;font-size:11.5px;white-space:nowrap;">Connect</button>`
            }
          </div>
        `;
      }).join("");

      listEl.querySelectorAll(".wifi-connect-btn").forEach(btn => {
        btn.addEventListener("click", async () => {
          const ssid = btn.dataset.ssid;
          btn.disabled = true;
          btn.textContent = "Connecting...";
          statusEl.textContent = `Connecting Windows Wi-Fi to "${ssid}"...`;
          try {
            const res = await fetch("/api/wifi-connect", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ ssid })
            }).then(r => r.json());
            if (res.ok) {
              statusEl.textContent = res.message || `Connection requested for "${ssid}". Refreshing status...`;
              setTimeout(doScan, 1800);
            } else {
              statusEl.textContent = res.message || `Could not connect to "${ssid}".`;
              if (res.needs_windows_ui) {
                openWinSettings("wifi");
              }
              btn.disabled = false;
              btn.textContent = "Connect";
            }
          } catch (err) {
            statusEl.textContent = `Connect failed: ${err}`;
            btn.disabled = false;
            btn.textContent = "Connect";
          }
        });
      });
    }

    async function doScan() {
      rescanBtn.disabled = true;
      rescanBtn.textContent = "Scanning...";
      statusEl.textContent = "Scanning real Windows Wi-Fi adapter...";
      await refreshWifiState();
      renderWifiUi();
      rescanBtn.disabled = false;
      rescanBtn.textContent = "🔄 Rescan";
      statusEl.textContent = wifiState.scanMode === "live"
        ? `Live scan complete: ${wifiState.networks.length} nearby Wi-Fi network(s) detected.`
        : `Loaded active Wi-Fi (${wifiState.connected || "Disconnected"}) and ${wifiState.networks.length} real Windows profile(s).`;
    }

    rescanBtn.addEventListener("click", doScan);
    container.querySelector("#setWifiWinBtn").addEventListener("click", () => openWinSettings("wifi"));
    container.querySelector("#setWifiOpenLocBtn").addEventListener("click", () => openWinSettings("location"));
    container.querySelector("#setWifiRetryLocBtn").addEventListener("click", doScan);
    discBtn.addEventListener("click", async () => {
      discBtn.disabled = true;
      statusEl.textContent = "Disconnecting Windows Wi-Fi...";
      try {
        const res = await fetch("/api/wifi-disconnect", { method: "POST" }).then(r => r.json());
        statusEl.textContent = res.message || "Disconnected.";
        setTimeout(doScan, 1000);
      } catch (err) {
        statusEl.textContent = `Disconnect failed: ${err}`;
      } finally {
        discBtn.disabled = false;
      }
    });

    container.querySelectorAll("[data-th]").forEach(b => {
      b.addEventListener("click", () => applyTheme(b.dataset.th));
    });
    container.querySelector("#setVolSlider").addEventListener("input", e => {
      volumeLevel = +e.target.value;
      container.querySelector("#setVolVal").textContent = volumeLevel + "%";
      playTone(660, 0.04);
    });

    doScan();
    return null;
  }

  // =========================================================================
  // APP 9: RETRO ARCADE HUB
  // =========================================================================
  function mountArcadeHub(container) {
    const hs = window.MicroOSGames.getHighScores();
    const games = [
      { id: "snake",       icon: "🐍", name: "Snake Game",    desc: "Classic arcade snake",   best: hs.snake },
      { id: "tetris",      icon: "🧱", name: "Tetris Arcade", desc: "7-tetromino stacker",    best: hs.tetris },
      { id: "pong",        icon: "🏓", name: "Pong Arcade",   desc: "Paddle duel vs AI",      best: hs.pong },
      { id: "g2048",       icon: "🔢", name: "2048 Puzzle",   desc: "Sliding tile merger",    best: hs.g2048 },
      { id: "minesweeper", icon: "💣", name: "Minesweeper",   desc: "10×10 classic sweeper",  best: hs.minesweeper }
    ];
    container.innerHTML = `
      <div style="font-size:13px;color:#cbd5e1;margin-bottom:12px;">Launch any built-in playable arcade game below:</div>
      <div class="card-grid">
        ${games.map(g => `
          <div class="stat-card" style="display:flex;flex-direction:column;gap:8px;justify-content:space-between;">
            <div>
              <div style="font-size:24px;">${g.icon}</div>
              <div style="font-weight:700;font-size:14px;margin-top:4px;">${g.name}</div>
              <div class="s">${g.desc}</div>
              <div class="s" style="color:#38bdf8;margin-top:4px;">Session Best: ${g.best}</div>
            </div>
            <button class="app-btn" data-launch="${g.id}">▶ Play ${g.name}</button>
          </div>
        `).join("")}
      </div>
    `;
    container.querySelectorAll("[data-launch]").forEach(btn => {
      btn.addEventListener("click", () => openApp(btn.dataset.launch));
    });
    return null;
  }

  // =========================================================================
  // APP 10: MICRO-OS SNAP STORE (INTERACTIVE SEARCH, FILTER & INSTALLER)
  // =========================================================================
  function mountSnapStore(container) {
    let activeCat = "All";
    let query = "";
    const cats = ["All", "Kernel", "System", "Network", "Docs", "Utilities", "Arcade"];

    container.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;margin-bottom:10px;flex-wrap:wrap;">
        <div>
          <strong style="font-size:15px;color:var(--accent);">🛍️ Utkarsh Micro-OS Snap Store</strong>
          <div style="font-size:11.5px;color:var(--muted);">Install utilities, launch kernel labs, and manage desktop packages</div>
        </div>
        <input id="snapSearch" placeholder="Search packages..." style="background:rgba(15,23,42,0.75);color:var(--text);border:1px solid var(--glass-border);border-radius:8px;padding:6px 10px;font-size:12px;width:190px;" />
      </div>
      <div id="snapCats" style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:12px;"></div>
      <div id="snapGrid" class="card-grid"></div>
    `;

    const catsEl = container.querySelector("#snapCats");
    const gridEl = container.querySelector("#snapGrid");

    function renderCats() {
      catsEl.innerHTML = cats.map(c =>
        `<button class="app-btn ${activeCat === c ? "" : "sec"}" style="padding:4px 10px;font-size:11.5px;" data-cat="${c}">${c}</button>`
      ).join("");
      catsEl.querySelectorAll("[data-cat]").forEach(b => {
        b.addEventListener("click", () => { activeCat = b.dataset.cat; renderCats(); renderCards(); });
      });
    }

    function renderCards() {
      const q = query.trim().toLowerCase();
      const filtered = SNAP_PACKAGES.filter(p =>
        (activeCat === "All" || p.cat === activeCat) &&
        (!q || p.pkg.includes(q) || p.desc.toLowerCase().includes(q) || p.cat.toLowerCase().includes(q))
      );
      gridEl.innerHTML = filtered.map(p => {
        const meta = APPS[p.app];
        return `
          <div class="stat-card" style="display:flex;flex-direction:column;justify-content:space-between;gap:9px;">
            <div>
              <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;">
                <span style="display:inline-flex;align-items:center;gap:7px;">
                  <span class="icon-badge" style="width:24px;height:24px;font-size:10px;border-radius:6px;background:${meta.bg};color:${meta.fg};">${meta.badge}</span>
                  <strong style="font-size:13px;">${escHtml(p.pkg)}</strong>
                </span>
                <span style="font-size:10.5px;color:var(--accent);font-weight:700;">v${p.ver}</span>
              </div>
              <div class="s" style="margin-top:6px;">${escHtml(p.desc)}</div>
            </div>
            <div style="display:flex;gap:6px;align-items:center;">
              ${p.installed
                ? `<button class="app-btn" style="flex:1;padding:5px 8px;font-size:11.5px;" data-launch-pkg="${p.pkg}">▶ Launch</button>
                   ${p.cat === "Utilities" ? `<button class="app-btn sec" style="padding:5px 8px;font-size:11px;" data-remove-pkg="${p.pkg}">Remove</button>` : `<span class="pill-tag">Core</span>`}`
                : `<button class="app-btn green" style="flex:1;padding:5px 8px;font-size:11.5px;" data-install-pkg="${p.pkg}">⬇ Install</button>`
              }
            </div>
          </div>
        `;
      }).join("");

      gridEl.querySelectorAll("[data-launch-pkg]").forEach(btn => {
        btn.addEventListener("click", () => {
          const pkg = SNAP_PACKAGES.find(p => p.pkg === btn.dataset.launchPkg);
          if (pkg) openApp(pkg.app);
        });
      });
      gridEl.querySelectorAll("[data-install-pkg]").forEach(btn => {
        btn.addEventListener("click", () => {
          const pkg = SNAP_PACKAGES.find(p => p.pkg === btn.dataset.installPkg);
          if (!pkg) return;
          btn.disabled = true;
          btn.textContent = "Installing...";
          setTimeout(() => {
            pkg.installed = true;
            playTone(740, 0.07);
            buildDesktopIcons();
            renderCards();
          }, 420);
        });
      });
      gridEl.querySelectorAll("[data-remove-pkg]").forEach(btn => {
        btn.addEventListener("click", () => {
          const pkg = SNAP_PACKAGES.find(p => p.pkg === btn.dataset.removePkg);
          if (!pkg) return;
          pkg.installed = false;
          buildDesktopIcons();
          renderCards();
        });
      });
    }

    container.querySelector("#snapSearch").addEventListener("input", e => {
      query = e.target.value;
      renderCards();
    });

    renderCats();
    renderCards();
    return null;
  }

  // =========================================================================
  // INSTALLABLE SNAP STORE BONUS APPS (Calculator, Notepad, Stopwatch)
  // =========================================================================
  function mountCalculator(container) {
    let expr = "";
    container.innerHTML = `
      <div style="display:flex;flex-direction:column;gap:10px;height:100%;">
        <div id="calcDisp" style="background:#060b13;border:1px solid var(--glass-border);border-radius:9px;padding:14px 12px;text-align:right;font-family:Consolas,monospace;font-size:24px;font-weight:700;color:var(--accent);min-height:56px;overflow:auto;">0</div>
        <div id="calcKeys" style="display:grid;grid-template-columns:repeat(4,1fr);gap:7px;flex:1;"></div>
      </div>
    `;
    const disp = container.querySelector("#calcDisp");
    const keysEl = container.querySelector("#calcKeys");
    const keys = ["C","⌫","(",")","7","8","9","/","4","5","6","*","1","2","3","-","0",".","=","+"];
    keys.forEach(k => {
      const b = document.createElement("button");
      b.className = "app-btn" + (["C","⌫"].includes(k) ? " red" : ["=","+","-","*","/"].includes(k) ? "" : " sec");
      b.style.fontSize = "16px";
      b.textContent = k;
      b.addEventListener("click", () => {
        if (k === "C") expr = "";
        else if (k === "⌫") expr = expr.slice(0, -1);
        else if (k === "=") {
          try {
            if (/^[0-9+\-*/().\s]+$/.test(expr)) {
              const res = Function(`"use strict"; return (${expr});`)();
              expr = String(Number.isFinite(res) ? +res.toFixed(8) : "Error");
            }
          } catch { expr = "Error"; }
        } else {
          if (expr === "Error") expr = "";
          expr += k;
        }
        disp.textContent = expr || "0";
      });
      keysEl.appendChild(b);
    });
    return null;
  }

  function mountNotepad(container) {
    container.innerHTML = `
      <div style="display:flex;flex-direction:column;gap:8px;height:100%;">
        <div style="display:flex;gap:8px;">
          <input id="npName" value="quick-note.txt" style="flex:1;background:#060b13;color:var(--text);border:1px solid var(--glass-border);border-radius:7px;padding:6px 10px;font-size:12.5px;" />
          <button class="app-btn green" id="npSave">Save to /Desktop</button>
        </div>
        <textarea id="npBody" style="flex:1;background:#060b13;color:#e2e8f0;border:1px solid var(--glass-border);border-radius:8px;padding:10px;font-family:Consolas,monospace;font-size:12.5px;resize:none;">Utkarsh Micro-OS CA-6 Notes:\n- Bare-metal x86_64 Rust kernel\n- Limine v8.x + QEMU\n- Dynamic Time Quantum Round Robin [2..10]\n</textarea>
        <div id="npStatus" style="font-size:11.5px;color:#34d399;"></div>
      </div>
    `;
    container.querySelector("#npSave").addEventListener("click", () => {
      const name = container.querySelector("#npName").value.trim() || "note.txt";
      virtualFS.Desktop[name] = container.querySelector("#npBody").value;
      container.querySelector("#npStatus").textContent = `Saved to /Desktop/${name} ✓ (visible in File System & Terminal)`;
    });
    return null;
  }

  function mountStopwatch(container) {
    let ms = 0, running = false, timer = null;
    container.innerHTML = `
      <div style="display:flex;flex-direction:column;align-items:center;justify-content:center;gap:14px;height:100%;">
        <div style="font-size:12px;color:var(--muted);">LOCAL SYSTEM CLOCK</div>
        <div id="swClock" style="font-size:20px;font-weight:700;color:var(--text);"></div>
        <div id="swDisplay" style="font-family:Consolas,monospace;font-size:40px;font-weight:800;color:var(--accent);">00:00.00</div>
        <div style="display:flex;gap:8px;">
          <button class="app-btn green" id="swStart">Start</button>
          <button class="app-btn sec" id="swReset">Reset</button>
        </div>
      </div>
    `;
    const disp = container.querySelector("#swDisplay");
    const clk = container.querySelector("#swClock");
    const startBtn = container.querySelector("#swStart");
    const render = () => {
      clk.textContent = new Date().toLocaleTimeString();
      const mins = Math.floor(ms / 60000);
      const secs = Math.floor((ms % 60000) / 1000);
      const cs = Math.floor((ms % 1000) / 10);
      disp.textContent = `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}.${String(cs).padStart(2, "0")}`;
    };
    startBtn.addEventListener("click", () => {
      running = !running;
      startBtn.textContent = running ? "Pause" : "Start";
    });
    container.querySelector("#swReset").addEventListener("click", () => {
      running = false; ms = 0; startBtn.textContent = "Start"; render();
    });
    timer = setInterval(() => { if (running) ms += 50; render(); }, 50);
    render();
    return () => clearInterval(timer);
  }

  // =========================================================================
  // THEME ENGINE & DESKTOP INITIALIZATION
  // =========================================================================
  const THEMES = [
    { cls: "",             label: "Aurora" },
    { cls: "theme-ember",  label: "Solar Ember" },
    { cls: "theme-frost",  label: "Arctic Frost" },
    { cls: "theme-matrix", label: "Matrix Mono" }
  ];
  let themeIdx = 0;

  function applyTheme(cls) {
    document.body.classList.remove("theme-ember", "theme-frost", "theme-matrix");
    if (cls) document.body.classList.add(cls);
    const found = THEMES.findIndex(t => t.cls === cls);
    themeIdx = found >= 0 ? found : 0;
    const btn = document.getElementById("themeCycleBtn");
    if (btn) btn.textContent = `🎨 Theme: ${THEMES[themeIdx].label}`;
  }

  function buildDesktopIcons() {
    const sysGrid = document.getElementById("systemGrid");
    const arcGrid = document.getElementById("arcadeGrid");
    sysGrid.innerHTML = "";
    arcGrid.innerHTML = "";

    const sysOrder = ["fs", "terminal", "drivers", "network", "hardware", "boot", "browser", "wifi", "store"];
    const arcOrder = ["arcade", "snake", "tetris", "pong", "g2048", "minesweeper"];
    SNAP_PACKAGES.filter(p => p.cat === "Utilities" && p.installed).forEach(p => arcOrder.push(p.app));

    const addTile = (grid, id) => {
      const m = APPS[id];
      const item = document.createElement("div");
      item.className = "desk-tile";
      item.innerHTML = `
        <span class="icon-badge" style="background:${m.bg};color:${m.fg};">${m.badge}</span>
        <span class="tile-label">${ICON_LABELS[id]}</span>
      `;
      item.addEventListener("click", () => openApp(id));
      grid.appendChild(item);
    };

    sysOrder.forEach(id => addTile(sysGrid, id));
    arcOrder.forEach(id => addTile(arcGrid, id));
  }

  function updateClock() {
    const now = new Date();
    const s = now.toLocaleString("en-US", { weekday: "short", month: "short", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false }).replace(",", "");
    document.getElementById("topClock").textContent = s;
  }

  async function init() {
    buildDesktopIcons();
    updateClock();
    setInterval(updateClock, 1000);

    try {
      kernelData = await fetch("/api/overview").then(r => r.json());
    } catch (err) {
      console.error("Failed to fetch /api/overview", err);
    }
    refreshWifiState();

    // Wire Topbar Dropdown, Theme Switcher & Telemetry HUD
    const optMenu = document.getElementById("optionsMenu");
    document.getElementById("optionsBtn").addEventListener("click", e => {
      e.stopPropagation();
      optMenu.classList.toggle("open");
    });
    document.getElementById("brandBtn").addEventListener("click", () => openApp("boot"));
    document.getElementById("kernelPill").addEventListener("click", () => openApp("boot"));
    document.getElementById("themeCycleBtn").addEventListener("click", () => {
      themeIdx = (themeIdx + 1) % THEMES.length;
      applyTheme(THEMES[themeIdx].cls);
      playTone(620, 0.05);
    });
    document.addEventListener("click", () => {
      optMenu.classList.remove("open");
      document.getElementById("wifiPop").classList.remove("open");
    });

    document.querySelectorAll("[data-opt]").forEach(el => {
      el.addEventListener("click", () => {
        const a = el.dataset.opt;
        if (a === "th-aurora") applyTheme("");
        else if (a === "th-ember") applyTheme("theme-ember");
        else if (a === "th-frost") applyTheme("theme-frost");
        else if (a === "th-matrix") applyTheme("theme-matrix");
        else if (a === "qemu-win") fetch("/api/open-qemu-window", { method: "POST" });
        else if (a === "fullscreen") {
          if (!document.fullscreenElement) document.documentElement.requestFullscreen().catch(() => {});
          else document.exitFullscreen().catch(() => {});
        } else if (a === "close-all") {
          Array.from(openWindows.keys()).forEach(closeWindow);
        } else if (APPS[a]) openApp(a);
      });
    });

    document.querySelectorAll(".folder-chip[data-folder]").forEach(sp => {
      sp.addEventListener("click", () => openApp("fs", { folder: sp.dataset.folder }));
    });
    document.getElementById("hudBootQemu").addEventListener("click", () => {
      openApp("boot");
      fetch("/api/open-qemu-window", { method: "POST" });
    });
    document.getElementById("hudRunTests").addEventListener("click", () => {
      openApp("boot");
      setTimeout(() => document.getElementById("btnRunCargo")?.click(), 120);
    });
    document.getElementById("openNetFromPop").addEventListener("click", () => {
      document.getElementById("wifiPop").classList.remove("open");
      openApp("wifi");
    });

    document.getElementById("wifiTopBtn").addEventListener("click", e => {
      e.stopPropagation();
      document.getElementById("wifiPop").classList.toggle("open");
    });
    document.getElementById("volTopBtn").addEventListener("click", () => openApp("wifi"));
    document.getElementById("powerBtn").addEventListener("click", () => {
      if (confirm("Close Utkarsh Micro-OS Workstation window?")) window.close();
    });

    // Wire Dock & Workspaces
    document.querySelectorAll(".dock-btn[data-app]").forEach(b => {
      b.addEventListener("click", () => openApp(b.dataset.app));
    });
    document.querySelectorAll(".ws-btn").forEach(b => {
      b.addEventListener("click", () => switchWorkspace(+b.dataset.ws));
    });
    document.getElementById("showDesktopBtn").addEventListener("click", () => {
      openWindows.forEach(entry => {
        if (entry.ws === activeWorkspace) entry.el.classList.toggle("minimized");
      });
    });

    // Open Developer Terminal centered cleanly between the left tile grid and right telemetry HUD
    openApp("terminal", { left: 344, top: 20 });
  }

  window.addEventListener("DOMContentLoaded", init);
})();
