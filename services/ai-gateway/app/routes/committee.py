"""
app/routes/committee.py — LLM Research Committee endpoints.

Hosts two routes:

- ``POST /copilot/investigate`` — run the 4-agent committee
  (microstructure / risk / skeptic / experiment manager). If
  ``ANTHROPIC_API_KEY`` is set we call the real flow via
  :class:`ai.llm_agents.committee.Committee`; otherwise we return a canned
  4-message transcript and ``demo_mode: true`` so the UI works offline.

- ``GET /copilot/approvals`` — pending approval queue. Development runs keep
  an in-process queue so approve/reject changes are observable end to end.
"""

from __future__ import annotations

import logging
import threading
from datetime import datetime, timezone
from typing import Any

from fastapi import APIRouter, HTTPException, Query, status

from app.schemas import (
    ApprovalDecisionRequest,
    ApprovalDecisionResponse,
    ApprovalItem,
    ApprovalsResponse,
    CommitteeInvestigateRequest,
    CommitteeInvestigateResponse,
    TranscriptEntry,
)
from app.settings import get_settings

_log = logging.getLogger(__name__)

router = APIRouter(tags=["committee"])

_approval_lock = threading.Lock()
_approvals: dict[str, ApprovalItem] = {}
_approval_seq = 0
_approval_seeded = False


# =============================================================================
# POST /copilot/investigate
# =============================================================================


@router.post("/copilot/investigate", response_model=CommitteeInvestigateResponse)
def investigate(req: CommitteeInvestigateRequest) -> CommitteeInvestigateResponse:
    """
    Run the LLM committee on ``req.query``.

    Branches on whether real LLM credentials are configured:

    - **Live mode** (``ANTHROPIC_API_KEY`` set): instantiate ``Committee``
      with an :class:`AnthropicClient` and convert the resulting
      :class:`ResearchReport` into the contract shape.
    - **Demo mode** (default in dev): return a deterministic canned
      transcript with ``demo_mode=True``. The UI renders this identically
      to a real run so the rest of the stack can be exercised without
      paying for API calls.
    """
    settings = get_settings()
    if settings.demo_mode:
        response = _canned_response(req.query, demo_mode=True)
        _enqueue_experiment_approval(response.experiment_config)
        return response

    # Live path: import lazily so a broken transitive dep doesn't poison
    # the demo path (which is the common case during dev).
    try:
        from ai.llm_agents.committee import Committee, CommitteeConfig
        from ai.llm_agents.llm_client import AnthropicClient

        committee = Committee(
            llm=AnthropicClient(api_key=settings.anthropic_api_key),
            cfg=CommitteeConfig(enable_rebuttal_round=False),
        )
        report = committee.investigate(req.query)
        response = _report_to_response(report, demo_mode=False)
        _enqueue_experiment_approval(response.experiment_config)
        return response
    except Exception as exc:  # pragma: no cover — exercised only with a key
        _log.warning("live committee failed, returning demo transcript: %s", exc)
        response = _canned_response(req.query, demo_mode=True)
        _enqueue_experiment_approval(response.experiment_config)
        return response


# =============================================================================
# GET /copilot/approvals
# =============================================================================


@router.get("/copilot/approvals", response_model=ApprovalsResponse)
def approvals(limit: int = Query(default=20, ge=0, le=100)) -> ApprovalsResponse:
    """
    Approval queue snapshot.

    Development mode keeps approvals in process so the UI action buttons
    mutate visible state instead of rendering a static fixture.
    """
    _seed_initial_approval()
    with _approval_lock:
        pending = list(_approvals.values())[:limit]
    return ApprovalsResponse(pending=pending)


# =============================================================================
# POST /copilot/approvals/{approval_id}
# =============================================================================


@router.post("/copilot/approvals/{approval_id}", response_model=ApprovalDecisionResponse)
def decide_approval(
    approval_id: str,
    req: ApprovalDecisionRequest,
) -> ApprovalDecisionResponse:
    """
    Acknowledge a human approval decision.

    The local store is intentionally in-process, but decisions remove the
    item from the pending queue so the frontend exercises real state changes.
    """
    _seed_initial_approval()
    with _approval_lock:
        if approval_id not in _approvals:
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail=f"approval not found: {approval_id}",
            )
        del _approvals[approval_id]
    _log.info("approval decision: id=%s decision=%s actor=%s", approval_id, req.decision, req.actor)
    return ApprovalDecisionResponse(ok=True, id=approval_id, decision=req.decision)


# =============================================================================
# Helpers — canned demo response
# =============================================================================


