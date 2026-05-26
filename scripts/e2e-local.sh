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

if [[ -d /opt/homebrew/bin ]]; then
    export PATH="/opt/homebrew/bin:$PATH"
fi

DEV_DIR="$ROOT_DIR/.dev"
mkdir -p "$DEV_DIR"
STACK_LOG="$DEV_DIR/e2e-stack.log"
STACK_PID=""
REPLAY_E2E_LOG="$ROOT_DIR/data/replay/e2e-click-${BASHPID:-$$}.bin"

export COPYFILE_DISABLE="${COPYFILE_DISABLE:-1}"
export UV_LINK_MODE="${UV_LINK_MODE:-copy}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
export UV_PROJECT_ENVIRONMENT="${UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/venv}"
export AI_GATEWAY_UV_PROJECT_ENVIRONMENT="${AI_GATEWAY_UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/ai-gateway-venv}"

cleanup() {
    local code=$?
    if [[ -n "${STACK_PID:-}" ]] && kill -0 "$STACK_PID" 2>/dev/null; then
        kill "$STACK_PID" 2>/dev/null || true
        wait "$STACK_PID" 2>/dev/null || true
    fi
    ./scripts/dev-down.sh >/dev/null 2>&1 || true
    rm -f "$REPLAY_E2E_LOG"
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

mkdir -p "$ROOT_DIR/data/replay"
printf 'atlas-mars e2e replay fixture\n' > "$REPLAY_E2E_LOG"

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
for _ in range(40):
    metrics = get("/api/v1/metrics/summary")
    if metrics.get("market_data_connected") and metrics.get("market_data_events_total", 0) > 0:
        break
    time.sleep(0.25)
assert metrics["market_data_source"] in {"synthetic", "coinbase"}, metrics
assert metrics["market_data_symbol"] == "BTC-USD", metrics
assert metrics["market_data_connected"] is True, metrics
assert metrics["market_data_events_total"] > 0, metrics

rules = get("/api/v1/risk/rules")
assert len(rules["rules"]) >= 7, rules
assert "rejections" in get("/api/v1/risk/recent_rejections?limit=5")

kill = post("/api/v1/kill-switch", {"on": False, "actor": "e2e"})
assert kill["ok"] is True and kill["kill_switch"]["on"] is False, kill

pre_book = get("/api/v1/book/snapshot?symbol=BTC-USD&depth=20")
assert pre_book["bids"] and pre_book["asks"], pre_book
trade_price = round((pre_book["bids"][0][0] + pre_book["asks"][0][0]) / 2, 8)

cid = f"e2e-buy-{int(time.time() * 1000)}"
buy = post("/api/v1/orders", {
    "symbol": "BTC-USD",
    "side": "buy",
    "type": "limit",
    "tif": "gtc",
    "price": trade_price,
    "qty": 1.0,
    "client_order_id": cid,
})
assert buy["order_id"] and buy["status"] in {"new", "partial_fill", "fill"}, buy

book = get("/api/v1/book/snapshot?symbol=BTC-USD&depth=20")
assert book["symbol"] == "BTC-USD" and isinstance(book["bids"], list) and isinstance(book["asks"], list), book
assert book["bids"] and any(abs(level[0] - trade_price) < 1e-9 for level in book["bids"]), book
unsupported_book_status, _ = request("GET", f"{BASE}/api/v1/book/snapshot?symbol=ETH-USD&depth=20")
assert unsupported_book_status == 400, unsupported_book_status

quant = get("/api/v1/quant/microstructure?symbol=BTC-USD&depth=20&qty=0.5")
assert quant["mid"] > 0 and quant["microprice"] > 0 and quant["buy_sweep"]["vwap"] > 0, quant
plan = post("/api/v1/quant/execution-plan", {
    "symbol": "BTC-USD",
    "side": "buy",
    "qty": 0.5,
    "horizon_minutes": 15,
    "slices": 5,
    "max_participation_pct": 20,
    "urgency": "balanced",
})
assert plan["expected_vwap"] > 0 and len(plan["schedule"]) == 5, plan
research = get("/api/v1/quant/research?symbol=BTC-USD&horizon=120")
assert len(research["sources"]) >= 4, research
assert len(research["points"]) >= 120 * 4, research
assert research["summary"]["callback_events"] > 0, research
assert research["callback_events"] and research["strategies"], research
universe = get("/api/v1/quant/universe?symbols=BTC-USD,ETH-USD,SOL-USD,XRP-USD,DOGE-USD&granularity=300")
assert len(universe["assets"]) >= 5, universe
assert any(asset["symbol"] == "ETH-USD" for asset in universe["assets"]), universe
assert universe["risk_budget"]["expected_shortfall_bps"] > 0, universe
assert len(universe["factor_exposures"]) >= 4, universe

sell = post("/api/v1/orders", {
    "symbol": "BTC-USD",
    "side": "sell",
    "type": "limit",
    "tif": "gtc",
    "price": trade_price,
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

recent_fills = get("/api/v1/fills/recent?limit=10")
assert recent_fills["fills"] and recent_fills["fills"][0]["qty"] > 0, recent_fills
recent_rejections = get("/api/v1/risk/recent_rejections?limit=10")
assert recent_rejections["rejections"], recent_rejections

replay_logs = get("/api/v1/replay/logs")
assert replay_logs["logs"], replay_logs
replay = post("/api/v1/replay/run", {"log_name": replay_logs["logs"][0]["name"]})
assert replay["checksum"] and replay["final_state"]["source"] == "local_file", replay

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

cournot = post("/api/v1/games/cournot/equilibrium", {
    "a": 100,
    "b": 1,
    "c": 10,
    "n_players": 2,
    "max_players": 20,
})
assert abs(cournot["q_per_firm"] - 30.0) < 1e-9 and len(cournot["points"]) == 19, cournot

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
	    this.responses = [];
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
	      if (msg.method === 'Network.responseReceived') {
	        const { response } = msg.params;
	        if (response.url.includes('127.0.0.1:5173') || response.url.includes('localhost:5173')) {
	          this.responses.push({ url: response.url, status: response.status });
	        }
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
	  await cdp.send('Network.enable');
	  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });

	  const tid = (id) => `[data-testid="${id}"]`;
	  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

	  async function evaluate(expression) {
	    const result = await cdp.send('Runtime.evaluate', {
	      expression,
	      awaitPromise: true,
	      returnByValue: true,
	    });
	    if (result.exceptionDetails) {
	      throw new Error(result.exceptionDetails.text || JSON.stringify(result.exceptionDetails));
	    }
	    return result.result.value;
	  }

	  async function waitForExpression(expression, label, timeoutMs = 12000) {
	    const deadline = Date.now() + timeoutMs;
	    let last = '';
	    while (Date.now() < deadline) {
	      try {
	        const value = await evaluate(expression);
	        if (value) return value;
	        last = String(value);
	      } catch (err) {
	        last = err instanceof Error ? err.message : String(err);
	      }
	      await delay(200);
	    }
	    throw new Error(`timed out waiting for ${label}; last=${last}`);
	  }

	  async function waitForText(text, timeoutMs) {
	    await waitForExpression(
	      `document.body.innerText.toLowerCase().includes(${JSON.stringify(text.toLowerCase())})`,
	      `visible text "${text}"`,
	      timeoutMs,
	    );
	  }

	  async function click(selector, label = selector) {
	    const quoted = JSON.stringify(selector);
	    await waitForExpression(
	      `(() => {
	        const el = document.querySelector(${quoted});
	        return !!el && !el.matches(':disabled,[aria-disabled="true"]') && el.getClientRects().length > 0;
	      })()`,
	      `clickable ${label}`,
	    );
	    await evaluate(`(() => {
	      const el = document.querySelector(${quoted});
	      el.scrollIntoView({ block: 'center', inline: 'center' });
	      return true;
	    })()`);
	    const point = await evaluate(`(() => {
	      const el = document.querySelector(${quoted});
	      const rect = el.getBoundingClientRect();
	      return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
	    })()`);
	    await cdp.send('Input.dispatchMouseEvent', {
	      type: 'mouseMoved',
	      x: point.x,
	      y: point.y,
	    });
	    await cdp.send('Input.dispatchMouseEvent', {
	      type: 'mousePressed',
	      x: point.x,
	      y: point.y,
	      button: 'left',
	      clickCount: 1,
	    });
	    await cdp.send('Input.dispatchMouseEvent', {
	      type: 'mouseReleased',
	      x: point.x,
	      y: point.y,
	      button: 'left',
	      clickCount: 1,
	    });
	    await delay(250);
	  }

	  async function fill(selector, value, label = selector) {
	    const quoted = JSON.stringify(selector);
	    const encoded = JSON.stringify(value);
	    await waitForExpression(
	      `(() => {
	        const el = document.querySelector(${quoted});
	        return !!el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement);
	      })()`,
	      `fillable ${label}`,
	    );
	    await evaluate(`(() => {
	      const el = document.querySelector(${quoted});
	      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
	      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, ${encoded});
	      el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: ${encoded} }));
	      el.dispatchEvent(new Event('change', { bubbles: true }));
	      return el.value;
	    })()`);
	    await delay(100);
	  }

	  async function exists(selector) {
	    return Boolean(await evaluate(`!!document.querySelector(${JSON.stringify(selector)})`));
	  }

	  async function navigate(route, expected) {
	    cdp.issues.length = 0;
	    await cdp.send('Page.navigate', { url: `http://127.0.0.1:5173${route}` });
	    await waitForExpression(
	      "document.readyState === 'complete' || document.readyState === 'interactive'",
	      `${route} document ready`,
	    );
	    for (const needle of expected) {
	      await waitForText(needle);
	    }
	    assertNoBrowserErrors(route);
	  }

	  async function navClick(testId, route, expectedText) {
	    cdp.issues.length = 0;
	    await click(tid(testId), testId);
	    await waitForExpression(
	      `window.location.pathname === ${JSON.stringify(route)}`,
	      `route ${route}`,
	    );
	    await waitForText(expectedText);
	    assertNoBrowserErrors(route);
	  }

	  function markResponses() {
	    return cdp.responses.length;
	  }

	  async function waitForResponse(path, label, since) {
	    const deadline = Date.now() + 15000;
	    while (Date.now() < deadline) {
	      const response = cdp.responses
	        .slice(since)
	        .find((r) => r.url.includes(path) && r.status >= 200 && r.status < 400);
	      if (response) return response;
	      await delay(200);
	    }
	    const seen = cdp.responses.slice(since).map((r) => `${r.status} ${r.url}`).join('\n');
	    throw new Error(`timed out waiting for ${label} response (${path}); seen:\n${seen}`);
	  }

	  async function apiJson(method, pathName, body) {
	    const response = await fetch(`http://127.0.0.1:9091${pathName}`, {
	      method,
	      headers: body ? { 'Content-Type': 'application/json' } : undefined,
	      body: body ? JSON.stringify(body) : undefined,
	    });
	    const text = await response.text();
	    const parsed = text ? JSON.parse(text) : null;
	    if (!response.ok) {
	      throw new Error(`${method} ${pathName} -> ${response.status}: ${text}`);
	    }
	    return parsed;
	  }

	  function assertNoBrowserErrors(label) {
	    if (cdp.issues.length > 0) {
	      throw new Error(`${label} browser errors:\n${cdp.issues.join('\n')}`);
	    }
	  }

	  async function verifyRoutesAndChromeControls() {
	    await navigate('/', ['Dashboard', 'Risk posture']);
	    await waitForText('Local live');
	    const system = await apiJson('GET', '/api/v1/system/info');
	    const gateway = system.services.find((svc) => svc.name === 'order-gateway');
	    if (!gateway || gateway.address !== '127.0.0.1:50051' || gateway.healthy !== true) {
	      throw new Error(`topbar environment is not bound to the live gateway: ${JSON.stringify(system)}`);
	    }
	    const wasDark = await evaluate("document.documentElement.classList.contains('dark')");
	    await click(tid('theme-toggle'), 'theme toggle');
	    await waitForExpression(
	      `document.documentElement.classList.contains('dark') !== ${JSON.stringify(wasDark)}`,
	      'theme toggled',
	    );
	    await click(tid('theme-toggle'), 'theme toggle reset');

	    await click(tid('sidebar-toggle'), 'collapse sidebar');
	    await waitForExpression(
	      `${JSON.stringify(true)} === (document.querySelector(${JSON.stringify(tid('sidebar-toggle'))})?.getAttribute('aria-pressed') === 'true')`,
	      'sidebar collapsed',
	    );
	    await click(tid('sidebar-toggle'), 'expand sidebar');

	    const navTargets = [
	      ['nav-trading', '/trading', 'Place order'],
	      ['nav-risk', '/risk', 'Pre-trade rules'],
	      ['nav-replay', '/replay', 'Replay logs'],
	      ['nav-amm', '/amm', 'Bonding curve'],
	      ['nav-mev', '/mev', 'Opportunity'],
	      ['nav-game-theory', '/games', 'Regret matching'],
	      ['nav-copilot', '/copilot', 'Pending approvals'],
	      ['nav-about', '/about', 'System diagram'],
	      ['nav-dashboard', '/', 'Risk posture'],
	    ];
	    for (const [testId, route, expected] of navTargets) {
	      await navClick(testId, route, expected);
	    }
	  }

	  async function verifyTradingClicks() {
	    await apiJson('POST', '/api/v1/kill-switch', { on: false, actor: 'e2e-ui' });
	    await navClick('nav-trading', '/trading', 'Place order');
	    await waitForText('Quant microstructure');
	    await waitForText('L2 depth curve');
	    await waitForText('Execution planner');
	    await waitForText('Quant ops console');
	    await waitForText('ETH-USD');
	    let opsSince = markResponses();
	    await click(tid('quant-ops-refresh'), 'refresh quant ops');
	    await waitForResponse('/api/v1/quant/universe', 'quant universe', opsSince);
	    await fill(tid('planner-qty'), '0.2', 'planner qty');
	    let plannerSince = markResponses();
	    await click(tid('planner-run'), 'run execution planner');
	    await waitForResponse('/api/v1/quant/execution-plan', 'execution planner', plannerSince);
	    await waitForText('Expected VWAP');

	    const metrics = await apiJson('GET', '/api/v1/metrics/summary');
	    if (!metrics.market_data_connected || metrics.market_data_events_total <= 0) {
	      throw new Error(`market data is not connected for UI trading workflow: ${JSON.stringify(metrics)}`);
	    }
	    const preBook = await apiJson('GET', '/api/v1/book/snapshot?symbol=BTC-USD&depth=20');
	    if (!preBook.bids.length || !preBook.asks.length) {
	      throw new Error(`market data did not seed a two-sided book: ${JSON.stringify(preBook)}`);
	    }
	    const buyPrice = Number(((preBook.bids[0][0] + preBook.asks[0][0]) / 2).toFixed(8));
	    const buyCid = `ui-buy-${Date.now()}`;
	    await fill(tid('order-price'), String(buyPrice), 'order price');
	    await fill(tid('order-qty'), '0.123', 'order quantity');
	    await fill(tid('order-cid'), buyCid, 'client order id');
	    let since = markResponses();
	    await click(tid('order-submit'), 'submit buy order');
	    await waitForResponse('/api/v1/orders', 'buy order', since);
	    await waitForText('Order accepted');
	    await click(tid('trading-tab-mine'), 'your orders tab');
	    await waitForText('BUY');

	    const book = await apiJson('GET', '/api/v1/book/snapshot?symbol=BTC-USD&depth=20');
	    if (!book.bids.some(([price]) => Math.abs(price - buyPrice) < 1e-9)) {
	      throw new Error(`resting UI buy order missing from backend book: ${JSON.stringify(book.bids)}`);
	    }

	    await click(tid('order-side-sell'), 'sell side toggle');
	    await waitForExpression(
	      `document.querySelector(${JSON.stringify(tid('order-side-sell'))})?.getAttribute('aria-pressed') === 'true'`,
	      'sell side active',
	    );
	    await waitForText('Sell BTC-USD');
	    await fill(tid('order-price'), String(buyPrice), 'sell price');
	    await fill(tid('order-qty'), '0.023', 'sell quantity');
	    await fill(tid('order-cid'), `ui-sell-${Date.now()}`, 'sell client order id');
	    since = markResponses();
	    await click(tid('order-submit'), 'submit sell order');
	    await waitForResponse('/api/v1/orders', 'sell order', since);
	    await click(tid('trading-tab-mine'), 'your orders tab after sell');
	    await waitForText('SELL');
	    await navClick('nav-dashboard', '/', 'Risk posture');
	    await navClick('nav-trading', '/trading', 'Place order');
	    await waitForText('SELL');
	    await cdp.send('Page.reload', { ignoreCache: true });
	    await waitForExpression(
	      "document.readyState === 'complete' || document.readyState === 'interactive'",
	      'trading document ready after reload',
	    );
	    await waitForText('Place order');
	    await waitForText('SELL');
	    const postSellBook = await apiJson('GET', '/api/v1/book/snapshot?symbol=BTC-USD&depth=20');
	    const remainingBid = postSellBook.bids.find(([price]) => Math.abs(price - buyPrice) < 1e-9);
	    if (!remainingBid || remainingBid[1] >= 0.123) {
	      throw new Error(`crossing UI sell did not reduce backend bid qty: ${JSON.stringify(postSellBook.bids)}`);
	    }
	    assertNoBrowserErrors('trading click workflow');
	  }

	  async function verifyRiskClicks() {
	    await navClick('nav-risk', '/risk', 'Kill switch is');
	    await fill(tid('risk-actor'), 'e2e-ui@local', 'risk actor');
	    await fill(tid('risk-reason'), 'browser click-through e2e', 'risk reason');

	    let since = markResponses();
	    await click(tid('risk-kill-toggle'), 'engage kill switch');
	    await click(tid('risk-apply'), 'apply kill switch on');
	    await waitForResponse('/api/v1/kill-switch', 'kill switch on', since);
	    await waitForText('HALTED');
	    let metrics = await apiJson('GET', '/api/v1/metrics/summary');
	    if (metrics.kill_switch_on !== true) {
	      throw new Error('kill switch UI click did not halt backend trading');
	    }

	    since = markResponses();
	    await click(tid('risk-kill-toggle'), 'disengage kill switch');
	    await click(tid('risk-apply'), 'apply kill switch off');
	    await waitForResponse('/api/v1/kill-switch', 'kill switch off', since);
	    await waitForText('LIVE');
	    metrics = await apiJson('GET', '/api/v1/metrics/summary');
	    if (metrics.kill_switch_on !== false) {
	      throw new Error('kill switch UI click did not resume backend trading');
	    }
	    assertNoBrowserErrors('risk click workflow');
	  }

	  async function verifyReplayClicks() {
	    await navClick('nav-replay', '/replay', 'Replay logs');
	    await waitForExpression(
	      `document.querySelectorAll(${JSON.stringify(tid('replay-log-row'))}).length > 0`,
	      'at least one replay log',
	    );
	    await click(tid('replay-log-row'), 'first replay log');
	    const since = markResponses();
	    await click(tid('replay-run'), 'run replay');
	    await waitForResponse('/api/v1/replay/run', 'replay run', since);
	    await waitForText('Checksum');
	    assertNoBrowserErrors('replay click workflow');
	  }

	  async function verifyAmmClicks() {
	    await navClick('nav-amm', '/amm', 'Bonding curve');
	    let since = markResponses();
	    await click(tid('amm-v2-simulate'), 'AMM v2 simulate');
	    await waitForResponse('/api/v1/amm/v2/swap', 'AMM v2 swap', since);
	    await waitForText('Effective price');

	    await click(tid('amm-tab-v3'), 'AMM v3 tab');
	    since = markResponses();
	    await click(tid('amm-v3-simulate'), 'AMM v3 simulate');
	    await waitForResponse('/api/v1/amm/v3/swap', 'AMM v3 swap', since);
	    await waitForText('Ticks crossed');

	    await click(tid('amm-tab-lp'), 'AMM LP tab');
	    since = markResponses();
	    await click(tid('amm-lp-compute'), 'compute impermanent loss');
	    await waitForResponse('/api/v1/amm/lp/il', 'AMM LP IL', since);
	    await waitForText('LP value');
	    assertNoBrowserErrors('AMM click workflow');
	  }

	  async function verifyMevClicks() {
	    await navClick('nav-mev', '/mev', 'Opportunity');
	    let since = markResponses();
	    await click(tid('mev-arb-scan'), 'scan arbitrage');
	    await waitForResponse('/api/v1/web3/arbitrage', 'arbitrage scan', since);
	    await waitForText('Optimal size');

	    await click(tid('mev-tab-sandwich'), 'sandwich tab');
	    since = markResponses();
	    await click(tid('mev-sandwich-simulate'), 'simulate sandwich');
	    await waitForResponse('/api/v1/web3/sandwich', 'sandwich simulation', since);
	    await waitForText('Victim received');

	    await click(tid('mev-tab-batch'), 'batch auction tab');
	    await click(tid('mev-add-bid'), 'add bid');
	    await click(tid('mev-add-ask'), 'add ask');
	    since = markResponses();
	    await click(tid('mev-batch-match'), 'match batch auction');
	    await waitForResponse('/api/v1/web3/batch_auction', 'batch auction', since);
	    await waitForText('Clearing price');
	    assertNoBrowserErrors('MEV click workflow');
	  }

	  async function verifyGameClicks() {
	    await navClick('nav-game-theory', '/games', 'Quant research curves');
	    await waitForText('Callback / drawdown');
	    await waitForText('RL callback guard');
	    let since = markResponses();
	    await click(tid('quant-research-refresh'), 'refresh quant research');
	    await waitForResponse('/api/v1/quant/research', 'quant research', since);
	    since = markResponses();
	    await click(tid('games-regret-run'), 'run regret matching');
	    await waitForResponse('/api/v1/games/regret_matching/play', 'regret matching', since);
	    await waitForExpression(
	      `(() => {
	        const text = document.querySelector(${JSON.stringify(tid('games-regret-exploitability'))})?.innerText.trim() || '';
	        return Number.isFinite(Number(text.replaceAll(',', '')));
	      })()`,
	      'regret exploitability rendered',
	    );
	    assertNoBrowserErrors('game theory click workflow');
	  }

	  async function verifyCopilotClicks() {
	    await navClick('nav-copilot', '/copilot', 'Pending approvals');
	    await fill(tid('copilot-query'), 'Explain an E2E latency anomaly in BTC-USD.', 'copilot query');
	    let since = markResponses();
	    await click(tid('copilot-investigate'), 'investigate');
	    await waitForResponse('/api/v1/copilot/investigate', 'copilot investigation', since);
	    await waitForText('Committee transcript');
	    if (await exists(tid('copilot-experiment-toggle'))) {
	      await click(tid('copilot-experiment-toggle'), 'experiment config toggle');
	      await waitForText('read-only');
	    }

	    await waitForExpression(
	      `document.querySelectorAll(${JSON.stringify(tid('approval-approve'))}).length > 0`,
	      'approval approve button',
	    );
	    since = markResponses();
	    await click(tid('approval-approve'), 'approve pending action');
	    await waitForResponse('/api/v1/copilot/approvals/', 'approval decision', since);
	    await waitForText('Approved');
	    assertNoBrowserErrors('copilot click workflow');
	  }

	  await verifyRoutesAndChromeControls();
	  await verifyTradingClicks();
	  await verifyRiskClicks();
	  await verifyReplayClicks();
	  await verifyAmmClicks();
	  await verifyMevClicks();
	  await verifyGameClicks();
	  await verifyCopilotClicks();

	  await cdp.send('Page.navigate', { url: 'http://127.0.0.1:5173/trading' });
	  await waitForText('Place order');
	  const screenshot = await cdp.send('Page.captureScreenshot', {
	    format: 'png',
	    captureBeyondViewport: false,
	  });
	  await fs.writeFile('.dev/e2e-trading.png', Buffer.from(screenshot.data, 'base64'));
	  cdp.close();
	  console.log('  ok: browser routes and click-through workflows passed');
	}

let failed = false;
try {
  await main();
} catch (err) {
  failed = true;
  console.error(err);
  process.exitCode = 1;
} finally {
  if (chrome) chrome.kill();
}
if (!failed) process.exit(0);
NODE
else
    echo "  skip: Chrome not found; API/UI entrypoint E2E already passed"
fi

echo "→ E2E completed successfully"
