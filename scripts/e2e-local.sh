#!/usr/bin/env bash
# Full local end-to-end functional smoke for Atlas-MARS.
#
# Covers:
#   - Rust replay E2E test;
#   - production UI build;
#   - order-gateway + control-plane + ai-gateway + Vite startup;
#   - trading, risk, replay, metrics, AMM, Web3, games, copilot, RAG APIs;
#   - Vite UI HTML entrypoint.

set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DEV_DIR="$ROOT_DIR/.dev"
mkdir -p "$DEV_DIR"
STACK_LOG="$DEV_DIR/e2e-stack.log"
STACK_PID=""

export COPYFILE_DISABLE="${COPYFILE_DISABLE:-1}"
export UV_LINK_MODE="${UV_LINK_MODE:-copy}"
export UV_PROJECT_ENVIRONMENT="${UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/venv}"
export AI_GATEWAY_UV_PROJECT_ENVIRONMENT="${AI_GATEWAY_UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/ai-gateway-venv}"

cleanup() {
    local code=$?
    if [[ -n "${STACK_PID:-}" ]] && kill -0 "$STACK_PID" 2>/dev/null; then
        kill "$STACK_PID" 2>/dev/null || true
        wait "$STACK_PID" 2>/dev/null || true
    fi
    ./scripts/dev-down.sh >/dev/null 2>&1 || true
    exit "$code"
}
trap cleanup EXIT INT TERM

require_cmd() {
    command -v "$1" >/dev/null 2>&1 || {
        echo "missing required command: $1" >&2
        exit 1
    }
}

port_open() {
    python3 - "$1" <<'PY'
import socket
import sys

port = int(sys.argv[1])
with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
    sock.settimeout(0.2)
    sys.exit(0 if sock.connect_ex(("127.0.0.1", port)) == 0 else 1)
PY
}

wait_for_url() {
    local url=$1
    local label=$2
    for _ in $(seq 1 80); do
        if curl --fail --silent --show-error --max-time 2 "$url" >/dev/null 2>&1; then
            echo "  ok: $label"
            return 0
        fi
        sleep 0.25
    done
    echo "timed out waiting for $label at $url" >&2
    echo "---- stack log ----" >&2
    tail -200 "$STACK_LOG" >&2 || true
    exit 1
}

echo "→ checking toolchain"
for cmd in cargo go npm uv curl python3; do
    require_cmd "$cmd"
done

for port in 50051 9091 9095 5173; do
    if port_open "$port"; then
        echo "port $port is already in use; stop the local stack before running E2E" >&2
        exit 1
    fi
done

echo "→ building runtime artifacts"
cargo build -p order-gateway >/dev/null
(cd services/control-plane && go build -o "$ROOT_DIR/bin/atlas-control-plane" ./cmd/server)
(cd ui && npm run build >/dev/null)

echo "→ running Rust replay E2E"
cargo test --release --test end_to_end_replay -p replay-engine >/dev/null

echo "→ starting local stack"
./scripts/dev-up.sh >"$STACK_LOG" 2>&1 &
STACK_PID=$!

wait_for_url "http://127.0.0.1:9095/healthz" "ai-gateway health"
wait_for_url "http://127.0.0.1:9091/healthz" "control-plane health"
wait_for_url "http://127.0.0.1:5173/" "Vite UI"

echo "→ exercising product APIs"
python3 <<'PY'
from __future__ import annotations

import json
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:9091"
AI = "http://127.0.0.1:9095"


def request(method: str, url: str, body: dict | None = None) -> tuple[int, object]:
    data = None
    headers = {"Accept": "application/json"}
    if body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            raw = resp.read()
            if not raw:
                return resp.status, None
            return resp.status, json.loads(raw.decode())
    except urllib.error.HTTPError as exc:
        raw = exc.read().decode()
        try:
            parsed: object = json.loads(raw)
        except json.JSONDecodeError:
            parsed = raw
        return exc.code, parsed


