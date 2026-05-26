#!/usr/bin/env bash
# High-concurrency local stress and boundary test for Atlas-MARS.

set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ -d /opt/homebrew/bin ]]; then
    export PATH="/opt/homebrew/bin:$PATH"
fi

DEV_DIR="$ROOT_DIR/.dev"
mkdir -p "$DEV_DIR"
STACK_LOG="$DEV_DIR/stress-stack.log"
STACK_PID=""

export COPYFILE_DISABLE="${COPYFILE_DISABLE:-1}"
export UV_LINK_MODE="${UV_LINK_MODE:-copy}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
export UV_PROJECT_ENVIRONMENT="${UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/venv}"
export AI_GATEWAY_UV_PROJECT_ENVIRONMENT="${AI_GATEWAY_UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/ai-gateway-venv}"
export STRESS_ORDERS="${STRESS_ORDERS:-2500}"
export STRESS_CONCURRENCY="${STRESS_CONCURRENCY:-160}"
export STRESS_READS="${STRESS_READS:-900}"
export STRESS_AI_REQUESTS="${STRESS_AI_REQUESTS:-240}"
export STRESS_RACE_ORDERS="${STRESS_RACE_ORDERS:-500}"
export STRESS_RACE_TOGGLES="${STRESS_RACE_TOGGLES:-80}"
export STRESS_NOFILE="${STRESS_NOFILE:-4096}"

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

raise_nofile() {
    ulimit -n "$STRESS_NOFILE" >/dev/null 2>&1 || true
    echo "  nofile: $(ulimit -n)"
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
    echo "---- stack log ----" >&2
    tail -200 "$STACK_LOG" >&2 || true
    exit 1
}

echo "→ checking toolchain"
for cmd in cargo go npm uv curl python3; do
    require_cmd "$cmd"
done
raise_nofile

for port in 50051 9091 9092 9095 5173; do
    if port_open "$port"; then
        echo "port $port is already in use; stop the local stack before running stress" >&2
        exit 1
    fi
done

echo "→ building runtime artifacts"
cargo build -p order-gateway >/dev/null
(cd services/control-plane && go build -o "$ROOT_DIR/bin/atlas-control-plane" ./cmd/server)

echo "→ starting local stack"
./scripts/dev-up.sh >"$STACK_LOG" 2>&1 &
STACK_PID=$!

wait_for_url "http://127.0.0.1:9095/healthz" "ai-gateway health"
wait_for_url "http://127.0.0.1:9091/healthz" "control-plane health"
wait_for_url "http://127.0.0.1:9092/metrics" "order-gateway metrics"

echo "→ running boundary and high-concurrency stress"
python3 <<'PY'
from __future__ import annotations

import asyncio
import json
import math
import os
import statistics
import time
from dataclasses import dataclass
from typing import Any, Iterable

HOST = "127.0.0.1"
PORT = 9091
ORDERS = int(os.environ["STRESS_ORDERS"])
CONCURRENCY = int(os.environ["STRESS_CONCURRENCY"])
READS = int(os.environ["STRESS_READS"])
AI_REQUESTS = int(os.environ["STRESS_AI_REQUESTS"])
RACE_ORDERS = int(os.environ["STRESS_RACE_ORDERS"])
RACE_TOGGLES = int(os.environ["STRESS_RACE_TOGGLES"])
RUN_ID = f"{int(time.time() * 1000)}"


@dataclass
class Response:
    status: int
    headers: dict[str, str]
    body: bytes
    json_body: Any
    elapsed_ms: float
    method: str
    path: str


def _decode_chunked(body: bytes) -> bytes:
    out = bytearray()
    idx = 0
    while True:
        end = body.find(b"\r\n", idx)
        if end < 0:
            return bytes(out)
        size_line = body[idx:end].split(b";", 1)[0]
        size = int(size_line, 16)
        idx = end + 2
        if size == 0:
            return bytes(out)
        out.extend(body[idx:idx + size])
        idx += size + 2


