#!/usr/bin/env bash
# Full-stack extreme verification for Atlas-MARS.
#
# This is intentionally heavier than scripts/e2e-local.sh and broader than
# scripts/stress-local.sh: it runs every product surface against a clean local
# stack, mixes valid and invalid boundary inputs, and then drives high
# concurrency through the same real HTTP/UI paths the application uses.

set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ -d /opt/homebrew/bin ]]; then
    export PATH="/opt/homebrew/bin:$PATH"
fi

DEV_DIR="$ROOT_DIR/.dev"
mkdir -p "$DEV_DIR"
STACK_LOG="$DEV_DIR/extreme-stack.log"
STACK_PID=""
REPLAY_EXTREME_LOG="$ROOT_DIR/data/replay/extreme-${BASHPID:-$$}.csv"

export COPYFILE_DISABLE="${COPYFILE_DISABLE:-1}"
export UV_LINK_MODE="${UV_LINK_MODE:-copy}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
export UV_PROJECT_ENVIRONMENT="${UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/venv}"
export AI_GATEWAY_UV_PROJECT_ENVIRONMENT="${AI_GATEWAY_UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/ai-gateway-venv}"
export EXTREME_ORDERS="${EXTREME_ORDERS:-6000}"
export EXTREME_CONCURRENCY="${EXTREME_CONCURRENCY:-256}"
export EXTREME_READS="${EXTREME_READS:-2000}"
export EXTREME_AI_REQUESTS="${EXTREME_AI_REQUESTS:-700}"
export EXTREME_INVALID_REQUESTS="${EXTREME_INVALID_REQUESTS:-700}"
export EXTREME_UI_LOOPS="${EXTREME_UI_LOOPS:-3}"
export EXTREME_NOFILE="${EXTREME_NOFILE:-8192}"

cleanup() {
    local code=$?
    if [[ -n "${STACK_PID:-}" ]] && kill -0 "$STACK_PID" 2>/dev/null; then
        kill "$STACK_PID" 2>/dev/null || true
        wait "$STACK_PID" 2>/dev/null || true
    fi
    ./scripts/dev-down.sh >/dev/null 2>&1 || true
    rm -f "$REPLAY_EXTREME_LOG"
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
    ulimit -n "$EXTREME_NOFILE" >/dev/null 2>&1 || true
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
    for _ in $(seq 1 120); do
        if curl --fail --silent --show-error --max-time 2 "$url" >/dev/null 2>&1; then
            echo "  ok: $label"
            return 0
        fi
        sleep 0.25
    done
    echo "timed out waiting for $label at $url" >&2
    echo "---- stack log ----" >&2
    tail -240 "$STACK_LOG" >&2 || true
    exit 1
}

echo "→ checking toolchain"
for cmd in cargo go npm uv curl python3; do
    require_cmd "$cmd"
done
raise_nofile

for port in 50051 9091 9092 9095 5173; do
    if port_open "$port"; then
        echo "port $port is already in use; stop the local stack before running extreme" >&2
        exit 1
    fi
done

mkdir -p "$ROOT_DIR/data/replay"
cat >"$REPLAY_EXTREME_LOG" <<'EOF'
ts,symbol,side,price,qty
2026-05-26T00:00:00Z,BTC-USD,buy,100.00,0.10
2026-05-26T00:00:01Z,BTC-USD,sell,100.10,0.05
2026-05-26T00:00:02Z,ETH-USD,buy,3000.00,1.00
EOF

echo "→ building runtime artifacts"
cargo build -p order-gateway >/dev/null
(cd services/control-plane && go build -o "$ROOT_DIR/bin/atlas-control-plane" ./cmd/server)
(cd ui && npm run build >/dev/null)

echo "→ starting local stack"
./scripts/dev-up.sh >"$STACK_LOG" 2>&1 &
STACK_PID=$!

wait_for_url "http://127.0.0.1:9095/healthz" "ai-gateway health"
wait_for_url "http://127.0.0.1:9091/healthz" "control-plane health"
wait_for_url "http://127.0.0.1:9092/metrics" "order-gateway metrics"
wait_for_url "http://127.0.0.1:5173/" "Vite UI"

