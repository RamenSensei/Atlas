"""
app/routes/meta.py — health & version endpoints.

These are intentionally cheap: no DB lookups, no LLM calls. The control-plane
hits ``/healthz`` from its own ``/healthz`` aggregator, so any latency
contributes to the user-visible UI startup.
"""

from __future__ import annotations

from fastapi import APIRouter

from app import __version__
from app.schemas import HealthResponse, VersionResponse
from app.settings import get_settings

router = APIRouter(tags=["meta"])


# =============================================================================
# /healthz
# =============================================================================


@router.get("/healthz", response_model=HealthResponse)
def healthz() -> HealthResponse:
    """
    Liveness probe.

    Returns ``ok`` unconditionally. ``demo_mode`` is included so the
    aggregator can surface whether real LLM credentials are wired up.
    """
    s = get_settings()
    return HealthResponse(ai_gateway="ok", demo_mode=s.demo_mode)


# =============================================================================
# /version
# =============================================================================


@router.get("/version", response_model=VersionResponse)
def version() -> VersionResponse:
    """
    Service version + dependency capability flags.

    ``capabilities`` reports which optional sub-systems imported cleanly
    so the UI can render features conditionally without a separate probe.
    """
    return VersionResponse(
        name="atlas-ai-gateway",
        version=__version__,
        capabilities=_capability_probe(),
    )


# =============================================================================
# Helpers
# =============================================================================


def _capability_probe() -> dict[str, bool]:
    """
    Test-imports each ``ai/*`` subpackage and reports which are reachable.

    Used by the UI to gate features (e.g. hide the committee tab if the LLM
    plane is broken). Failures are swallowed; we only want a boolean.
    """
    capabilities: dict[str, bool] = {}
    for name, mod in (
        ("amm", "ai.web3.amm_py"),
        ("arbitrage", "ai.web3.arbitrage"),
        ("sandwich", "ai.web3.sandwich"),
        ("batch_auction", "ai.web3.batch_auction"),
        ("regret_matching", "ai.game_theory.regret_matching"),
        ("psro", "ai.game_theory.psro"),
        ("committee", "ai.llm_agents.committee"),
        ("rag", "ai.rag.indexer"),
    ):
        try:
            __import__(mod)
            capabilities[name] = True
        except Exception:
            capabilities[name] = False
    capabilities["llm_live"] = not get_settings().demo_mode
    return capabilities
