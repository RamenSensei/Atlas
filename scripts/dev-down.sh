#!/usr/bin/env bash
# Stop processes started by `make dev` (./scripts/dev-up.sh).

set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
DEV_DIR="$ROOT_DIR/.dev"

if [[ ! -d "$DEV_DIR" ]]; then
    echo "no .dev/ directory — nothing to stop"
    exit 0
fi

shopt -s nullglob
for pidfile in "$DEV_DIR"/*.pid; do
    name=$(basename "$pidfile" .pid)
    pid=$(<"$pidfile")
    if kill -0 "$pid" 2>/dev/null; then
        echo "→ stopping $name (pid $pid)"
        kill "$pid" 2>/dev/null || true
    fi
    rm -f "$pidfile"
done

echo "→ done"