echo "→ running backend boundary matrix and concurrency storms"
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
ORDERS = int(os.environ["EXTREME_ORDERS"])
CONCURRENCY = int(os.environ["EXTREME_CONCURRENCY"])
READS = int(os.environ["EXTREME_READS"])
AI_REQUESTS = int(os.environ["EXTREME_AI_REQUESTS"])
INVALID_REQUESTS = int(os.environ["EXTREME_INVALID_REQUESTS"])
RUN_ID = f"{int(time.time() * 1000)}"
CID = RUN_ID[-8:]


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
    timeout: float = 20.0,
) -> Response:
    start = time.perf_counter()
    reader, writer = await asyncio.wait_for(asyncio.open_connection(HOST, PORT), timeout=timeout)
    try:
        if raw_body is not None:
            payload = raw_body
        elif body is not None:
            payload = json.dumps(body, separators=(",", ":")).encode()
        else:
            payload = b""

        headers = [
            f"{method} {path} HTTP/1.1",
            f"Host: {HOST}:{PORT}",
            "Accept: application/json",
            "Connection: close",
        ]
        if payload:
            headers.append(f"Content-Length: {len(payload)}")
            headers.append("Content-Type: application/json")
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
        raise AssertionError(f"bad HTTP response for {method} {path}: {data[:160]!r}")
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


async def get(path: str) -> Response:
    return await request("GET", path)


async def post(path: str, body: Any) -> Response:
    return await request("POST", path, body)


async def delete(path: str) -> Response:
    return await request("DELETE", path)


def require_status(resp: Response, allowed: set[int], label: str) -> None:
    if resp.status not in allowed:
        snippet = resp.body[:300].decode(errors="replace")
        raise AssertionError(f"{label}: status {resp.status}, want {sorted(allowed)} body={snippet}")


def require_dict(resp: Response, label: str) -> dict[str, Any]:
    if not isinstance(resp.json_body, dict):
        raise AssertionError(f"{label}: response is not a JSON object: {resp.body[:200]!r}")
    return resp.json_body


def assert_finite(value: Any, label: str) -> None:
    if isinstance(value, bool) or value is None or isinstance(value, str):
        return
    if isinstance(value, (int, float)):
        if not math.isfinite(float(value)):
            raise AssertionError(f"{label}: non-finite number {value!r}")
        return
    if isinstance(value, list):
        for i, item in enumerate(value):
            assert_finite(item, f"{label}[{i}]")
        return
    if isinstance(value, dict):
        for key, item in value.items():
            assert_finite(item, f"{label}.{key}")


def percentile(values: list[float], pct: float) -> float:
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


async def bounded(name: str, jobs: Iterable[tuple[str, str, Any | None, bytes | None]], concurrency: int):
    sem = asyncio.Semaphore(concurrency)
    responses: list[Response] = []
    errors: list[str] = []

    async def run_one(job: tuple[str, str, Any | None, bytes | None]) -> None:
        method, path, body, raw_body = job
        async with sem:
            try:
                responses.append(await request(method, path, body, raw_body=raw_body))
            except Exception as exc:
                errors.append(f"{method} {path}: {exc}")

    started = time.perf_counter()
    await asyncio.gather(*(run_one(job) for job in jobs))
    elapsed = time.perf_counter() - started
    if errors:
        raise AssertionError(f"{name} transport errors ({len(errors)}):\n" + "\n".join(errors[:10]))
    return responses, elapsed


async def assert_ok_post(path: str, body: Any, label: str) -> dict[str, Any]:
    resp = await post(path, body)
    require_status(resp, {200}, label)
    obj = require_dict(resp, label)
    assert_finite(obj, label)
    return obj


async def assert_bad_post(path: str, body: Any, label: str, allowed: set[int] = {400}) -> None:
    resp = await post(path, body)
    require_status(resp, allowed, label)
    if resp.status >= 500:
        raise AssertionError(f"{label}: server error was not allowed")