def get(path: str, *, base: str = BASE) -> object:
    status, body = request("GET", base + path)
    assert status == 200, (path, status, body)
    return body


def post(path: str, body: dict, *, base: str = BASE) -> object:
    status, response = request("POST", base + path, body)
    assert status == 200, (path, status, response)
    return response


health = get("/healthz")
assert health["control_plane"] == "ok", health
assert health["gateway"] == "ok", health
assert health["ai_gateway"] == "ok", health

system = get("/api/v1/system/info")
assert {svc["name"] for svc in system["services"]} >= {"control-plane", "order-gateway", "ai-gateway"}, system
assert all(svc["healthy"] for svc in system["services"]), system

ai_version = get("/version", base=AI)
assert ai_version["name"] == "atlas-ai-gateway", ai_version
assert ai_version["capabilities"]["regret_matching"] is True, ai_version

metrics = get("/api/v1/metrics/summary")
assert isinstance(metrics["orders_per_min"], list) and metrics["orders_per_min"], metrics
assert metrics["orders_total"] >= 0 and metrics["p99_latency_us"] >= 0, metrics

rules = get("/api/v1/risk/rules")
assert len(rules["rules"]) >= 7, rules
assert "rejections" in get("/api/v1/risk/recent_rejections?limit=5")

kill = post("/api/v1/kill-switch", {"on": False, "actor": "e2e"})
assert kill["ok"] is True and kill["kill_switch"]["on"] is False, kill

cid = f"e2e-buy-{int(time.time() * 1000)}"
buy = post("/api/v1/orders", {
    "symbol": "BTC-USD",
    "side": "buy",
    "type": "limit",
    "tif": "gtc",
    "price": 100.0,
    "qty": 1.0,
    "client_order_id": cid,
})
assert buy["order_id"] and buy["status"] in {"new", "partial_fill", "fill"}, buy

book = get("/api/v1/book/snapshot?symbol=BTC-USD&depth=20")
assert book["symbol"] == "BTC-USD" and isinstance(book["bids"], list) and isinstance(book["asks"], list), book
assert book["bids"] and abs(book["bids"][0][0] - 100.0) < 1e-9, book

sell = post("/api/v1/orders", {
    "symbol": "BTC-USD",
    "side": "sell",
    "type": "limit",
    "tif": "gtc",
    "price": 99.0,
    "qty": 0.4,
    "client_order_id": f"e2e-sell-{int(time.time() * 1000)}",
})
assert sell["status"] in {"partial_fill", "fill"}, sell
assert sell["fills"] and sell["fills"][0]["qty"] > 0, sell

cancel = request("DELETE", f"{BASE}/api/v1/orders/{buy['order_id']}")[1]
assert cancel["ok"] is True and cancel["order_id"] == buy["order_id"], cancel

kill = post("/api/v1/kill-switch", {"on": True, "actor": "e2e"})
assert kill["kill_switch"]["on"] is True, kill
rejected = post("/api/v1/orders", {
    "symbol": "BTC-USD",
    "side": "buy",
    "type": "limit",
    "tif": "gtc",
    "price": 99.0,
    "qty": 0.1,
    "client_order_id": f"e2e-reject-{int(time.time() * 1000)}",
})
assert rejected["status"] == "rejected", rejected
kill = post("/api/v1/kill-switch", {"on": False, "actor": "e2e"})
assert kill["kill_switch"]["on"] is False, kill

assert "fills" in get("/api/v1/fills/recent?limit=10")
assert "logs" in get("/api/v1/replay/logs")
replay = post("/api/v1/replay/run", {"log_name": "demo.bin"})
assert replay["checksum"] and "final_state" in replay, replay

amm_v2 = post("/api/v1/amm/v2/swap", {
    "reserve_x": 1000,
    "reserve_y": 1000,
    "fee_bps": 30,
    "amount_in": 10,
    "side": "x_for_y",
})
assert amm_v2["amount_out"] > 0 and amm_v2["k_after"] >= amm_v2["k_before"], amm_v2