async def request(
    method: str,
    path: str,
    body: Any | None = None,
    *,
    raw_body: bytes | None = None,
    timeout: float = 10.0,
) -> Response:
    start = time.perf_counter()
    reader, writer = await asyncio.wait_for(asyncio.open_connection(HOST, PORT), timeout=timeout)
    try:
        if raw_body is not None:
            payload = raw_body
            content_type = "application/json"
        elif body is not None:
            payload = json.dumps(body, separators=(",", ":")).encode()
            content_type = "application/json"
        else:
            payload = b""
            content_type = ""

        headers = [
            f"{method} {path} HTTP/1.1",
            f"Host: {HOST}:{PORT}",
            "Accept: application/json",
            "Connection: close",
        ]
        if payload:
            headers.append(f"Content-Length: {len(payload)}")
            headers.append(f"Content-Type: {content_type}")
        raw = ("\r\n".join(headers) + "\r\n\r\n").encode() + payload
        writer.write(raw)
        await asyncio.wait_for(writer.drain(), timeout=timeout)
        data = await asyncio.wait_for(reader.read(), timeout=timeout)
    finally:
        writer.close()
        try:
            await writer.wait_closed()
        except Exception:
            pass

    elapsed_ms = (time.perf_counter() - start) * 1000
    head, _, body_bytes = data.partition(b"\r\n\r\n")
    lines = head.decode("iso-8859-1").split("\r\n")
    if not lines or " " not in lines[0]:
        raise AssertionError(f"bad HTTP response for {method} {path}: {data[:120]!r}")
    status = int(lines[0].split(" ", 2)[1])
    parsed_headers: dict[str, str] = {}
    for line in lines[1:]:
        if ":" in line:
            k, v = line.split(":", 1)
            parsed_headers[k.lower()] = v.strip()
    if parsed_headers.get("transfer-encoding", "").lower() == "chunked":
        body_bytes = _decode_chunked(body_bytes)
    json_body = None
    if body_bytes:
        try:
            json_body = json.loads(body_bytes.decode())
        except Exception:
            json_body = None
    return Response(status, parsed_headers, body_bytes, json_body, elapsed_ms, method, path)


async def bounded(name: str, jobs: Iterable[tuple[str, str, Any | None]], concurrency: int):
    sem = asyncio.Semaphore(concurrency)
    responses: list[Response] = []
    errors: list[str] = []

    async def run_one(job: tuple[str, str, Any | None]) -> None:
        method, path, body = job
        async with sem:
            try:
                responses.append(await request(method, path, body))
            except Exception as exc:
                errors.append(f"{method} {path}: {exc}")

    started = time.perf_counter()
    await asyncio.gather(*(run_one(job) for job in jobs))
    elapsed = time.perf_counter() - started
    if errors:
        raise AssertionError(f"{name} transport errors ({len(errors)}):\n" + "\n".join(errors[:10]))
    return responses, elapsed