def _canned_response(query: str, *, demo_mode: bool) -> CommitteeInvestigateResponse:
    """
    Return a deterministic 4-agent transcript answering ``query``.

    Confidence values are placeholders chosen to look reasonable in the UI.
    """
    ts = _now_iso()
    transcript = [
        TranscriptEntry(
            agent="microstructure_analyst",
            role="microstructure",
            content=(
                f"On the question \"{query[:200]}\": "
                "OFI was strongly positive in the relevant window; mid drift "
                "post-fill suggests adverse selection on top-of-book quotes. "
                "Recommend widening spread when |OFI| > 0.6 for >5 consecutive seconds."
            ),
            confidence=0.72,
            ts=ts,
        ),
        TranscriptEntry(
            agent="risk_officer",
            role="risk",
            content=(
                "{\"risk_assessment\": \"medium\", \"specific_risks\": ["
                "{\"name\": \"adverse_selection\", \"severity\": \"medium\", "
                "\"rationale\": \"recurring 12bps post-fill drift\"}], "
                "\"mitigations\": [\"shadow_mode_30min\", \"reduce_max_position_50pct\"], "
                "\"veto\": false}"
            ),
            confidence=0.65,
            ts=ts,
        ),
        TranscriptEntry(
            agent="skeptic",
            role="skeptic",
            content=(
                "Two concerns: (1) look-ahead bias if OFI used post-fill features; "
                "(2) regime dependence — the suggested band hasn't been validated "
                "outside the 2026-05 window. Recommend out-of-sample test on 2026-Q1."
            ),
            confidence=0.55,
            ts=ts,
        ),
        TranscriptEntry(
            agent="experiment_manager",
            role="experiment",
            content=(
                "{\"experiments\": [{\"experiment_id\": \"exp-ofi-widen-001\", "
                "\"kind\": \"replay\", \"rationale\": \"validate OFI-driven widen rule "
                "on held-out window\", "
                "\"params\": {\"symbol\": \"BTC-USD\", \"window\": \"2026-Q1\", "
                "\"param_overrides\": {\"ofi_threshold\": 0.6}}, "
                "\"baseline_comparisons\": [\"twap\", \"vwap\"], "
                "\"success_criteria\": [\"adverse_selection_bps < baseline\"], "
                "\"estimated_duration_seconds\": 600, "
                "\"shadow_mode\": true, \"human_approval_required\": true}]}"
            ),
            confidence=0.78,
            ts=ts,
        ),
    ]
    experiment_cfg: dict[str, Any] = {
        "experiment_id": "exp-ofi-widen-001",
        "kind": "replay",
        "shadow_mode": True,
        "human_approval_required": True,
    }
    return CommitteeInvestigateResponse(
        transcript=transcript,
        overall_confidence=0.68,
        experiment_config=experiment_cfg,
        demo_mode=demo_mode,
    )


def _seed_initial_approval() -> None:
    """Seed the local queue once so a fresh dev stack has a real pending item."""
    global _approval_seeded, _approval_seq
    with _approval_lock:
        if _approval_seeded:
            return
        _approval_seq = max(_approval_seq, 1)
        _approvals["approval-demo-001"] = ApprovalItem(
            id="approval-demo-001",
            requested_at=_now_iso(),
            agent="experiment_manager",
            action="shadow_deploy",
            payload={
                "experiment_id": "exp-shadow-rl-mm-v18",
                "kind": "shadow_deploy",
                "duration_minutes": 30,
            },
            risk_score=0.35,
        )
        _approval_seeded = True


def _enqueue_experiment_approval(experiment_config: dict[str, Any] | None) -> None:
    """Add a pending approval for a committee-proposed experiment."""
    if not experiment_config or not experiment_config.get("human_approval_required"):
        return
    global _approval_seq
    with _approval_lock:
        _approval_seq += 1
        approval_id = f"approval-exp-{_approval_seq:03d}"
        _approvals[approval_id] = ApprovalItem(
            id=approval_id,
            requested_at=_now_iso(),
            agent="experiment_manager",
            action=str(experiment_config.get("kind") or "experiment"),
            payload=experiment_config,
            risk_score=0.42,
        )


# =============================================================================
# Helpers — convert ResearchReport -> CommitteeInvestigateResponse
# =============================================================================


def _report_to_response(report: Any, *, demo_mode: bool) -> CommitteeInvestigateResponse:
    """
    Map :class:`ai.llm_agents.base.ResearchReport` into the UI contract.

    Confidence comes straight off the report. The ``experiment_config``
    field is the first parsed experiment block, if any.
    """
    transcript = [
        TranscriptEntry(
            agent=msg.role.value + "_agent",
            role=msg.role.value,
            content=msg.content,
            confidence=None,
            ts=msg.timestamp.isoformat() if hasattr(msg.timestamp, "isoformat") else _now_iso(),
        )
        for msg in report.full_transcript
    ]
    first_exp = report.next_experiments[0] if report.next_experiments else None
    return CommitteeInvestigateResponse(
        transcript=transcript,
        overall_confidence=float(report.confidence),
        experiment_config=first_exp,
        demo_mode=demo_mode,
    )


def _now_iso() -> str:
    """Return a UTC RFC3339 timestamp suitable for the UI."""
    return datetime.now(tz=timezone.utc).isoformat()
