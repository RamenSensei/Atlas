#!/usr/bin/env bash
# Browser-rendered product workflow test for every major UI feature.

set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ -d /opt/homebrew/bin ]]; then
    export PATH="/opt/homebrew/bin:$PATH"
fi

DEV_DIR="$ROOT_DIR/.dev"
mkdir -p "$DEV_DIR"
STACK_LOG="$DEV_DIR/ui-functional-stack.log"
STACK_PID=""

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
    for _ in $(seq 1 100); do
        if curl --fail --silent --show-error --max-time 2 "$url" >/dev/null 2>&1; then
            echo "  ok: $label"
            return 0
        fi
        sleep 0.25
    done
    echo "timed out waiting for $label at $url" >&2
    tail -240 "$STACK_LOG" >&2 || true
    exit 1
}

echo "→ checking UI functional test toolchain"
for cmd in cargo go npm uv curl python3 node; do
    require_cmd "$cmd"
done

CHROME_BIN="${CHROME_BIN:-}"
if [[ -z "$CHROME_BIN" && -x "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" ]]; then
    CHROME_BIN="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
fi
if [[ -z "$CHROME_BIN" ]]; then
    echo "Chrome is required for ui-functional; set CHROME_BIN to a Chrome/Chromium executable" >&2
    exit 1
fi

for port in 50051 9091 9092 9095 5173 9231; do
    if port_open "$port"; then
        echo "port $port is already in use; stop the local stack before running ui-functional" >&2
        exit 1
    fi
done

echo "→ building runtime artifacts"
cargo build -p order-gateway >/dev/null
(cd services/control-plane && go build -o "$ROOT_DIR/bin/atlas-control-plane" ./cmd/server)
(cd ui && npm run build >/dev/null)

echo "→ starting local stack"
./scripts/dev-up.sh >"$STACK_LOG" 2>&1 &
STACK_PID=$!

wait_for_url "http://127.0.0.1:9095/healthz" "ai-gateway health"
wait_for_url "http://127.0.0.1:9091/healthz" "control-plane health"
wait_for_url "http://127.0.0.1:5173/" "Vite UI"

echo "→ running browser functional matrix"
CHROME_BIN="$CHROME_BIN" CHROME_DEBUG_PORT=9231 node --input-type=module <<'NODE'
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';

const chromePath = process.env.CHROME_BIN;
const port = Number(process.env.CHROME_DEBUG_PORT);
const userDataDir = path.resolve('.dev/chrome-ui-functional');
let chrome;

