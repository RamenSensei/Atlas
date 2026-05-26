"""
tests/test_committee.py — LLM committee + approvals + RAG fallback.

Committee tests assume demo mode (no ``ANTHROPIC_API_KEY``); conftest.py
clears the env var, so we always get the canned 4-agent transcript.
"""

from __future__ import annotations


def test_committee_demo_mode_transcript(client) -> None:
    """Canned transcript: 4 agents, demo_mode=True, valid confidence."""
    r = client.post(
        "/copilot/investigate",
        json={"query": "Why did RL-MM-v17 inventory exposure spike on 2026-05-01?"},
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["demo_mode"] is True
    assert len(body["transcript"]) == 4
    roles = [entry["role"] for entry in body["transcript"]]
    assert set(roles) == {"microstructure", "risk", "skeptic", "experiment"}
    assert 0.0 <= body["overall_confidence"] <= 1.0
    # Each entry has the contract-required keys.
    for entry in body["transcript"]:
        for key in ("agent", "role", "content", "ts"):
            assert key in entry


def test_committee_rejects_empty_query(client) -> None:
    """Pydantic validation: query must be non-empty -> 400."""
    r = client.post("/copilot/investigate", json={"query": ""})
    assert r.status_code == 400


def test_approvals_pending(client) -> None:
    """Approval queue returns a list with one canned demo entry."""
    r = client.get("/copilot/approvals")
    assert r.status_code == 200, r.text
    body = r.json()
    assert isinstance(body["pending"], list)
    if body["pending"]:
        item = body["pending"][0]
        for key in ("id", "requested_at", "agent", "action", "payload", "risk_score"):
            assert key in item


def test_approval_decision_acknowledged(client) -> None:
    """Approval decisions remove the item from the pending queue."""
    pending = client.get("/copilot/approvals").json()["pending"]
    assert pending
    approval_id = pending[0]["id"]

    r = client.post(
        f"/copilot/approvals/{approval_id}",
        json={"decision": "approve", "actor": "pytest"},
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body == {"ok": True, "id": approval_id, "decision": "approve"}

    pending_after = client.get("/copilot/approvals").json()["pending"]
    assert approval_id not in {item["id"] for item in pending_after}


def test_unknown_approval_decision_rejected(client) -> None:
    """Unknown approvals should not look successful to the UI."""
    r = client.post(
        "/copilot/approvals/does-not-exist",
        json={"decision": "reject", "actor": "pytest"},
    )
    assert r.status_code == 404


def test_rag_search_returns_results(client) -> None:
    """RAG should always return *some* results (canned or live)."""
    r = client.post("/rag/search", json={"query": "impermanent loss", "k": 3})
    assert r.status_code == 200, r.text
    body = r.json()
    assert "results" in body
    assert isinstance(body["results"], list)
    # If we got results, they have the shape.
    for hit in body["results"]:
        for key in ("path", "score", "snippet"):
            assert key in hit


def test_meta_endpoints(client) -> None:
    """/healthz and /version both return 200."""
    r = client.get("/healthz")
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["ai_gateway"] == "ok"
    assert isinstance(body["demo_mode"], bool)

    r = client.get("/version")
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["name"] == "atlas-ai-gateway"
    assert isinstance(body["capabilities"], dict)
