#!/usr/bin/env bash
# Start the entire Atlas-MARS local stack and tail combined logs.
# Children are killed when this script exits (Ctrl+C or `make dev-stop`).

set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DEV_DIR="$ROOT_DIR/.dev"
mkdir -p "$DEV_DIR"

UV_PROJECT_ENVIRONMENT="${UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/venv}"
AI_GATEWAY_UV_PROJECT_ENVIRONMENT="${AI_GATEWAY_UV_PROJECT_ENVIRONMENT:-$HOME/.cache/atlas-mars/ai-gateway-venv}"
export COPYFILE_DISABLE="${COPYFILE_DISABLE:-1}"
export UV_LINK_MODE="${UV_LINK_MODE:-copy}"

PIDS=()

cleanup() {
    echo
    echo "→ stopping atlas-mars local stack"
    for pid in "${PIDS[@]:-}"; do
        if kill -0 "$pid" 2>/dev/null; then
            kill "$pid" 2>/dev/null || true
        fi
    done
    rm -f "$DEV_DIR"/*.pid
    exit 0
}
trap cleanup INT TERM EXIT

start() {
    local name=$1; shift
    local log="$DEV_DIR/$name.log"
    echo "→ $name (log: $log)"
    "$@" >"$log" 2>&1 &
    local pid=$!
    echo "$pid" > "$DEV_DIR/$name.pid"
    PIDS+=("$pid")
}

# 1. Rust order-gateway
if [[ -x "$ROOT_DIR/target/release/order-gateway" ]]; then
    GATEWAY_BIN="$ROOT_DIR/target/release/order-gateway"
elif [[ -x "$ROOT_DIR/target/debug/order-gateway" ]]; then
    GATEWAY_BIN="$ROOT_DIR/target/debug/order-gateway"
else
    echo "  Building order-gateway (debug)..."
    cargo build -p order-gateway >/dev/null
    GATEWAY_BIN="$ROOT_DIR/target/debug/order-gateway"
fi
start order-gateway "$GATEWAY_BIN" --addr 127.0.0.1:50051

# 2. ai-gateway (Python)
if [[ -d "$ROOT_DIR/services/ai-gateway" ]]; then
    if command -v uv >/dev/null 2>&1; then
        start ai-gateway env UV_PROJECT_ENVIRONMENT="$AI_GATEWAY_UV_PROJECT_ENVIRONMENT" \
            uv --project services/ai-gateway run uvicorn app.main:app \
            --host 127.0.0.1 --port 9095
    else
        start ai-gateway python3 -m uvicorn app.main:app \
            --host 127.0.0.1 --port 9095 --app-dir services/ai-gateway
    fi
fi

# Give backends a moment to bind their ports.
sleep 1

# 3. Go control-plane
if [[ -x "$ROOT_DIR/bin/atlas-control-plane" ]]; then
    CP_BIN="$ROOT_DIR/bin/atlas-control-plane"
else
    echo "  Building control-plane..."
    ( cd services/control-plane && go build -o "$ROOT_DIR/bin/atlas-control-plane" ./cmd/server )
    CP_BIN="$ROOT_DIR/bin/atlas-control-plane"
fi
start control-plane "$CP_BIN" \
    --addr=:9091 \
    --gateway=127.0.0.1:50051 \
    --ai-gateway-url=http://127.0.0.1:9095 \
    --metrics-url=http://127.0.0.1:9092/metrics \
    --ui-dist="$ROOT_DIR/ui/dist"

# 4. Vite UI
if [[ -d "$ROOT_DIR/ui" ]]; then
    if [[ ! -d "$ROOT_DIR/ui/node_modules" ]]; then
        echo "  Installing UI dependencies..."
        ( cd ui && npm install >/dev/null )
    fi
    start ui-dev bash -c "cd ui && npm run dev -- --host 127.0.0.1"
fi

echo
echo "→ stack is up:"
echo "    order-gateway   127.0.0.1:50051   (gRPC)"
echo "    ai-gateway      127.0.0.1:9095    (FastAPI)"
echo "    control-plane   127.0.0.1:9091    (HTTP aggregator)"
echo "    ui              127.0.0.1:5173    (Vite dev server)"
echo
echo "→ Tailing combined logs (Ctrl+C to stop everything)"
echo

# Tail every log, prefixed with the service name.
tail -n0 -F "$DEV_DIR"/*.log | awk -v dir="$DEV_DIR/" '
{
    if (match($0, /==> /)) next
    if (FILENAME) name=FILENAME
    # filename only available when -F prints "==> file <==" headers
    print $0
}
' &
PIDS+=($!)

wait