async function waitJson(url) {
  for (let i = 0; i < 100; i += 1) {
    try {
      const response = await fetch(url);
      if (response.ok) return await response.json();
    } catch {
      // Chrome is still starting.
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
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
  const targetResponse = await fetch(`http://127.0.0.1:${port}/json/new?http://127.0.0.1:5173/`, { method: 'PUT' });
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

  async function waitForExpression(expression, label, timeoutMs = 15000) {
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
      await delay(150);
    }
    throw new Error(`timed out waiting for ${label}; last=${last}`);
  }

  async function waitForText(text, timeoutMs = 15000) {
    await waitForExpression(
      `document.body.innerText.toLowerCase().includes(${JSON.stringify(text.toLowerCase())})`,
      `visible text ${text}`,
      timeoutMs,
    );
  }

  async function click(selector, label = selector) {
    const quoted = JSON.stringify(selector);
    await waitForExpression(`(() => {
      const el = document.querySelector(${quoted});
      return !!el && !el.matches(':disabled,[aria-disabled="true"]') && el.getClientRects().length > 0;
    })()`, `clickable ${label}`);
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
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: point.x, y: point.y });
    await cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: point.x, y: point.y, button: 'left', clickCount: 1 });
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: point.x, y: point.y, button: 'left', clickCount: 1 });
    await delay(160);
  }

  async function clickAt(selector, ratioX, label = selector) {
    const quoted = JSON.stringify(selector);
    await waitForExpression(`!!document.querySelector(${quoted})`, `visible ${label}`);
    const point = await evaluate(`(() => {
      const el = document.querySelector(${quoted});
      el.scrollIntoView({ block: 'center', inline: 'center' });
      const rect = el.getBoundingClientRect();
      return { x: rect.left + rect.width * ${ratioX}, y: rect.top + rect.height / 2 };
    })()`);
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: point.x, y: point.y });
    await cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: point.x, y: point.y, button: 'left', clickCount: 1 });
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: point.x, y: point.y, button: 'left', clickCount: 1 });
    await delay(180);
  }

  async function fill(selector, value, label = selector) {
    const quoted = JSON.stringify(selector);
    const encoded = JSON.stringify(value);
    await waitForExpression(`(() => {
      const el = document.querySelector(${quoted});
      return !!el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement);
    })()`, `fillable ${label}`);
    await evaluate(`(() => {
      const el = document.querySelector(${quoted});
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, ${encoded});
      el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: ${encoded} }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
      return el.value;
    })()`);
    await delay(80);
  }

  async function selectOption(triggerId, itemId) {
    await click(tid(triggerId), `${triggerId} trigger`);
    await click(tid(itemId), `${itemId} item`);
  }

  function markResponses() {
    return cdp.responses.length;
  }

  function cid(prefix) {
    return `${prefix}-${Date.now().toString(36).slice(-8)}`;
  }

  async function waitForResponse(pathName, label, since, statuses = [200]) {
    const deadline = Date.now() + 15000;
    while (Date.now() < deadline) {
      const response = cdp.responses
        .slice(since)
        .find((r) => r.url.includes(pathName) && statuses.includes(r.status));
      if (response) return response;
      await delay(150);
    }
    const seen = cdp.responses.slice(since).map((r) => `${r.status} ${r.url}`).join('\n');
    throw new Error(`timed out waiting for ${label} response (${pathName}); seen:\n${seen}`);
  }

  async function apiRaw(method, pathName, body) {
    const response = await fetch(`http://127.0.0.1:9091${pathName}`, {
      method,
      headers: body ? { 'Content-Type': 'application/json' } : undefined,
      body: body ? JSON.stringify(body) : undefined,
    });
    const text = await response.text();
    let parsed = text;
    try {
      parsed = text ? JSON.parse(text) : null;
    } catch {
      // Plain text error body.
    }
    return { status: response.status, body: parsed };
  }

  async function apiJson(method, pathName, body) {
    const response = await apiRaw(method, pathName, body);
    if (response.status < 200 || response.status >= 300) {
      throw new Error(`${method} ${pathName} -> ${response.status}: ${JSON.stringify(response.body)}`);
    }
    return response.body;
  }

  function assertNoBrowserErrors(label) {
    if (cdp.issues.length > 0) {
      throw new Error(`${label} browser errors:\n${cdp.issues.join('\n')}`);
    }
  }

  async function navigate(testId, route, expected) {
    cdp.issues.length = 0;
    await click(tid(testId), testId);
    await waitForExpression(`window.location.pathname === ${JSON.stringify(route)}`, `route ${route}`);
    await waitForText(expected);
    assertNoBrowserErrors(route);
  }

  await evaluate('localStorage.clear(); sessionStorage.clear(); true');

  await apiJson('POST', '/api/v1/kill-switch', { on: false, actor: 'ui-functional' });
  const unsupportedOrder = await apiRaw('POST', '/api/v1/orders', {
    symbol: 'ETH-USD',
    side: 'buy',
    type: 'limit',
    tif: 'gtc',
    price: 100,
    qty: 1,
  });
  if (unsupportedOrder.status !== 400) throw new Error(`unsupported order symbol was not rejected: ${JSON.stringify(unsupportedOrder)}`);
  const unsupportedBook = await apiRaw('GET', '/api/v1/book/snapshot?symbol=ETH-USD&depth=5');
  if (unsupportedBook.status !== 400) throw new Error(`unsupported book symbol was not rejected: ${JSON.stringify(unsupportedBook)}`);
  const unsupportedQuant = await apiRaw('GET', '/api/v1/quant/microstructure?symbol=ETH-USD&depth=5&qty=1');
  if (unsupportedQuant.status !== 400) throw new Error(`unsupported quant symbol was not rejected: ${JSON.stringify(unsupportedQuant)}`);

  const cournotApi = await apiJson('POST', '/api/v1/games/cournot/equilibrium', {
    a: 100,
    b: 1,
    c: 10,
    n_players: 2,
    max_players: 20,
  });
  if (Math.abs(cournotApi.q_per_firm - 30) > 1e-9 || cournotApi.points.length !== 19) {
    throw new Error(`bad Cournot API result: ${JSON.stringify(cournotApi)}`);
  }

  await waitForText('Dashboard');
  await waitForText('Local live');
  let metrics = await apiJson('GET', '/api/v1/metrics/summary');
  if (!metrics.market_data_connected || metrics.market_data_events_total <= 0) {
    throw new Error(`market data is not connected: ${JSON.stringify(metrics)}`);
  }
  await waitForText('Market data');
  await waitForText('Quant microstructure');
  await waitForText('L2 depth curve');
  const routes = [
    ['nav-trading', '/trading', 'Place order'],
    ['nav-risk', '/risk', 'Pre-trade rules'],
    ['nav-replay', '/replay', 'Replay logs'],
    ['nav-amm', '/amm', 'Bonding curve'],
    ['nav-mev', '/mev', 'Opportunity'],
    ['nav-game-theory', '/games', 'Regret matching'],
    ['nav-copilot', '/copilot', 'Pending approvals'],
    ['nav-dashboard', '/', 'Risk posture'],
  ];
  for (const [testId, route, expected] of routes) await navigate(testId, route, expected);

  await navigate('nav-trading', '/trading', 'Place order');
  await waitForText('Quant microstructure');
  await waitForText('Microprice');
  await waitForText('Execution planner');
  await waitForText('Quant ops console');
  await waitForText('ETH-USD');
  let since = markResponses();
  await click(tid('quant-ops-refresh'), 'refresh quant ops');
  await waitForResponse('/api/v1/quant/universe', 'quant universe', since);
  await fill(tid('planner-qty'), '0.25', 'planner qty');
  since = markResponses();
  await click(tid('planner-run'), 'run execution planner');
  await waitForResponse('/api/v1/quant/execution-plan', 'execution planner', since);
  await waitForText('Expected VWAP');
  await click(tid('trading-symbol-trigger'), 'symbol trigger');
  await waitForExpression(`!!document.querySelector(${JSON.stringify(tid('trading-symbol-BTC-USD'))})`, 'BTC-USD option');
  const ethTradeOption = await evaluate(`!!document.querySelector(${JSON.stringify(tid('trading-symbol-ETH-USD'))})`);
  if (ethTradeOption) throw new Error('trading symbol selector exposed unsupported ETH-USD hot-path option');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape' });

  await fill(tid('order-price'), '188.88', 'limit price');
  await fill(tid('order-qty'), '0', 'zero quantity');
  const invalidDisabled = await evaluate(`document.querySelector(${JSON.stringify(tid('order-submit'))})?.matches(':disabled')`);
  if (!invalidDisabled) throw new Error('zero quantity did not disable order submit');

  await selectOption('order-type', 'order-type-market');
  const priceDisabled = await evaluate(`document.querySelector(${JSON.stringify(tid('order-price'))})?.matches(':disabled')`);
  if (!priceDisabled) throw new Error('market order did not disable price input');
  await selectOption('order-type', 'order-type-limit');
  await selectOption('order-tif', 'order-tif-ioc');
  await selectOption('order-tif', 'order-tif-gtc');

  const preBook = await apiJson('GET', '/api/v1/book/snapshot?symbol=BTC-USD&depth=20');
  if (!preBook.bids.length || !preBook.asks.length) {
    throw new Error(`market data did not seed a two-sided book: ${JSON.stringify(preBook)}`);
  }
  const buyPrice = Number(((preBook.bids[0][0] + preBook.asks[0][0]) / 2).toFixed(8));
  const buyPriceText = new Intl.NumberFormat('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(buyPrice);

  await fill(tid('order-price'), String(buyPrice), 'buy price');
  await fill(tid('order-qty'), '0.05', 'buy qty');
  await fill(tid('order-cid'), cid('ufb'), 'buy cid');
  since = markResponses();
  await click(tid('order-submit'), 'submit buy');
  await waitForResponse('/api/v1/orders', 'buy order', since);
  await waitForText('Order accepted');
  let book = await apiJson('GET', '/api/v1/book/snapshot?symbol=BTC-USD&depth=20');
  if (!book.bids.some(([price]) => Math.abs(price - buyPrice) < 1e-9)) {
    throw new Error(`buy order missing from live book: ${JSON.stringify(book.bids)}`);
  }

  await click(tid('order-side-sell'), 'sell side');
  await fill(tid('order-price'), String(buyPrice), 'sell price');
  await fill(tid('order-qty'), '0.02', 'sell qty');
  await fill(tid('order-cid'), cid('ufs'), 'sell cid');
  since = markResponses();
  await click(tid('order-submit'), 'submit sell');
  await waitForResponse('/api/v1/orders', 'sell order', since);
  await click(tid('trading-tab-recent'), 'recent fills tab');
  await waitForText(buyPriceText);
  await click(tid('trading-tab-mine'), 'submitted tab');
  await waitForText('SELL');
  await cdp.send('Page.reload', { ignoreCache: true });
  await waitForText('SELL');
  await click(tid('clear-submitted-orders'), 'clear submitted ledger');
  await waitForExpression(
    `document.querySelector(${JSON.stringify(tid('clear-submitted-orders'))})?.matches(':disabled')`,
    'submitted ledger cleared',
  );

  await navigate('nav-risk', '/risk', 'Kill switch is');
  await fill(tid('risk-actor'), 'ui-functional@local', 'risk actor');
  await fill(tid('risk-reason'), 'full browser functional matrix', 'risk reason');
  since = markResponses();
  await click(tid('risk-kill-toggle'), 'risk toggle on');
  await click(tid('risk-apply'), 'apply risk on');
  await waitForResponse('/api/v1/kill-switch', 'risk on', since);
  await waitForText('HALTED');
  metrics = await apiJson('GET', '/api/v1/metrics/summary');
  if (metrics.kill_switch_on !== true) throw new Error(`kill switch did not halt backend: ${JSON.stringify(metrics)}`);

  await navigate('nav-trading', '/trading', 'Place order');
  await fill(tid('order-price'), '177.77', 'halted price');
  await fill(tid('order-qty'), '0.01', 'halted qty');
  await fill(tid('order-cid'), cid('ufr'), 'halted cid');
  since = markResponses();
  await click(tid('order-submit'), 'submit halted order');
  await waitForResponse('/api/v1/orders', 'halted order', since);
  await waitForText('Order rejected');
  const rejections = await apiJson('GET', '/api/v1/risk/recent_rejections?limit=5');
  if (!rejections.rejections.length) throw new Error(`risk rejection was not recorded: ${JSON.stringify(rejections)}`);

  await navigate('nav-risk', '/risk', 'Kill switch is');
  await waitForText('HALTED');
  since = markResponses();
  await click(tid('risk-kill-toggle'), 'risk toggle off');
  await click(tid('risk-apply'), 'apply risk off');
  await waitForResponse('/api/v1/kill-switch', 'risk off', since);
  await waitForText('LIVE');
  {
    const deadline = Date.now() + 15000;
    let resumed = false;
    while (Date.now() < deadline) {
      metrics = await apiJson('GET', '/api/v1/metrics/summary');
      if (metrics.kill_switch_on === false) {
        resumed = true;
        break;
      }
      await delay(150);
    }
    if (!resumed) throw new Error(`kill switch did not resume backend: ${JSON.stringify(metrics)}`);
  }

  await navigate('nav-replay', '/replay', 'Replay logs');
  await waitForExpression(`document.querySelectorAll(${JSON.stringify(tid('replay-log-row'))}).length > 0`, 'replay rows');
  const logs = await apiJson('GET', '/api/v1/replay/logs');
  const logName = logs.logs.find((log) => log.name === 'demo.csv')?.name || logs.logs[0]?.name;
  if (!logName) throw new Error(`no replay log available: ${JSON.stringify(logs)}`);
  const replayOne = await apiJson('POST', '/api/v1/replay/run', { log_name: logName });
  const replayTwo = await apiJson('POST', '/api/v1/replay/run', { log_name: logName });
  if (replayOne.checksum !== replayTwo.checksum || replayOne.final_state.source !== 'local_file') {
    throw new Error(`replay is not deterministic/local: ${JSON.stringify({ replayOne, replayTwo })}`);
  }
  await click(tid('replay-log-row'), 'replay row');
  since = markResponses();
  await click(tid('replay-run'), 'replay run');
  await waitForResponse('/api/v1/replay/run', 'UI replay run', since);
  await waitForText('Checksum');

  await navigate('nav-amm', '/amm', 'Bonding curve');
  await fill(tid('amm-rx-input'), '1234', 'v2 reserve x');
  await fill(tid('amm-ry-input'), '2100000', 'v2 reserve y');
  await fill(tid('amm-amount-input'), '12.5', 'v2 amount');
  await click(tid('amm-v2-side-y-for-x'), 'v2 side y for x');
  await clickAt(tid('amm-v2-fee'), 0.75, 'v2 fee slider');
  since = markResponses();
  await click(tid('amm-v2-simulate'), 'v2 simulate');
  await waitForResponse('/api/v1/amm/v2/swap', 'v2 swap', since);
  await waitForText('Amount out');
  await fill(tid('amm-amount-input'), '0', 'v2 invalid amount');
  const v2Disabled = await evaluate(`document.querySelector(${JSON.stringify(tid('amm-v2-simulate'))})?.matches(':disabled')`);
  if (!v2Disabled) throw new Error('AMM v2 zero amount did not disable simulate');
  await fill(tid('amm-amount-input'), '12.5', 'v2 restore amount');

  await click(tid('amm-tab-v3'), 'v3 tab');
  await fill(tid('amm-liq-input'), '1500000', 'v3 liquidity');
  await fill(tid('amm-tickL-input'), '-500', 'v3 tick lower');
  await fill(tid('amm-tickU-input'), '500', 'v3 tick upper');
  await fill(tid('amm-v3amt-input'), '250', 'v3 amount');
  await click(tid('amm-v3-side-y-for-x'), 'v3 side y for x');
  await clickAt(tid('amm-v3-fee'), 0.4, 'v3 fee slider');
  since = markResponses();
  await click(tid('amm-v3-simulate'), 'v3 simulate');
  await waitForResponse('/api/v1/amm/v3/swap', 'v3 swap', since);
  await waitForText('Ticks crossed');

  await click(tid('amm-tab-lp'), 'lp tab');
  await fill(tid('amm-p0-input'), '2000', 'lp p0');
  await fill(tid('amm-p1-input'), '4200', 'lp p1');
  await clickAt(tid('amm-lp-ratio'), 0.8, 'lp ratio slider');
  since = markResponses();
  await click(tid('amm-lp-compute'), 'lp compute');
  await waitForResponse('/api/v1/amm/lp/il', 'lp il', since);
  await waitForText('Impermanent loss');

  await navigate('nav-mev', '/mev', 'Opportunity');
  await fill(tid('mev-bid-input'), '2050', 'arb bid');
  await fill(tid('mev-ask-input'), '1990', 'arb ask');
  await fill(tid('mev-ry-input'), '1980000', 'arb reserve y');
  since = markResponses();
  await click(tid('mev-arb-scan'), 'arb scan');
  await waitForResponse('/api/v1/web3/arbitrage', 'arb scan', since);
  await waitForText('Profit');

  await click(tid('mev-tab-sandwich'), 'sandwich tab');
  await fill(tid('mev-vdx-input'), '35', 'victim dx');
  await fill(tid('mev-acap-input'), '60', 'attacker cap');
  since = markResponses();
  await click(tid('mev-sandwich-simulate'), 'sandwich simulate');
  await waitForResponse('/api/v1/web3/sandwich', 'sandwich', since);
  await waitForText('Trade sequence');

  await click(tid('mev-tab-batch'), 'batch tab');
  await click(tid('mev-add-bid'), 'add bid');
  await click(tid('mev-add-ask'), 'add ask');
  await fill(tid('mev-bid-price-0'), '103', 'bid price 0');
  await fill(tid('mev-bid-qty-0'), '11', 'bid qty 0');
  await fill(tid('mev-ask-price-0'), '99', 'ask price 0');
  await fill(tid('mev-ask-qty-0'), '9', 'ask qty 0');
  await click(tid('mev-bid-remove-4'), 'remove added bid');
  since = markResponses();
  await click(tid('mev-batch-match'), 'batch match');
  await waitForResponse('/api/v1/web3/batch_auction', 'batch auction', since);
  await waitForText('Fully CoW matched');
  const badPct = await evaluate(`document.body.innerText.includes('10,000.00%')`);
  if (badPct) throw new Error('batch auction displayed fully_cow_matched_pct as 10,000%');

  await navigate('nav-game-theory', '/games', 'Regret matching');
  await waitForText('Quant research curves');
  await waitForText('Callback / drawdown');
  await waitForText('RL callback guard');
  since = markResponses();
  await click(tid('quant-research-refresh'), 'refresh quant research');
  await waitForResponse('/api/v1/quant/research', 'quant research', since);
  await fill(tid('games-steps'), '200', 'regret steps');
  await click(tid('games-matrix-rps'), 'RPS preset');
  await click(tid('games-opponent-uniform'), 'uniform opponent');
  since = markResponses();
  await click(tid('games-regret-run'), 'run regret uniform');
  await waitForResponse('/api/v1/games/regret_matching/play', 'regret uniform', since);
  await waitForExpression(`(document.querySelector(${JSON.stringify(tid('games-regret-exploitability'))})?.innerText || '').trim() !== '—'`, 'regret exploitability populated');
  await click(tid('games-opponent-best-response'), 'best-response opponent');
  since = markResponses();
  await click(tid('games-regret-run'), 'run regret best response');
  await waitForResponse('/api/v1/games/regret_matching/play', 'regret best response', since);
  await fill(tid('games-steps'), '0', 'invalid regret steps');
  const regretDisabled = await evaluate(`document.querySelector(${JSON.stringify(tid('games-regret-run'))})?.matches(':disabled')`);
  if (!regretDisabled) throw new Error('zero regret steps did not disable run');
  await fill(tid('games-steps'), '100', 'restore regret steps');

  await fill(tid('games-cournot-n'), '10', 'cournot N');
  await fill(tid('games-cournot-max-n'), '20', 'cournot max N');
  since = markResponses();
  await click(tid('games-cournot-solve'), 'cournot solve');
  await waitForResponse('/api/v1/games/cournot/equilibrium', 'cournot solve', since);
  await waitForExpression(`(document.querySelector(${JSON.stringify(tid('games-cournot-q'))})?.innerText || '').trim().length > 0`, 'cournot q populated');
  await fill(tid('games-cournot-max-n'), '5', 'invalid cournot max N');
  const cournotDisabled = await evaluate(`document.querySelector(${JSON.stringify(tid('games-cournot-solve'))})?.matches(':disabled')`);
  if (!cournotDisabled) throw new Error('Cournot max N < N did not disable solve');
  await fill(tid('games-cournot-max-n'), '20', 'restore cournot max N');

  await navigate('nav-copilot', '/copilot', 'Pending approvals');
  const initialInvestigateDisabled = await evaluate(`document.querySelector(${JSON.stringify(tid('copilot-investigate'))})?.matches(':disabled')`);
  if (!initialInvestigateDisabled) throw new Error('empty Copilot query did not disable investigate');
  await fill(tid('copilot-query'), 'Explain a 2026-05 BTC-USD spread widening with replay and risk mitigations.', 'copilot query');
  since = markResponses();
  await click(tid('copilot-investigate'), 'copilot investigate');
  await waitForResponse('/api/v1/copilot/investigate', 'copilot investigate', since);
  await waitForText('Committee transcript');
  await click(tid('copilot-experiment-toggle'), 'experiment toggle');
  await waitForText('human_approval_required');
  await waitForExpression(`document.querySelectorAll(${JSON.stringify(tid('approval-reject'))}).length > 0`, 'pending approval buttons');
  const approvalCountBefore = await evaluate(`document.querySelectorAll(${JSON.stringify(tid('approval-reject'))}).length`);
  since = markResponses();
  await click(tid('approval-reject'), 'reject approval');
  await waitForResponse('/api/v1/copilot/approvals/', 'approval reject', since);
  await waitForExpression(
    `document.querySelectorAll(${JSON.stringify(tid('approval-reject'))}).length < ${approvalCountBefore}`,
    'approval row removed',
  );

  assertNoBrowserErrors('ui functional matrix');
  const screenshot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    captureBeyondViewport: false,
  });
  await fs.writeFile('.dev/ui-functional.png', Buffer.from(screenshot.data, 'base64'));
  cdp.close();
}

let failed = false;
try {
  await main();
  console.log('  ok: browser functional matrix passed');
} catch (err) {
  failed = true;
  console.error(err);
  process.exitCode = 1;
} finally {
  if (chrome) chrome.kill();
}
if (!failed) process.exit(0);
NODE

echo "→ UI functional test completed successfully"