amm_v3 = post("/api/v1/amm/v3/swap", {
    "sqrt_p_x96": 1.0,
    "liquidity": 10000,
    "tick_current": 0,
    "tick_lower": -100,
    "tick_upper": 100,
    "fee_bps": 5,
    "amount_in": 5,
    "side": "x_for_y",
})
assert amm_v3["amount_out"] > 0, amm_v3

il = post("/api/v1/amm/lp/il", {"price_t0": 100, "price_t1": 150})
assert il["il_pct"] < 0, il

arb = post("/api/v1/web3/arbitrage", {
    "cex_bid": 1.05,
    "cex_ask": 1.02,
    "pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30},
})
assert arb["direction"] in {"none", "cex_to_dex", "dex_to_cex"}, arb

sandwich = post("/api/v1/web3/sandwich", {
    "pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30},
    "victim_dx": 20,
    "attacker_capital_x": 50,
})
assert sandwich["trades"] and sandwich["victim_received"] > 0, sandwich

batch = post("/api/v1/web3/batch_auction", {
    "bids": [{"price": 101, "qty": 2}, {"price": 100, "qty": 1}],
    "asks": [{"price": 99, "qty": 1.5}, {"price": 102, "qty": 1}],
})
assert batch["matched_qty"] > 0 and batch["total_surplus"] >= 0, batch

game = post("/api/v1/games/regret_matching/play", {
    "payoff_matrix": [[0, -1, 1], [1, 0, -1], [-1, 1, 0]],
    "steps": 1500,
})
assert abs(sum(game["average_strategy"]) - 1.0) < 1e-6, game
assert game["exploitability"] < 0.5, game

tournament = get("/api/v1/games/tournament/sample")
assert len(tournament["agents"]) == 3 and len(tournament["meta_nash"]) == 3, tournament

copilot = post("/api/v1/copilot/investigate", {"query": "E2E adverse selection check"})
assert copilot["demo_mode"] is True and len(copilot["transcript"]) == 4, copilot

approvals = get("/api/v1/copilot/approvals?limit=20")
assert approvals["pending"], approvals
decision = post(f"/api/v1/copilot/approvals/{approvals['pending'][0]['id']}", {
    "decision": "approve",
    "actor": "e2e",
})
assert decision["ok"] is True and decision["decision"] == "approve", decision

rag = post("/api/v1/rag/search", {"query": "event sourcing fixed point price", "k": 3})
assert len(rag["results"]) > 0, rag

with urllib.request.urlopen("http://127.0.0.1:5173/", timeout=10) as resp:
    html = resp.read().decode()
assert 'id="root"' in html, html[:200]

print("  ok: API + trading + AI/Web3/game/copilot/RAG + UI entrypoint")
PY

CHROME_BIN="${CHROME_BIN:-}"
if [[ -z "$CHROME_BIN" && -x "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" ]]; then
    CHROME_BIN="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
fi

if [[ -n "$CHROME_BIN" ]]; then
    echo "→ checking browser-rendered UI routes"
    CHROME_DEBUG_PORT="${CHROME_DEBUG_PORT:-$(python3 - <<'PY'
import socket

with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
    sock.bind(("127.0.0.1", 0))
    print(sock.getsockname()[1])
PY
)}"
    CHROME_BIN="$CHROME_BIN" CHROME_DEBUG_PORT="$CHROME_DEBUG_PORT" node <<'NODE'
const { spawn } = await import('node:child_process');
const fs = await import('node:fs/promises');
const path = await import('node:path');

const chromePath = process.env.CHROME_BIN;
const port = Number(process.env.CHROME_DEBUG_PORT);
const userDataDir = path.resolve('.dev/chrome-e2e');
let chrome;

