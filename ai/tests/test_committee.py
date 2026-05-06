"""tests/test_committee.py - End-to-end LLM committee flow tests (with mock LLM)."""

from __future__ import annotations

from ai.llm_agents.committee import Committee, CommitteeConfig
from ai.llm_agents.llm_client import LLMResponse, MockLLMClient
from ai.llm_agents.tools import default_tool_registry
from ai.rag.retriever import Retriever
from ai.rag.store import InMemoryVectorStore


def _five_agent_responses() -> list[LLMResponse]:
    """Five responses: micro / risk / skeptic / micro-rebut / experiment-mgr."""
    return [
        LLMResponse(content="Microstructure: OFI dropped to 0.12 at 10:31"),
        LLMResponse(content='{"risk_assessment": "medium", "veto": false}'),
        LLMResponse(content='{"objections": [{"flaw": "small sample"}]}'),
        LLMResponse(content="Microstructure rebuttal: addressed."),
        LLMResponse(
            content='{"experiments": [{"experiment_id": "exp-1", "kind": "replay", '
                    '"shadow_mode": true, "human_approval_required": true}]}'
        ),
    ]


def test_committee_full_flow_no_veto() -> None:
    m = MockLLMClient(responses=_five_agent_responses())
    c = Committee(llm=m, tools=default_tool_registry())
    report = c.investigate("Why did inventory spike?")
    # All five agents should fire.
    assert len(report.full_transcript) == 5
    assert report.confidence > 0.5
    # Experiment config should parse.
    assert len(report.next_experiments) == 1
    assert report.next_experiments[0]["experiment_id"] == "exp-1"


def test_committee_risk_veto_halts() -> None:
    """Risk veto -> halt immediately; skeptic / experiment must not run."""
    m = MockLLMClient(responses=[
        LLMResponse(content="Microstructure analysis"),
        LLMResponse(content='{"risk_assessment": "critical", "veto": true}'),
        # These must not be called.
        LLMResponse(content="should not be called"),
    ])
    c = Committee(llm=m, tools=default_tool_registry())
    report = c.investigate("dangerous query")
    # Only two transcript entries (micro + risk).
    assert len(report.full_transcript) == 2
    # Confidence forced to 0 by the veto.
    assert report.confidence == 0.0


def test_committee_with_rag() -> None:
    """When RAG is wired in, context should be injected into the system prompt."""
    store = InMemoryVectorStore()
    store.fit_and_index([
        ("doc1", "RL-MM-v17 had inventory spike due to quote skew", {"path": "doc1"}),
        ("doc2", "AS spread formula uses gamma and sigma squared", {"path": "doc2"}),
    ])
    retriever = Retriever(store)

    m = MockLLMClient(responses=_five_agent_responses())
    c = Committee(llm=m, tools=default_tool_registry(), retriever=retriever)
    report = c.investigate("Why did inventory spike?")

    # The first transcript entry (microstructure) should carry cited_sources.
    assert report.full_transcript[0].cited_sources
    # The mock LLM's first system prompt should include RAG context.
    first_call_msgs = m.history[0][0]
    system_content = next(m.content for m in first_call_msgs if m.role == "system")
    assert "doc1" in system_content or "doc2" in system_content


def test_detect_veto_strict_json() -> None:
    assert Committee._detect_veto('{"veto": true}') is True
    assert Committee._detect_veto('{"veto": false}') is False
    assert Committee._detect_veto("no veto necessary") is False
    assert Committee._detect_veto("not vetoed") is False
    assert Committee._detect_veto("VETO this trade") is True


def test_committee_disable_rebuttal() -> None:
    cfg = CommitteeConfig(enable_rebuttal_round=False)
    m = MockLLMClient(responses=[
        LLMResponse(content="micro"),
        LLMResponse(content='{"veto": false}'),
        LLMResponse(content="skeptic"),
        # No rebuttal -> straight to experiment.
        LLMResponse(content='{"experiments": []}'),
    ])
    c = Committee(llm=m, tools=default_tool_registry(), cfg=cfg)
    report = c.investigate("q")
    # Four entries (no rebuttal).
    assert len(report.full_transcript) == 4