def percentile(values: list[float], pct: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    idx = min(len(ordered) - 1, math.ceil((pct / 100) * len(ordered)) - 1)
    return ordered[idx]


def report(name: str, responses: list[Response], elapsed: float) -> None:
    lat = [r.elapsed_ms for r in responses]
    rate = len(responses) / elapsed if elapsed > 0 else 0.0
    print(
        f"  {name}: {len(responses)} requests in {elapsed:.2f}s "
        f"({rate:.0f} req/s), p50={statistics.median(lat):.1f}ms "
        f"p95={percentile(lat, 95):.1f}ms p99={percentile(lat, 99):.1f}ms"
    )


def require_status(resp: Response, allowed: set[int], label: str) -> None:
    if resp.status not in allowed:
        snippet = resp.body[:240].decode(errors="replace")
        raise AssertionError(f"{label}: status {resp.status}, want {sorted(allowed)} body={snippet}")


async def post(path: str, body: Any) -> Response:
    return await request("POST", path, body)


async def get(path: str) -> Response:
    return await request("GET", path)


async def edge_cases() -> None:
    cases: list[tuple[str, Response, set[int]]] = []
    cases.append((
        "malformed order JSON",
        await request("POST", "/api/v1/orders", raw_body=b'{"symbol":'),
        {400},
    ))
    cases.append((
        "missing symbol",
        await post("/api/v1/orders", {"side": "buy", "type": "limit", "tif": "gtc", "price": 1, "qty": 0.001}),
        {400},
    ))
    cases.append((
        "bad side",
        await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "hold", "type": "limit", "tif": "gtc", "price": 1, "qty": 0.001}),
        {400},
    ))
    cases.append((
        "limit missing price",
        await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "qty": 0.001}),
        {400},
    ))
    cases.append((
        "zero quantity",
        await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": 1, "qty": 0}),
        {400},
    ))
    cases.append((
        "negative price",
        await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": -1, "qty": 0.001}),
        {400},
    ))
    cases.append((
        "cancel unknown order",
        await request("DELETE", "/api/v1/orders/ffffffffffffffff"),
        {502},
    ))
    cases.append((
        "AMM zero swap",
        await post("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30, "amount_in": 0, "side": "x_for_y"}),
        {400, 422},
    ))
    for label, resp, allowed in cases:
        require_status(resp, allowed, label)

    market = await post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "market",
        "tif": "ioc",
        "qty": 0.001,
        "client_order_id": f"edge-market-{RUN_ID}",
    })
    require_status(market, {200}, "market without price")
    if market.json_body is None or market.json_body.get("status") in {"unknown", "rejected"}:
        raise AssertionError(f"market order without price returned unexpected body: {market.json_body}")

    duplicate_body = {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "limit",
        "tif": "gtc",
        "price": 77.77,
        "qty": 0.001,
        "client_order_id": f"edge-dup-{RUN_ID}",
    }
    first = await post("/api/v1/orders", duplicate_body)
    second = await post("/api/v1/orders", duplicate_body)
    require_status(first, {200}, "duplicate first order")
    require_status(second, {200}, "duplicate second order")
    if second.json_body.get("status") != "rejected":
        raise AssertionError(f"duplicate order was not rejected: {second.json_body}")

    kill_on = await post("/api/v1/kill-switch", {"on": True, "actor": "stress-edge"})
    require_status(kill_on, {200}, "kill switch on")
    blocked = await post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "limit",
        "tif": "gtc",
        "price": 78.78,
        "qty": 0.001,
        "client_order_id": f"edge-kill-{RUN_ID}",
    })
    require_status(blocked, {200}, "blocked order under kill switch")
    if blocked.json_body.get("status") != "rejected":
        raise AssertionError(f"kill switch did not reject order: {blocked.json_body}")
    kill_off = await post("/api/v1/kill-switch", {"on": False, "actor": "stress-edge"})
    require_status(kill_off, {200}, "kill switch off")
    print("  ok: boundary cases")