async function waitJson(url) {
  for (let i = 0; i < 80; i += 1) {
    try {
      const response = await fetch(url);
      if (response.ok) return await response.json();
    } catch {
      // Chrome is still starting.
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`Chrome DevTools endpoint did not become ready on :${port}`);
}

class CDP {
  constructor(wsUrl) {
    this.nextId = 1;
    this.pending = new Map();
    this.issues = [];
    this.ws = new WebSocket(wsUrl);
    this.ready = new Promise((resolve, reject) => {
      this.ws.onopen = resolve;
      this.ws.onerror = reject;
    });
    this.ws.onmessage = (event) => {
      const msg = JSON.parse(event.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
        return;
      }
      if (msg.method === 'Runtime.exceptionThrown') {
        this.issues.push(`exception: ${msg.params.exceptionDetails.text}`);
      }
      if (msg.method === 'Log.entryAdded' && msg.params.entry.level === 'error') {
        this.issues.push(`log: ${msg.params.entry.text || ''}`);
      }
      if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
        const text = msg.params.args?.map((arg) => arg.value || arg.description || '').join(' ');
        this.issues.push(`console: ${text}`);
      }
    };
  }

  async send(method, params = {}) {
    await this.ready;
    const id = this.nextId;
    this.nextId += 1;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
  }

  close() {
    this.ws.close();
  }
}

async function main() {
  await fs.rm(userDataDir, { recursive: true, force: true });
  await fs.mkdir(userDataDir, { recursive: true });

  chrome = spawn(chromePath, [
    '--headless=new',
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${userDataDir}`,
    '--disable-gpu',
    '--no-first-run',
    '--no-default-browser-check',
    'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });

  await waitJson(`http://127.0.0.1:${port}/json/version`);
  const targetResponse = await fetch(
    `http://127.0.0.1:${port}/json/new?http://127.0.0.1:5173/`,
    { method: 'PUT' },
  );
  const target = await targetResponse.json();
  const cdp = new CDP(target.webSocketDebuggerUrl);
  await cdp.send('Page.enable');
  await cdp.send('Runtime.enable');
  await cdp.send('Log.enable');
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });

  async function navigate(route, expected) {
    cdp.issues.length = 0;
    await cdp.send('Page.navigate', { url: `http://127.0.0.1:5173${route}` });
    await new Promise((resolve) => setTimeout(resolve, 1800));
    const result = await cdp.send('Runtime.evaluate', {
      expression: 'document.body.innerText',
      returnByValue: true,
    });
    const text = String(result.result.value || '').toLowerCase();
    for (const needle of expected) {
      if (!text.includes(needle.toLowerCase())) {
        throw new Error(`${route} missing visible text: ${needle}`);
      }
    }
    if (cdp.issues.length > 0) {
      throw new Error(`${route} browser errors:\n${cdp.issues.join('\n')}`);
    }
  }

  const routes = [
    ['/', ['Dashboard', 'Risk posture']],
    ['/trading', ['Trading', 'Place order']],
    ['/risk', ['Risk', 'Pre-trade rules']],
    ['/replay', ['Replay', 'Replay logs']],
    ['/amm', ['Automated market makers', 'Bonding curve']],
    ['/mev', ['MEV', 'Opportunity']],
    ['/games', ['Game theory', 'Regret matching']],
    ['/copilot', ['Copilot', 'Pending approvals']],
    ['/about', ['About', 'System diagram']],
  ];
  for (const [route, expected] of routes) {
    await navigate(route, expected);
  }

  await cdp.send('Page.navigate', { url: 'http://127.0.0.1:5173/trading' });
  await new Promise((resolve) => setTimeout(resolve, 1000));
  const screenshot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    captureBeyondViewport: false,
  });
  await fs.writeFile('.dev/e2e-trading.png', Buffer.from(screenshot.data, 'base64'));
  cdp.close();
  console.log('  ok: browser routes rendered without console errors');
}

try {
  await main();
} finally {
  if (chrome) chrome.kill();
}
NODE
else
    echo "  skip: Chrome not found; API/UI entrypoint E2E already passed"
fi

echo "→ E2E completed successfully"
