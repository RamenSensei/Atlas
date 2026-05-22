# Atlas-MARS AI Gateway

A thin FastAPI surface in front of the Atlas-MARS Python AI plane
(`ai/` modules: Web3 / game theory / LLM committee / RAG).

The Go control-plane is the single origin the UI hits; it proxies
`/api/v1/...` requests to this gateway, *without* the `/api/v1` prefix.
The exact JSON shapes are documented in
[`docs/api-contract.md`](../../docs/api-contract.md).

## What it exposes

| route                              | backed by                                   |
| ---------------------------------- | ------------------------------------------- |
| `POST /amm/v2/swap`                | `ai.web3.amm_py.ConstantProductPool`        |
| `POST /amm/v3/swap`                | Inline minimal virtual-reserve V3 swap      |
| `POST /lp/il`                      | Closed form `2*sqrt(r)/(1+r)-1`             |
| `POST /web3/arbitrage`             | `ai.web3.arbitrage.CexDexArbitrageur`       |
| `POST /web3/sandwich`              | `ai.web3.sandwich.SandwichAttacker`         |
| `POST /web3/batch_auction`         | `ai.web3.batch_auction.BatchAuction`        |
| `POST /games/regret_matching/play` | `ai.game_theory.regret_matching`            |
| `GET  /games/tournament/sample`    | canned PSRO sample                          |
| `POST /committee/investigate`      | `ai.llm_agents.committee.Committee`         |
| `GET  /committee/approvals`        | canned approval queue                       |
| `POST /rag/search`                 | `ai.rag.indexer.DocumentIndexer`            |
| `GET  /healthz` / `GET /version`   | meta                                        |

## Running

The service relies on `ai/` and shares its dependencies. Install both:

```bash
# 1. install the AI plane (the gateway imports from it)
cd <repo-root>
uv sync           # or: pip install -e .

# 2. install + run the gateway
cd services/ai-gateway
pip install -e .
atlas-ai-gateway   # listens on http://localhost:8000 by default
```

Or, from the repo root without installing:

```bash
PYTHONPATH=. python -m services.ai_gateway.app.main
```

(The hyphen in `ai-gateway` is replaced with an underscore for the module
form because Python identifiers cannot contain hyphens; the `app/` package
is the canonical entry point.)

## Configuration

Environment variables (see `app/settings.py`):

| name                        | default                          | description                |
| --------------------------- | -------------------------------- | -------------------------- |
| `AI_GATEWAY_HOST`           | `0.0.0.0`                        | bind host                  |
| `AI_GATEWAY_PORT`           | `8000`                           | bind port                  |
| `AI_GATEWAY_LOG_LEVEL`      | `INFO`                           | python logging level       |
| `AI_GATEWAY_CORS_ORIGINS`   | `http://localhost:5173,http://localhost:9091` | comma-separated origins |
| `ANTHROPIC_API_KEY`         | unset (demo mode)                | enables real committee     |

If `ANTHROPIC_API_KEY` is set the LLM committee endpoint hits the Claude
Messages API; otherwise it returns a canned 4-agent transcript and sets
`demo_mode: true` so the UI can render either path identically.

## Testing

```bash
cd services/ai-gateway
PYTHONPATH=../../:. python -m pytest tests/ -q
```

Tests use FastAPI's `TestClient` and never hit the network. They skip
anything depending on `torch`.