async def trading_edges() -> None:
    await assert_ok_post("/api/v1/kill-switch", {"on": False, "actor": "extreme"}, "kill off")

    buy = await assert_ok_post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "limit",
        "tif": "gtc",
        "price": 123.45,
        "qty": 0.25,
        "client_order_id": f"x-rb-{CID}",
    }, "resting buy")
    if buy["status"] not in {"new", "partial_fill", "fill"}:
        raise AssertionError(f"unexpected buy status: {buy}")

    sell = await assert_ok_post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "sell",
        "type": "limit",
        "tif": "gtc",
        "price": 123.40,
        "qty": 0.10,
        "client_order_id": f"x-cs-{CID}",
    }, "crossing sell")
    if sell["status"] not in {"partial_fill", "fill"} or not sell.get("fills"):
        raise AssertionError(f"expected crossing fill, got {sell}")

    fills = require_dict(await get("/api/v1/fills/recent?limit=5"), "recent fills")
    if not fills.get("fills"):
        raise AssertionError(f"recent fills did not reflect real execution: {fills}")
    empty_fills = require_dict(await get("/api/v1/fills/recent?limit=0"), "recent fills limit 0")
    if empty_fills.get("fills") != []:
        raise AssertionError(f"limit=0 should return no fills: {empty_fills}")

    duplicate = {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "limit",
        "tif": "gtc",
        "price": 77.77,
        "qty": 0.001,
        "client_order_id": f"x-dup-{CID}",
    }
    await assert_ok_post("/api/v1/orders", duplicate, "duplicate first order")
    dup_second = await assert_ok_post("/api/v1/orders", duplicate, "duplicate second order")
    if dup_second.get("status") != "rejected":
        raise AssertionError(f"duplicate order was not rejected: {dup_second}")

    await assert_ok_post("/api/v1/kill-switch", {"on": True, "actor": "extreme"}, "kill on")
    blocked = await assert_ok_post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "limit",
        "tif": "gtc",
        "price": 88.88,
        "qty": 0.001,
        "client_order_id": f"x-kill-{CID}",
    }, "kill-switch blocked order")
    if blocked.get("status") != "rejected":
        raise AssertionError(f"kill switch did not reject order: {blocked}")
    rejections = require_dict(await get("/api/v1/risk/recent_rejections?limit=20"), "recent rejections")
    rule_ids = {r.get("rule_id") for r in rejections.get("rejections", [])}
    if "kill_switch" not in rule_ids and "duplicate_client_order_id" not in rule_ids:
        raise AssertionError(f"recent rejections did not reflect real rejects: {rejections}")
    empty_rejections = require_dict(await get("/api/v1/risk/recent_rejections?limit=0"), "recent rejections limit 0")
    if empty_rejections.get("rejections") != []:
        raise AssertionError(f"limit=0 should return no rejections: {empty_rejections}")
    await assert_ok_post("/api/v1/kill-switch", {"on": False, "actor": "extreme"}, "kill off again")

    await assert_ok_post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "sell",
        "type": "limit",
        "tif": "gtc",
        "price": 200.0,
        "qty": 0.01,
        "client_order_id": f"x-ra-{CID}",
    }, "resting ask")
    post_only = await assert_ok_post("/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": "buy",
        "type": "post-only",
        "tif": "gtc",
        "price": 201.0,
        "qty": 0.001,
        "client_order_id": f"x-po-{CID}",
    }, "post-only crossing")
    if post_only.get("status") != "rejected":
        raise AssertionError(f"post-only crossing was not rejected: {post_only}")

    invalid_cases = [
        ("malformed order JSON", await request("POST", "/api/v1/orders", raw_body=b'{"symbol":'), {400}),
        ("missing symbol", await post("/api/v1/orders", {"side": "buy", "type": "limit", "tif": "gtc", "price": 1, "qty": 0.001}), {400}),
        ("unsupported symbol", await post("/api/v1/orders", {"symbol": "ETH-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": 1, "qty": 0.001}), {400}),
        ("bad side", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "hold", "type": "limit", "tif": "gtc", "price": 1, "qty": 0.001}), {400}),
        ("bad order type", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "peg", "tif": "gtc", "price": 1, "qty": 0.001}), {400}),
        ("limit missing price", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "qty": 0.001}), {400}),
        ("zero quantity", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": 1, "qty": 0}), {400}),
        ("negative price", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": -1, "qty": 0.001}), {400}),
        ("NaN string quantity", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": 1, "qty": "NaN"}), {400}),
        ("infinite string price", await post("/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": "+Inf", "qty": 0.001}), {400}),
        ("cancel bad id", await delete("/api/v1/orders/not-hex"), {400}),
        ("cancel unknown id", await delete("/api/v1/orders/ffffffffffffffff"), {502}),
        ("unsupported book symbol", await get("/api/v1/book/snapshot?symbol=ETH-USD&depth=10"), {400}),
        ("bad book depth", await get("/api/v1/book/snapshot?symbol=BTC-USD&depth=0"), {400}),
        ("unsupported quant symbol", await get("/api/v1/quant/microstructure?symbol=ETH-USD&depth=10&qty=1"), {400}),
        ("unsupported quant universe symbol", await get("/api/v1/quant/universe?symbols=ETH-BTC&granularity=300"), {400}),
        ("quant bad side", await post("/api/v1/quant/execution-plan", {"symbol": "BTC-USD", "side": "hold", "qty": 1, "horizon_minutes": 10, "slices": 4, "max_participation_pct": 20, "urgency": "balanced"}), {400}),
        ("quant zero qty", await post("/api/v1/quant/execution-plan", {"symbol": "BTC-USD", "side": "buy", "qty": 0, "horizon_minutes": 10, "slices": 4, "max_participation_pct": 20, "urgency": "balanced"}), {400}),
    ]
    for label, resp, allowed in invalid_cases:
        require_status(resp, allowed, label)

    book = require_dict(await get("/api/v1/book/snapshot?symbol=BTC-USD&depth=5000"), "deep book")
    if book.get("symbol") != "BTC-USD" or not isinstance(book.get("bids"), list) or not isinstance(book.get("asks"), list):
        raise AssertionError(f"bad book snapshot shape: {book}")


async def replay_edges() -> None:
    logs = require_dict(await get("/api/v1/replay/logs"), "replay logs")
    candidates = [l for l in logs.get("logs", []) if str(l.get("name", "")).startswith("extreme-")]
    if not candidates:
        raise AssertionError(f"extreme replay fixture missing: {logs}")
    name = candidates[0]["name"]
    first = await assert_ok_post("/api/v1/replay/run", {"log_name": name}, "replay run")
    second = await assert_ok_post("/api/v1/replay/run", {"log_name": name}, "replay deterministic")
    if first["checksum"] != second["checksum"]:
        raise AssertionError(f"replay checksum is not deterministic: {first} vs {second}")
    if first["events_replayed"] < 2 or first["final_state"].get("source") != "local_file":
        raise AssertionError(f"replay did not reflect local file: {first}")
    partial = await assert_ok_post("/api/v1/replay/run", {"log_name": name, "end_seq": 1}, "replay partial")
    if partial["events_replayed"] != 1:
        raise AssertionError(f"replay end_seq not honored: {partial}")
    await assert_bad_post("/api/v1/replay/run", {"log_name": "../secrets.csv"}, "replay traversal")
    resp = await post("/api/v1/replay/run", {"log_name": "missing-extreme.csv"})
    require_status(resp, {404}, "missing replay log")
    require_status(await request("POST", "/api/v1/replay/run", raw_body=b'{"log_name":'), {400}, "malformed replay JSON")


async def ai_edges() -> None:
    valid_payloads = [
        ("/api/v1/amm/v2/swap", {"reserve_x": 1e18, "reserve_y": 1e18, "fee_bps": 0, "amount_in": 1e12, "side": "x_for_y"}, "AMM v2 huge zero fee"),
        ("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 10000, "amount_in": 1, "side": "y_for_x"}, "AMM v2 max fee"),
        ("/api/v1/amm/v3/swap", {"sqrt_p_x96": 2.0 ** 96, "liquidity": 1e9, "tick_current": 0, "tick_lower": -100, "tick_upper": 100, "fee_bps": 5, "amount_in": 100, "side": "x_for_y"}, "AMM v3 Q96"),
        ("/api/v1/amm/lp/il", {"price_t0": 100, "price_t1": 10000}, "LP IL extreme ratio"),
        ("/api/v1/web3/arbitrage", {"cex_bid": 1.20, "cex_ask": 0.80, "pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30}}, "arbitrage wide spread"),
        ("/api/v1/web3/sandwich", {"pool": {"reserve_x": 1e9, "reserve_y": 1e9, "fee_bps": 30}, "victim_dx": 1e6, "attacker_capital_x": 1e7}, "sandwich large pool"),
        ("/api/v1/web3/batch_auction", {"bids": [{"price": 100 + i * 0.01, "qty": 1} for i in range(120)], "asks": [{"price": 99 - i * 0.01, "qty": 1} for i in range(120)]}, "batch auction 240 orders"),
        ("/api/v1/quant/execution-plan", {"symbol": "BTC-USD", "side": "buy", "qty": 1.5, "horizon_minutes": 30, "slices": 12, "max_participation_pct": 15, "urgency": "balanced"}, "quant execution plan"),
        ("/api/v1/games/regret_matching/play", {"payoff_matrix": [[0, -1], [1, 0]], "steps": 200000, "opponent_strategy": "uniform"}, "regret max steps"),
        ("/api/v1/games/regret_matching/play", {"payoff_matrix": [[1, -1], [-1, 1]], "steps": 4000, "opponent_strategy": "best_response"}, "regret best response"),
        ("/api/v1/games/cournot/equilibrium", {"a": 1e9, "b": 1e3, "c": 10, "n_players": 500, "max_players": 500}, "Cournot max players"),
        ("/api/v1/rag/search", {"query": "deterministic replay risk engine market microstructure " * 20, "k": 50}, "RAG max k"),
        ("/api/v1/copilot/investigate", {"query": "x" * 4000}, "committee max query"),
        ("/api/v1/copilot/approvals/approval-demo-001", {"decision": "reject", "actor": "extreme", "reason": "edge verification"}, "approval reject"),
    ]
    for path, body, label in valid_payloads:
        await assert_ok_post(path, body, label)

    tournament = require_dict(await get("/api/v1/games/tournament/sample"), "tournament sample")
    if len(tournament.get("agents", [])) != 3:
        raise AssertionError(f"bad tournament sample: {tournament}")
    approvals = require_dict(await get("/api/v1/copilot/approvals?limit=100"), "approvals")
    if not approvals.get("pending"):
        raise AssertionError(f"approvals queue should be visible: {approvals}")

    invalids = [
        ("/api/v1/amm/v2/swap", {"reserve_x": 0, "reserve_y": 1000, "fee_bps": 30, "amount_in": 1, "side": "x_for_y"}, "AMM v2 zero reserve"),
        ("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 10001, "amount_in": 1, "side": "x_for_y"}, "AMM v2 bad fee"),
        ("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30, "amount_in": 1, "side": "sideways"}, "AMM v2 bad side"),
        ("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30, "amount_in": 1, "side": "x_for_y", "extra": 1}, "AMM v2 extra field"),
        ("/api/v1/amm/v3/swap", {"sqrt_p_x96": 1, "liquidity": 1000, "tick_current": 0, "tick_lower": 10, "tick_upper": 10, "fee_bps": 5, "amount_in": 1, "side": "x_for_y"}, "AMM v3 equal ticks"),
        ("/api/v1/amm/lp/il", {"price_t0": 0, "price_t1": 100}, "LP zero price"),
        ("/api/v1/web3/arbitrage", {"cex_bid": 1, "cex_ask": 1, "pool": {"reserve_x": -1, "reserve_y": 1000, "fee_bps": 30}}, "arb negative reserve"),
        ("/api/v1/web3/sandwich", {"pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30}, "victim_dx": 0, "attacker_capital_x": 10}, "sandwich zero victim"),
        ("/api/v1/web3/batch_auction", {"bids": [{"price": -1, "qty": 1}], "asks": []}, "batch negative price"),
        ("/api/v1/games/regret_matching/play", {"payoff_matrix": [[1], [1, 2]], "steps": 10}, "regret ragged matrix"),
        ("/api/v1/games/regret_matching/play", {"payoff_matrix": [[1]], "steps": 200001}, "regret too many steps"),
        ("/api/v1/games/cournot/equilibrium", {"a": 100, "b": 1, "c": 10, "n_players": 20, "max_players": 10}, "Cournot bad max players"),
        ("/api/v1/rag/search", {"query": "", "k": 1}, "RAG empty query"),
        ("/api/v1/rag/search", {"query": "x", "k": 51}, "RAG k too high"),
        ("/api/v1/copilot/investigate", {"query": "x" * 4001}, "committee query too long"),
        ("/api/v1/copilot/approvals/approval-demo-001", {"decision": "maybe", "actor": "extreme"}, "approval bad decision"),
    ]
    for path, body, label in invalids:
        await assert_bad_post(path, body, label)


def order_job(i: int) -> tuple[str, str, Any, None]:
    side = "buy" if i % 2 == 0 else "sell"
    return ("POST", "/api/v1/orders", {
        "symbol": "BTC-USD",
        "side": side,
        "type": "limit",
        "tif": "gtc",
        "price": 150.0,
        "qty": 0.001,
        "client_order_id": f"x-b-{CID}-{i}",
    }, None)


async def concurrency_storms() -> None:
    await assert_ok_post("/api/v1/kill-switch", {"on": False, "actor": "extreme-storm"}, "storm kill off")

    responses, elapsed = await bounded("order burst", (order_job(i) for i in range(ORDERS)), CONCURRENCY)
    bad = [r for r in responses if r.status != 200 or not isinstance(r.json_body, dict) or r.json_body.get("status") == "rejected"]
    if bad:
        sample = [(r.status, r.json_body, r.body[:180].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"order burst failures: {len(bad)} sample={sample}")
    report("order burst", responses, elapsed)

    read_paths = [
        "/healthz",
        "/api/v1/system/info",
        "/api/v1/metrics/summary",
        "/api/v1/risk/rules",
        "/api/v1/risk/recent_rejections?limit=500",
        "/api/v1/fills/recent?limit=500",
        "/api/v1/book/snapshot?symbol=BTC-USD&depth=500",
        "/api/v1/quant/microstructure?symbol=BTC-USD&depth=100&qty=0.1",
        "/api/v1/quant/research?symbol=BTC-USD&horizon=120",
        "/api/v1/quant/universe?symbols=BTC-USD,ETH-USD,SOL-USD,XRP-USD,DOGE-USD&granularity=300",
        "/api/v1/replay/logs",
        "/api/v1/games/tournament/sample",
        "/api/v1/copilot/approvals?limit=100",
    ]
    read_jobs = [("GET", read_paths[i % len(read_paths)], None, None) for i in range(READS)]
    responses, elapsed = await bounded("read burst", read_jobs, CONCURRENCY)
    bad = [r for r in responses if r.status != 200]
    if bad:
        sample = [(r.status, r.path, r.body[:180].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"read burst failures: {len(bad)} sample={sample}")
    report("read burst", responses, elapsed)

    ai_payloads = [
        ("/api/v1/amm/v2/swap", {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30, "amount_in": 1, "side": "x_for_y"}),
        ("/api/v1/amm/v3/swap", {"sqrt_p_x96": 1, "liquidity": 10000, "tick_current": 0, "tick_lower": -100, "tick_upper": 100, "fee_bps": 5, "amount_in": 2, "side": "y_for_x"}),
        ("/api/v1/amm/lp/il", {"price_t0": 100, "price_t1": 125}),
        ("/api/v1/web3/arbitrage", {"cex_bid": 1.05, "cex_ask": 1.02, "pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30}}),
        ("/api/v1/web3/sandwich", {"pool": {"reserve_x": 1000, "reserve_y": 1000, "fee_bps": 30}, "victim_dx": 10, "attacker_capital_x": 40}),
        ("/api/v1/web3/batch_auction", {"bids": [{"price": 101, "qty": 1}], "asks": [{"price": 99, "qty": 1}]}),
        ("/api/v1/quant/execution-plan", {"symbol": "BTC-USD", "side": "sell", "qty": 0.2, "horizon_minutes": 15, "slices": 5, "max_participation_pct": 20, "urgency": "urgent"}),
        ("/api/v1/games/regret_matching/play", {"payoff_matrix": [[1, -1], [-1, 1]], "steps": 80}),
        ("/api/v1/rag/search", {"query": "stress test market microstructure", "k": 2}),
    ]
    ai_jobs = [("POST", *ai_payloads[i % len(ai_payloads)], None) for i in range(AI_REQUESTS)]
    responses, elapsed = await bounded("AI/Web3/game/RAG burst", ai_jobs, min(CONCURRENCY, 96))
    bad = [r for r in responses if r.status != 200]
    if bad:
        sample = [(r.status, r.path, r.body[:180].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"AI/Web3/game/RAG burst failures: {len(bad)} sample={sample}")
    report("AI/Web3/game/RAG burst", responses, elapsed)

    invalid_payloads: list[tuple[str, str, Any | None, bytes | None]] = [
        ("POST", "/api/v1/orders", None, b'{"symbol":'),
        ("POST", "/api/v1/orders", {"symbol": "BTC-USD", "side": "buy", "type": "limit", "tif": "gtc", "price": -1, "qty": 1}, None),
        ("POST", "/api/v1/amm/v2/swap", {"reserve_x": 0, "reserve_y": 1, "fee_bps": 30, "amount_in": 1, "side": "x_for_y"}, None),
        ("POST", "/api/v1/games/regret_matching/play", {"payoff_matrix": [[1], [1, 2]], "steps": 10}, None),
        ("POST", "/api/v1/rag/search", {"query": "", "k": 1}, None),
    ]
    invalid_jobs = [invalid_payloads[i % len(invalid_payloads)] for i in range(INVALID_REQUESTS)]
    responses, elapsed = await bounded("invalid-input burst", invalid_jobs, min(CONCURRENCY, 160))
    bad = [r for r in responses if r.status < 400 or r.status >= 500]
    if bad:
        sample = [(r.status, r.path, r.body[:180].decode(errors="replace")) for r in bad[:8]]
        raise AssertionError(f"invalid-input burst leaked success/5xx: {len(bad)} sample={sample}")
    report("invalid-input burst", responses, elapsed)

    metrics = require_dict(await get("/api/v1/metrics/summary"), "metrics after storm")
    if metrics.get("source") != "live" or metrics.get("orders_total", 0) < ORDERS:
        raise AssertionError(f"metrics not live or missing orders after storm: {metrics}")


async def main() -> None:
    print(
        "  config: "
        f"orders={ORDERS}, concurrency={CONCURRENCY}, reads={READS}, "
        f"ai_requests={AI_REQUESTS}, invalid_requests={INVALID_REQUESTS}"
    )
    health = require_dict(await get("/healthz"), "health")
    if health.get("control_plane") != "ok" or health.get("gateway") != "ok" or health.get("ai_gateway") != "ok":
        raise AssertionError(f"stack not healthy: {health}")
    system = require_dict(await get("/api/v1/system/info"), "system info")
    services = {svc.get("name"): svc for svc in system.get("services", [])}
    if services.get("order-gateway", {}).get("address") != "127.0.0.1:50051":
        raise AssertionError(f"system info is not bound to live local gateway: {system}")
    metrics = require_dict(await get("/api/v1/metrics/summary"), "initial metrics")
    if metrics.get("source") != "live":
        raise AssertionError(f"fresh metrics must be live, not demo: {metrics}")
    if not metrics.get("market_data_connected") or metrics.get("market_data_events_total", 0) <= 0:
        raise AssertionError(f"market data should be connected before extreme run: {metrics}")
    book = require_dict(await get("/api/v1/book/snapshot?symbol=BTC-USD&depth=50"), "initial market data book")
    if not book.get("bids") or not book.get("asks"):
        raise AssertionError(f"market data should seed a two-sided book: {book}")

    await trading_edges()
    print("  ok: trading/risk/fills boundary matrix")
    await replay_edges()
    print("  ok: replay boundary matrix")
    await ai_edges()
    print("  ok: AMM/Web3/game/copilot/RAG boundary matrix")
    await concurrency_storms()
    print("  ok: backend extreme completed")


asyncio.run(main())
PY

CHROME_BIN="${CHROME_BIN:-}"
if [[ -z "$CHROME_BIN" && -x "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" ]]; then
    CHROME_BIN="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
fi

if [[ -n "$CHROME_BIN" ]]; then
    echo "→ running frontend high-frequency click test"
    CHROME_DEBUG_PORT="${CHROME_DEBUG_PORT:-$(python3 - <<'PY'
import socket

with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
    sock.bind(("127.0.0.1", 0))
    print(sock.getsockname()[1])
PY
)}"
    CHROME_BIN="$CHROME_BIN" CHROME_DEBUG_PORT="$CHROME_DEBUG_PORT" EXTREME_UI_LOOPS="$EXTREME_UI_LOOPS" node <<'NODE'
const { spawn } = await import('node:child_process');
const fs = await import('node:fs/promises');
const path = await import('node:path');

const chromePath = process.env.CHROME_BIN;
const port = Number(process.env.CHROME_DEBUG_PORT);
const loops = Number(process.env.EXTREME_UI_LOOPS || '3');
const userDataDir = path.resolve('.dev/chrome-extreme');
let chrome;

async function waitJson(url) {
  for (let i = 0; i < 100; i += 1) {
    try {
      const response = await fetch(url);
      if (response.ok) return await response.json();
    } catch {}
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
  function markResponses() {
    return cdp.responses.length;
  }
  async function waitForResponse(pathName, label, since) {
    const deadline = Date.now() + 15000;
    while (Date.now() < deadline) {
      const response = cdp.responses
        .slice(since)
        .find((r) => r.url.includes(pathName) && r.status >= 200 && r.status < 400);
      if (response) return response;
      await delay(150);
    }
    const seen = cdp.responses.slice(since).map((r) => `${r.status} ${r.url}`).join('\n');
    throw new Error(`timed out waiting for ${label} response (${pathName}); seen:\n${seen}`);
  }
  async function apiJson(method, pathName, body) {
    const response = await fetch(`http://127.0.0.1:9091${pathName}`, {
      method,
      headers: body ? { 'Content-Type': 'application/json' } : undefined,
      body: body ? JSON.stringify(body) : undefined,
    });
    const text = await response.text();
    const parsed = text ? JSON.parse(text) : null;
    if (!response.ok) throw new Error(`${method} ${pathName} -> ${response.status}: ${text}`);
    return parsed;
  }
  function assertNoBrowserErrors(label) {
    if (cdp.issues.length > 0) {
      throw new Error(`${label} browser errors:\n${cdp.issues.join('\n')}`);
    }
  }

  const navTargets = [
    ['nav-dashboard', '/', 'Risk posture'],
    ['nav-trading', '/trading', 'Place order'],
    ['nav-risk', '/risk', 'Pre-trade rules'],
    ['nav-replay', '/replay', 'Replay logs'],
    ['nav-amm', '/amm', 'Bonding curve'],
    ['nav-mev', '/mev', 'Opportunity'],
    ['nav-game-theory', '/games', 'Regret matching'],
    ['nav-copilot', '/copilot', 'Pending approvals'],
    ['nav-about', '/about', 'System diagram'],
  ];

  await waitForText('Dashboard');
  for (let round = 0; round < loops; round += 1) {
    for (const [testId, route, expected] of navTargets) {
      cdp.issues.length = 0;
      await click(tid(testId), testId);
      await waitForExpression(`window.location.pathname === ${JSON.stringify(route)}`, `route ${route}`);
      await waitForText(expected);
      assertNoBrowserErrors(route);
    }
    await click(tid('theme-toggle'), 'theme toggle');
    await click(tid('sidebar-toggle'), 'sidebar toggle');
    await click(tid('sidebar-toggle'), 'sidebar toggle reset');
  }

  await apiJson('POST', '/api/v1/kill-switch', { on: false, actor: 'extreme-ui' });
  await click(tid('nav-trading'), 'nav trading');
  await waitForText('Place order');
  await fill(tid('order-price'), '166.66', 'order price');
  await fill(tid('order-qty'), '0', 'invalid order quantity');
  const disabled = await evaluate(`document.querySelector(${JSON.stringify(tid('order-submit'))})?.matches(':disabled')`);
  if (!disabled) throw new Error('invalid zero-quantity order did not disable submit');
  for (let i = 0; i < loops + 2; i += 1) {
    await fill(tid('order-price'), String(166.66 + i), 'order price');
    await fill(tid('order-qty'), '0.002', 'order quantity');
    await fill(tid('order-cid'), `ui-${String(Date.now()).slice(-8)}-${i}`, 'client id');
    const since = markResponses();
    await click(tid('order-submit'), 'submit order');
    await waitForResponse('/api/v1/orders', 'UI order submit', since);
  }
  await click(tid('trading-tab-mine'), 'submitted tab');
  await waitForText('BUY');
  await click(tid('clear-submitted-orders'), 'clear submitted orders');

  await click(tid('nav-risk'), 'nav risk');
  await waitForText('Kill switch is');
  await fill(tid('risk-actor'), 'extreme-ui@local', 'risk actor');
  for (let i = 0; i < 2; i += 1) {
    let since = markResponses();
    await click(tid('risk-kill-toggle'), 'risk toggle');
    await click(tid('risk-apply'), 'risk apply');
    await waitForResponse('/api/v1/kill-switch', 'risk apply', since);
  }

  await click(tid('nav-replay'), 'nav replay');
  await waitForText('Replay logs');
  await waitForExpression(`document.querySelectorAll(${JSON.stringify(tid('replay-log-row'))}).length > 0`, 'replay rows');
  await click(tid('replay-log-row'), 'replay row');
  let since = markResponses();
  await click(tid('replay-run'), 'replay run');
  await waitForResponse('/api/v1/replay/run', 'replay run', since);
  await waitForText('Checksum');

  await click(tid('nav-amm'), 'nav amm');
  for (let i = 0; i < loops; i += 1) {
    since = markResponses();
    await click(tid('amm-v2-simulate'), 'AMM v2 simulate');
    await waitForResponse('/api/v1/amm/v2/swap', 'AMM v2', since);
    await click(tid('amm-tab-v3'), 'AMM v3 tab');
    since = markResponses();
    await click(tid('amm-v3-simulate'), 'AMM v3 simulate');
    await waitForResponse('/api/v1/amm/v3/swap', 'AMM v3', since);
    await click(tid('amm-tab-lp'), 'AMM LP tab');
    since = markResponses();
    await click(tid('amm-lp-compute'), 'AMM LP');
    await waitForResponse('/api/v1/amm/lp/il', 'AMM LP', since);
    await click(tid('amm-tab-v2'), 'AMM v2 tab');
  }

  await click(tid('nav-mev'), 'nav MEV');
  for (let i = 0; i < loops; i += 1) {
    since = markResponses();
    await click(tid('mev-arb-scan'), 'arb scan');
    await waitForResponse('/api/v1/web3/arbitrage', 'arb scan', since);
    await click(tid('mev-tab-sandwich'), 'sandwich tab');
    since = markResponses();
    await click(tid('mev-sandwich-simulate'), 'sandwich simulate');
    await waitForResponse('/api/v1/web3/sandwich', 'sandwich simulate', since);
    await click(tid('mev-tab-batch'), 'batch tab');
    await click(tid('mev-add-bid'), 'add bid');
    await click(tid('mev-add-ask'), 'add ask');
    since = markResponses();
    await click(tid('mev-batch-match'), 'batch match');
    await waitForResponse('/api/v1/web3/batch_auction', 'batch match', since);
    await click(tid('mev-tab-arb'), 'arb tab');
  }

  await click(tid('nav-game-theory'), 'nav games');
  await waitForText('Quant research curves');
  await waitForText('Callback / drawdown');
  since = markResponses();
  await click(tid('quant-research-refresh'), 'refresh quant research');
  await waitForResponse('/api/v1/quant/research', 'quant research', since);
  for (let i = 0; i < loops; i += 1) {
    since = markResponses();
    await click(tid('games-regret-run'), 'run regret');
    await waitForResponse('/api/v1/games/regret_matching/play', 'regret', since);
  }

  await click(tid('nav-copilot'), 'nav copilot');
  await fill(tid('copilot-query'), 'Extreme UI click test for latency, replay, and risk anomalies.', 'copilot query');
  since = markResponses();
  await click(tid('copilot-investigate'), 'investigate');
  await waitForResponse('/api/v1/copilot/investigate', 'investigate', since);
  await waitForText('Committee transcript');
  if (await evaluate(`document.querySelectorAll(${JSON.stringify(tid('approval-reject'))}).length > 0`)) {
    since = markResponses();
    await click(tid('approval-reject'), 'reject approval');
    await waitForResponse('/api/v1/copilot/approvals/', 'approval reject', since);
  }

  assertNoBrowserErrors('frontend extreme clicks');
  const screenshot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    captureBeyondViewport: false,
  });
  await fs.writeFile('.dev/extreme-ui.png', Buffer.from(screenshot.data, 'base64'));
  cdp.close();
  console.log('  ok: frontend high-frequency click test passed');
}

try {
  await main();
} finally {
  if (chrome) chrome.kill();
}
NODE
else
    echo "  skip: Chrome not found; backend/UI entrypoint extreme already passed"
fi

echo "→ extreme verification completed successfully"
