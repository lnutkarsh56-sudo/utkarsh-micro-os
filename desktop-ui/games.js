/* Utkarsh Micro-OS — Playable Arcade Games Suite (Snake, Tetris, Pong, 2048, Minesweeper) */

window.MicroOSGames = (function () {
  const highScores = {
    snake: 0,
    tetris: 0,
    pong: 0,
    g2048: 0,
    minesweeper: "—"
  };

  function getHighScores() { return highScores; }

  // =========================================================================
  // 1. SNAKE GAME
  // =========================================================================
  function mountSnake(container) {
    container.innerHTML = `
      <div class="game-wrap">
        <div class="game-hud">
          <span>Score: <strong id="snkScore">0</strong> | Best: <strong id="snkBest">${highScores.snake}</strong></span>
          <span style="color:#94a3b8;">Arrows / WASD</span>
          <button class="app-btn" id="snkRestart">Restart</button>
        </div>
        <canvas class="game-canvas" id="snkCanvas" width="380" height="340"></canvas>
      </div>
    `;
    const canvas = container.querySelector("#snkCanvas");
    const ctx = canvas.getContext("2d");
    const scoreEl = container.querySelector("#snkScore");
    const bestEl = container.querySelector("#snkBest");
    const cell = 20, cols = 19, rows = 17;
    let snake, dir, nextDir, food, score, alive;

    function placeFood() {
      while (true) {
        const fx = Math.floor(Math.random() * cols);
        const fy = Math.floor(Math.random() * rows);
        if (!snake.some(s => s.x === fx && s.y === fy)) return { x: fx, y: fy };
      }
    }

    function reset() {
      snake = [{ x: 9, y: 8 }, { x: 8, y: 8 }, { x: 7, y: 8 }];
      dir = { x: 1, y: 0 };
      nextDir = { x: 1, y: 0 };
      score = 0;
      alive = true;
      food = placeFood();
      scoreEl.textContent = "0";
    }

    function draw() {
      ctx.fillStyle = "#060919";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      // Grid
      ctx.strokeStyle = "rgba(148,163,184,0.08)";
      for (let x = 0; x <= cols; x++) {
        ctx.beginPath(); ctx.moveTo(x * cell, 0); ctx.lineTo(x * cell, canvas.height); ctx.stroke();
      }
      for (let y = 0; y <= rows; y++) {
        ctx.beginPath(); ctx.moveTo(0, y * cell); ctx.lineTo(canvas.width, y * cell); ctx.stroke();
      }
      // Food
      ctx.fillStyle = "#f43f5e";
      ctx.beginPath();
      ctx.arc(food.x * cell + cell / 2, food.y * cell + cell / 2, 7, 0, Math.PI * 2);
      ctx.fill();
      // Snake
      snake.forEach((s, i) => {
        ctx.fillStyle = i === 0 ? "#34d399" : "#10b981";
        ctx.fillRect(s.x * cell + 2, s.y * cell + 2, cell - 4, cell - 4);
      });
      if (!alive) {
        ctx.fillStyle = "rgba(0,0,0,0.65)";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.fillStyle = "#f8fafc";
        ctx.font = "bold 22px sans-serif";
        ctx.textAlign = "center";
        ctx.fillText("GAME OVER — Click Restart", canvas.width / 2, canvas.height / 2);
      }
    }

    function step() {
      if (!alive) { draw(); return; }
      dir = nextDir;
      const head = { x: snake[0].x + dir.x, y: snake[0].y + dir.y };
      if (head.x < 0 || head.x >= cols || head.y < 0 || head.y >= rows || snake.some(s => s.x === head.x && s.y === head.y)) {
        alive = false;
        draw();
        return;
      }
      snake.unshift(head);
      if (head.x === food.x && head.y === food.y) {
        score += 10;
        scoreEl.textContent = String(score);
        if (score > highScores.snake) {
          highScores.snake = score;
          bestEl.textContent = String(score);
        }
        food = placeFood();
      } else {
        snake.pop();
      }
      draw();
    }

    function onKey(e) {
      if (!container.closest(".os-window")?.classList.contains("active")) return;
      const k = e.key;
      if ((k === "ArrowUp" || k === "w" || k === "W") && dir.y === 0) { nextDir = { x: 0, y: -1 }; e.preventDefault(); }
      else if ((k === "ArrowDown" || k === "s" || k === "S") && dir.y === 0) { nextDir = { x: 0, y: 1 }; e.preventDefault(); }
      else if ((k === "ArrowLeft" || k === "a" || k === "A") && dir.x === 0) { nextDir = { x: -1, y: 0 }; e.preventDefault(); }
      else if ((k === "ArrowRight" || k === "d" || k === "D") && dir.x === 0) { nextDir = { x: 1, y: 0 }; e.preventDefault(); }
    }

    container.querySelector("#snkRestart").addEventListener("click", () => { reset(); draw(); });
    window.addEventListener("keydown", onKey);
    reset(); draw();
    const timer = setInterval(step, 125);
    return () => { clearInterval(timer); window.removeEventListener("keydown", onKey); };
  }

  // =========================================================================
  // 2. TETRIS ARCADE
  // =========================================================================
  function mountTetris(container) {
    container.innerHTML = `
      <div class="game-wrap">
        <div class="game-hud">
          <span>Score: <strong id="tetScore">0</strong> | Lines: <strong id="tetLines">0</strong></span>
          <span style="color:#94a3b8;">←/→ Move · ↑ Rotate · ↓ Soft · Space Drop</span>
          <button class="app-btn" id="tetRestart">Restart</button>
        </div>
        <canvas class="game-canvas" id="tetCanvas" width="240" height="400"></canvas>
      </div>
    `;
    const canvas = container.querySelector("#tetCanvas");
    const ctx = canvas.getContext("2d");
    const scoreEl = container.querySelector("#tetScore");
    const linesEl = container.querySelector("#tetLines");
    const COLS = 10, ROWS = 20, CELL = 24;
    const SHAPES = [
      { m: [[1,1,1,1]], c: "#38bdf8" },
      { m: [[1,1],[1,1]], c: "#facc15" },
      { m: [[0,1,0],[1,1,1]], c: "#a855f7" },
      { m: [[1,0,0],[1,1,1]], c: "#3b82f6" },
      { m: [[0,0,1],[1,1,1]], c: "#f97316" },
      { m: [[0,1,1],[1,1,0]], c: "#10b981" },
      { m: [[1,1,0],[0,1,1]], c: "#ef4444" }
    ];

    let board, piece, score, lines, over;

    function newPiece() {
      const s = SHAPES[Math.floor(Math.random() * SHAPES.length)];
      return { m: s.m.map(r => [...r]), c: s.c, x: 3, y: 0 };
    }

    function collides(p, dx, dy, mat) {
      const m = mat || p.m;
      for (let r = 0; r < m.length; r++) {
        for (let c = 0; c < m[r].length; c++) {
          if (!m[r][c]) continue;
          const nx = p.x + c + dx, ny = p.y + r + dy;
          if (nx < 0 || nx >= COLS || ny >= ROWS) return true;
          if (ny >= 0 && board[ny][nx]) return true;
        }
      }
      return false;
    }

    function merge() {
      piece.m.forEach((row, r) => row.forEach((v, c) => {
        if (v && piece.y + r >= 0) board[piece.y + r][piece.x + c] = piece.c;
      }));
      let cleared = 0;
      for (let r = ROWS - 1; r >= 0; r--) {
        if (board[r].every(Boolean)) {
          board.splice(r, 1);
          board.unshift(Array(COLS).fill(null));
          cleared++; r++;
        }
      }
      if (cleared > 0) {
        lines += cleared;
        score += cleared * cleared * 100;
        linesEl.textContent = String(lines);
        scoreEl.textContent = String(score);
        if (score > highScores.tetris) highScores.tetris = score;
      }
      piece = newPiece();
      if (collides(piece, 0, 0)) over = true;
    }

    function rotateMat(m) {
      return m[0].map((_, i) => m.map(row => row[i]).reverse());
    }

    function reset() {
      board = Array.from({ length: ROWS }, () => Array(COLS).fill(null));
      score = 0; lines = 0; over = false;
      scoreEl.textContent = "0"; linesEl.textContent = "0";
      piece = newPiece();
    }

    function draw() {
      ctx.fillStyle = "#060919";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      for (let r = 0; r < ROWS; r++) {
        for (let c = 0; c < COLS; c++) {
          if (board[r][c]) {
            ctx.fillStyle = board[r][c];
            ctx.fillRect(c * CELL + 1, r * CELL + 1, CELL - 2, CELL - 2);
          } else {
            ctx.strokeStyle = "rgba(148,163,184,0.08)";
            ctx.strokeRect(c * CELL, r * CELL, CELL, CELL);
          }
        }
      }
      if (piece) {
        ctx.fillStyle = piece.c;
        piece.m.forEach((row, r) => row.forEach((v, c) => {
          if (v) ctx.fillRect((piece.x + c) * CELL + 1, (piece.y + r) * CELL + 1, CELL - 2, CELL - 2);
        }));
      }
      if (over) {
        ctx.fillStyle = "rgba(0,0,0,0.7)";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.fillStyle = "#fff";
        ctx.font = "bold 20px sans-serif";
        ctx.textAlign = "center";
        ctx.fillText("GAME OVER", canvas.width / 2, canvas.height / 2);
      }
    }

    function tick() {
      if (over) { draw(); return; }
      if (!collides(piece, 0, 1)) piece.y++;
      else merge();
      draw();
    }

    function onKey(e) {
      if (!container.closest(".os-window")?.classList.contains("active") || over) return;
      if (e.key === "ArrowLeft" && !collides(piece, -1, 0)) { piece.x--; e.preventDefault(); }
      else if (e.key === "ArrowRight" && !collides(piece, 1, 0)) { piece.x++; e.preventDefault(); }
      else if (e.key === "ArrowDown" && !collides(piece, 0, 1)) { piece.y++; e.preventDefault(); }
      else if (e.key === "ArrowUp") {
        const rot = rotateMat(piece.m);
        if (!collides(piece, 0, 0, rot)) piece.m = rot;
        e.preventDefault();
      } else if (e.key === " ") {
        while (!collides(piece, 0, 1)) piece.y++;
        merge();
        e.preventDefault();
      }
      draw();
    }

    container.querySelector("#tetRestart").addEventListener("click", () => { reset(); draw(); });
    window.addEventListener("keydown", onKey);
    reset(); draw();
    const timer = setInterval(tick, 450);
    return () => { clearInterval(timer); window.removeEventListener("keydown", onKey); };
  }

  // =========================================================================
  // 3. PONG ARCADE
  // =========================================================================
  function mountPong(container) {
    container.innerHTML = `
      <div class="game-wrap">
        <div class="game-hud">
          <span>You: <strong id="pongP">0</strong> — AI: <strong id="pongAI">0</strong></span>
          <span style="color:#94a3b8;">Move mouse or ↑ / ↓</span>
          <button class="app-btn" id="pongRestart">Reset</button>
        </div>
        <canvas class="game-canvas" id="pongCanvas" width="480" height="300"></canvas>
      </div>
    `;
    const canvas = container.querySelector("#pongCanvas");
    const ctx = canvas.getContext("2d");
    const pEl = container.querySelector("#pongP");
    const aiEl = container.querySelector("#pongAI");
    let py = 115, aiy = 115, pScore = 0, aiScore = 0;
    let bx = 240, by = 150, vx = 3.8, vy = 2.6;
    const keys = { up: false, down: false };
    let rafId = null;

    function resetBall(dir) {
      bx = 240; by = 150;
      vx = 3.8 * dir;
      vy = (Math.random() * 4 - 2) || 2.2;
    }

    function loop() {
      if (keys.up) py = Math.max(0, py - 5);
      if (keys.down) py = Math.min(230, py + 5);

      // AI follows ball smoothly
      const aiCenter = aiy + 35;
      if (aiCenter < by - 8) aiy = Math.min(230, aiy + 3.2);
      else if (aiCenter > by + 8) aiy = Math.max(0, aiy - 3.2);

      bx += vx; by += vy;
      if (by <= 7 || by >= 293) vy = -vy;

      // Player paddle collision
      if (bx <= 24 && by >= py && by <= py + 70 && vx < 0) {
        vx = -vx * 1.04;
        vy += ((by - (py + 35)) / 35) * 2.2;
      }
      // AI paddle collision
      if (bx >= 456 && by >= aiy && by <= aiy + 70 && vx > 0) {
        vx = -vx * 1.04;
      }
      if (bx < 0) { aiScore++; aiEl.textContent = String(aiScore); resetBall(1); }
      if (bx > 480) {
        pScore++; pEl.textContent = String(pScore);
        if (pScore > highScores.pong) highScores.pong = pScore;
        resetBall(-1);
      }

      ctx.fillStyle = "#060919";
      ctx.fillRect(0, 0, 480, 300);
      ctx.setLineDash([6, 6]);
      ctx.strokeStyle = "rgba(148,163,184,0.3)";
      ctx.beginPath(); ctx.moveTo(240, 0); ctx.lineTo(240, 300); ctx.stroke();
      ctx.setLineDash([]);

      ctx.fillStyle = "#38bdf8"; ctx.fillRect(10, py, 10, 70);
      ctx.fillStyle = "#ec4899"; ctx.fillRect(460, aiy, 10, 70);
      ctx.fillStyle = "#fff";
      ctx.beginPath(); ctx.arc(bx, by, 7, 0, Math.PI * 2); ctx.fill();

      rafId = requestAnimationFrame(loop);
    }

    function onMove(e) {
      const rect = canvas.getBoundingClientRect();
      py = Math.max(0, Math.min(230, e.clientY - rect.top - 35));
    }
    function onDown(e) {
      if (e.key === "ArrowUp" || e.key === "w") keys.up = true;
      if (e.key === "ArrowDown" || e.key === "s") keys.down = true;
    }
    function onUp(e) {
      if (e.key === "ArrowUp" || e.key === "w") keys.up = false;
      if (e.key === "ArrowDown" || e.key === "s") keys.down = false;
    }

    canvas.addEventListener("mousemove", onMove);
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    container.querySelector("#pongRestart").addEventListener("click", () => {
      pScore = 0; aiScore = 0; pEl.textContent = "0"; aiEl.textContent = "0"; resetBall(1);
    });
    rafId = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(rafId);
      canvas.removeEventListener("mousemove", onMove);
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
    };
  }

  // =========================================================================
  // 4. 2048 PUZZLE
  // =========================================================================
  function mount2048(container) {
    container.innerHTML = `
      <div class="game-wrap">
        <div class="game-hud">
          <span>Score: <strong id="g2048Score">0</strong> | Best: <strong id="g2048Best">${highScores.g2048}</strong></span>
          <span style="color:#94a3b8;">Arrow Keys / WASD</span>
          <button class="app-btn" id="g2048Restart">New Game</button>
        </div>
        <div class="board-2048" id="g2048Board"></div>
        <div id="g2048Status" style="font-size:12.5px; color:#fbbf24;"></div>
      </div>
    `;
    const boardEl = container.querySelector("#g2048Board");
    const scoreEl = container.querySelector("#g2048Score");
    const bestEl = container.querySelector("#g2048Best");
    const statusEl = container.querySelector("#g2048Status");
    const TILE_COLORS = {
      0: "#312e81", 2: "#4f46e5", 4: "#6366f1", 8: "#8b5cf6", 16: "#a855f7",
      32: "#d946ef", 64: "#ec4899", 128: "#f43f5e", 256: "#f97316",
      512: "#f59e0b", 1024: "#10b981", 2048: "#06b6d4"
    };
    let grid, score;

    function addTile() {
      const empty = [];
      for (let r = 0; r < 4; r++) for (let c = 0; c < 4; c++) if (grid[r][c] === 0) empty.push([r, c]);
      if (empty.length === 0) return;
      const [r, c] = empty[Math.floor(Math.random() * empty.length)];
      grid[r][c] = Math.random() < 0.9 ? 2 : 4;
    }

    function slideRow(row) {
      const nz = row.filter(v => v !== 0);
      const out = [];
      for (let i = 0; i < nz.length; i++) {
        if (nz[i] === nz[i + 1]) {
          const val = nz[i] * 2;
          out.push(val);
          score += val;
          i++;
        } else {
          out.push(nz[i]);
        }
      }
      while (out.length < 4) out.push(0);
      return out;
    }

    function render() {
      boardEl.innerHTML = "";
      grid.flat().forEach(v => {
        const div = document.createElement("div");
        div.className = "tile-2048";
        div.style.background = TILE_COLORS[v] || "#0ea5e9";
        div.textContent = v ? String(v) : "";
        boardEl.appendChild(div);
      });
      scoreEl.textContent = String(score);
      if (score > highScores.g2048) {
        highScores.g2048 = score;
        bestEl.textContent = String(score);
      }
      if (grid.flat().includes(2048)) statusEl.textContent = "🎉 You reached 2048!";
    }

    function move(dir) {
      const before = JSON.stringify(grid);
      if (dir === "left") {
        grid = grid.map(r => slideRow(r));
      } else if (dir === "right") {
        grid = grid.map(r => slideRow([...r].reverse()).reverse());
      } else if (dir === "up") {
        for (let c = 0; c < 4; c++) {
          const col = slideRow([grid[0][c], grid[1][c], grid[2][c], grid[3][c]]);
          for (let r = 0; r < 4; r++) grid[r][c] = col[r];
        }
      } else if (dir === "down") {
        for (let c = 0; c < 4; c++) {
          const col = slideRow([grid[3][c], grid[2][c], grid[1][c], grid[0][c]]).reverse();
          for (let r = 0; r < 4; r++) grid[r][c] = col[r];
        }
      }
      if (JSON.stringify(grid) !== before) {
        addTile();
        render();
      }
    }

    function reset() {
      grid = Array.from({ length: 4 }, () => [0, 0, 0, 0]);
      score = 0;
      statusEl.textContent = "";
      addTile(); addTile();
      render();
    }

    function onKey(e) {
      if (!container.closest(".os-window")?.classList.contains("active")) return;
      if (e.key === "ArrowLeft" || e.key === "a") { move("left"); e.preventDefault(); }
      else if (e.key === "ArrowRight" || e.key === "d") { move("right"); e.preventDefault(); }
      else if (e.key === "ArrowUp" || e.key === "w") { move("up"); e.preventDefault(); }
      else if (e.key === "ArrowDown" || e.key === "s") { move("down"); e.preventDefault(); }
    }

    container.querySelector("#g2048Restart").addEventListener("click", reset);
    window.addEventListener("keydown", onKey);
    reset();
    return () => window.removeEventListener("keydown", onKey);
  }

  // =========================================================================
  // 5. MINESWEEPER
  // =========================================================================
  function mountMinesweeper(container) {
    container.innerHTML = `
      <div class="game-wrap">
        <div class="game-hud">
          <span>Mines: <strong id="msMines">14</strong> | Time: <strong id="msTime">0s</strong></span>
          <span style="color:#94a3b8;">Left Click: Reveal · Right Click: Flag</span>
          <button class="app-btn" id="msRestart">New Board</button>
        </div>
        <div class="mine-grid" id="msGrid"></div>
        <div id="msStatus" style="font-size:12.5px; font-weight:600;"></div>
      </div>
    `;
    const gridEl = container.querySelector("#msGrid");
    const minesEl = container.querySelector("#msMines");
    const timeEl = container.querySelector("#msTime");
    const statusEl = container.querySelector("#msStatus");
    const N = 10, MINES = 14;
    let cells, over, secs, timer;
    const NUM_COLORS = ["", "#38bdf8", "#34d399", "#f87171", "#a78bfa", "#fbbf24", "#22d3ee", "#e2e8f0", "#94a3b8"];

    function reset() {
      clearInterval(timer);
      over = false; secs = 0;
      timeEl.textContent = "0s";
      statusEl.textContent = "";
      cells = Array.from({ length: N * N }, () => ({ mine: false, rev: false, flag: false, adj: 0 }));
      let placed = 0;
      while (placed < MINES) {
        const idx = Math.floor(Math.random() * N * N);
        if (!cells[idx].mine) { cells[idx].mine = true; placed++; }
      }
      for (let r = 0; r < N; r++) {
        for (let c = 0; c < N; c++) {
          let cnt = 0;
          for (let dr = -1; dr <= 1; dr++) for (let dc = -1; dc <= 1; dc++) {
            const nr = r + dr, nc = c + dc;
            if (nr >= 0 && nr < N && nc >= 0 && nc < N && cells[nr * N + nc].mine) cnt++;
          }
          cells[r * N + c].adj = cnt;
        }
      }
      timer = setInterval(() => { if (!over) { secs++; timeEl.textContent = secs + "s"; } }, 1000);
      render();
    }

    function reveal(idx) {
      const cell = cells[idx];
      if (over || cell.rev || cell.flag) return;
      cell.rev = true;
      if (cell.mine) {
        over = true;
        cells.forEach(c => { if (c.mine) c.rev = true; });
        statusEl.style.color = "#f87171";
        statusEl.textContent = "💥 BOOM! Hit a mine — click New Board.";
        render();
        return;
      }
      if (cell.adj === 0) {
        const r = Math.floor(idx / N), c = idx % N;
        for (let dr = -1; dr <= 1; dr++) for (let dc = -1; dc <= 1; dc++) {
          const nr = r + dr, nc = c + dc;
          if (nr >= 0 && nr < N && nc >= 0 && nc < N) reveal(nr * N + nc);
        }
      }
      const unrevealedSafe = cells.filter(c => !c.mine && !c.rev).length;
      if (unrevealedSafe === 0) {
        over = true;
        highScores.minesweeper = secs + "s";
        statusEl.style.color = "#34d399";
        statusEl.textContent = `🏆 CLEARED in ${secs}s!`;
      }
      render();
    }

    function render() {
      const flags = cells.filter(c => c.flag).length;
      minesEl.textContent = String(MINES - flags);
      gridEl.innerHTML = "";
      cells.forEach((cell, idx) => {
        const btn = document.createElement("button");
        btn.className = "mine-cell" + (cell.rev ? " rev" : "") + (cell.rev && cell.mine ? " mine" : "");
        if (cell.rev) {
          if (cell.mine) btn.textContent = "💣";
          else if (cell.adj > 0) { btn.textContent = String(cell.adj); btn.style.color = NUM_COLORS[cell.adj]; }
        } else if (cell.flag) {
          btn.textContent = "🚩";
        }
        btn.addEventListener("click", () => reveal(idx));
        btn.addEventListener("contextmenu", e => {
          e.preventDefault();
          if (over || cell.rev) return;
          cell.flag = !cell.flag;
          render();
        });
        gridEl.appendChild(btn);
      });
    }

    container.querySelector("#msRestart").addEventListener("click", reset);
    reset();
    return () => clearInterval(timer);
  }

  return { getHighScores, mountSnake, mountTetris, mountPong, mount2048, mountMinesweeper };
})();