async def order_burst() -> None:
    await post("/api/v1/kill-switch", {"on": False, "actor": "stress-burst"})
    jobs = []
    for i in range(ORDERS):
        side = "buy" if i % 2 == 0 else "sell"
        jobs.append((
            "POST",
            "/api/v1/orders",
            {
                "symbol": "BTC-USD",
                "side": side,
                "type": "limit",
                "tif": "gtc",
                "price": 100.0,
                "qty": 0.001,
                "client_order_id": f"stress-burst-{RUN_ID}-{i}",
            },
        ))
    responses, elapsed = await bounded("orders", jobs, CONCURRENCY)
    bad = [
        r for r in responses
        if r.status != 200 or not isinstance(r.json_body, dict) or r.json_body.get("status") == "rejected"
    ]
    if bad:
        sample = [(r.status, r.json_body, r.body[:160].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"order burst failures: {len(bad)} sample={sample}")
    report("order burst", responses, elapsed)

    metrics = await get("/api/v1/metrics/summary")
    require_status(metrics, {200}, "metrics after order burst")
    total = metrics.json_body.get("orders_total", 0)
    if total < ORDERS:
        raise AssertionError(f"metrics orders_total={total}, want at least {ORDERS}")


async def read_burst() -> None:
    paths = [
        "/healthz",
        "/api/v1/system/info",
        "/api/v1/metrics/summary",
        "/api/v1/risk/rules",
        "/api/v1/risk/recent_rejections?limit=20",
        "/api/v1/book/snapshot?symbol=BTC-USD&depth=50",
        "/api/v1/quant/microstructure?symbol=BTC-USD&depth=50&qty=0.1",
        "/api/v1/quant/research?symbol=BTC-USD&horizon=120",
        "/api/v1/quant/universe?symbols=BTC-USD,ETH-USD,SOL-USD,XRP-USD,DOGE-USD&granularity=300",
        "/api/v1/fills/recent?limit=50",
        "/api/v1/games/tournament/sample",
    ]
    jobs = [("GET", paths[i % len(paths)], None) for i in range(READS)]
    responses, elapsed = await bounded("reads", jobs, CONCURRENCY)
    bad = [r for r in responses if r.status != 200]
    if bad:
        sample = [(r.status, r.path, r.body[:160].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"read burst failures: {len(bad)} sample={sample}")
    report("read burst", responses, elapsed)


async def ai_burst() -> None:
    payloads = [
        ("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30, "amount_in": 1, "side": "x_for_y"}),
        ("/api/v1/amm/lp/il", {"price_t0": 100, "price_t1": 125}),
        ("/api/v1/web3/arbitrage", {"cex_bid": 1.05, "cex_ask": 1.02, "pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30}}),
        ("/api/v1/web3/batch_auction", {"bids": [{"price": 101, "qty": 1}], "asks": [{"price": 99, "qty": 1}]}),
        ("/api/v1/quant/execution-plan", {"symbol": "BTC-USD", "side": "buy", "qty": 0.1, "horizon_minutes": 10, "slices": 4, "max_participation_pct": 20, "urgency": "balanced"}),
        ("/api/v1/games/regret_matching/play", {"payoff_matrix": [[1, -1], [-1, 1]], "steps": 80}),
        ("/api/v1/rag/search", {"query": "stress test market microstructure", "k": 2}),
    ]
    jobs = [("POST", *payloads[i % len(payloads)]) for i in range(AI_REQUESTS)]
    responses, elapsed = await bounded("ai", jobs, min(CONCURRENCY, 96))
    bad = [r for r in responses if r.status != 200]
    if bad:
        sample = [(r.status, r.path, r.body[:160].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"AI/Web3/game burst failures: {len(bad)} sample={sample}")
    report("AI/Web3/game burst", responses, elapsed)


async def kill_switch_race() -> None:
    jobs: list[tuple[str, str, Any | None]] = []
    for i in range(RACE_ORDERS):
        jobs.append((
            "POST",
            "/api/v1/orders",
            {
                "symbol": "BTC-USD",
                "side": "buy" if i % 2 == 0 else "sell",
                "type": "limit",
                "tif": "gtc",
                "price": 101.0,
                "qty": 0.001,
                "client_order_id": f"stress-race-{RUN_ID}-{i}",
            },
        ))
    for i in range(RACE_TOGGLES):
        jobs.append((
            "POST",
            "/api/v1/kill-switch",
            {"on": i % 2 == 0, "actor": f"stress-race-{i}"},
        ))
    responses, elapsed = await bounded("kill-switch race", jobs, CONCURRENCY)
    bad_http = [r for r in responses if r.status != 200]
    if bad_http:
        sample = [(r.status, r.path, r.body[:160].decode(errors="replace")) for r in bad_http[:8]]
        raise AssertionError(f"kill-switch race HTTP failures: {len(bad_http)} sample={sample}")
    report("kill-switch race", responses, elapsed)
    off = await post("/api/v1/kill-switch", {"on": False, "actor": "stress-final"})
    require_status(off, {200}, "final kill switch off")
    final = await post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "limit",
        "tif": "gtc",
        "price": 102.0,
        "qty": 0.001,
        "client_order_id": f"stress-final-{RUN_ID}",
    })
    require_status(final, {200}, "post-race final order")
    if final.json_body.get("status") == "rejected":
        raise AssertionError(f"final order rejected after kill switch off: {final.json_body}")


async def main() -> None:
    print(
        "  config: "
        f"orders={ORDERS}, concurrency={CONCURRENCY}, reads={READS}, "
        f"ai_requests={AI_REQUESTS}, race_orders={RACE_ORDERS}, race_toggles={RACE_TOGGLES}"
    )
    metrics = await get("/api/v1/metrics/summary")
    require_status(metrics, {200}, "initial metrics")
    if not isinstance(metrics.json_body, dict) or not metrics.json_body.get("market_data_connected"):
        raise AssertionError(f"market data should be connected before stress: {metrics.json_body}")
    if metrics.json_body.get("market_data_events_total", 0) <= 0:
        raise AssertionError(f"market data should emit events before stress: {metrics.json_body}")
    book = await get("/api/v1/book/snapshot?symbol=BTC-USD&depth=50")
    require_status(book, {200}, "initial book")
    if not isinstance(book.json_body, dict) or not book.json_body.get("bids") or not book.json_body.get("asks"):
        raise AssertionError(f"market data should seed a two-sided book: {book.json_body}")
    await edge_cases()
    await order_burst()
    await read_burst()
    await ai_burst()
    await kill_switch_race()
    print("  ok: stress completed")


asyncio.run(main())
PY

echo "→ stress completed successfully"
