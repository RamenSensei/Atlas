"""
ai/llm_agents/base.py - Core types for LLM agents.

Defines:
- AgentRole: per-role enum (microstructure / risk / skeptic / experiment)
- AgentMessage: a single utterance exchanged between agents
- ResearchReport: structured output produced by the committee
- BaseAgent: shared abstract base (LLM call + tool-calling loop)

Design principles:
- LLM outputs MUST be structured (JSON-schema constrained); never free text.
- Every LLM call is recorded in the audit log (full prompt + response + cost).
- LLMs never trade directly; they only emit report / hypothesis / experiment_config.
"""

from __future__ import annotations

from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from datetime import datetime
from enum import StrEnum
from typing import Any

from ai.llm_agents.llm_client import LLMClient, LLMMessage, LLMResponse
from ai.llm_agents.tools import ToolCall, ToolRegistry, ToolResult


# =============================================================================
# AgentRole enum
# =============================================================================


class AgentRole(StrEnum):
    """Agent role enum. Subclasses ``str`` so JSON serializes to "microstructure" etc."""

    MICROSTRUCTURE = "microstructure"
    RISK = "risk"
    SKEPTIC = "skeptic"
    EXPERIMENT = "experiment"
    USER = "user"
    ORCHESTRATOR = "orchestrator"


# =============================================================================
# AgentMessage - a single utterance inside the committee
# =============================================================================


@dataclass
class AgentMessage:
    """
    A single agent utterance.

    role: speaker
    content: text content
    tool_calls: tool calls emitted with this turn (optional)
    cited_sources: RAG documents referenced (optional)
    """

    role: AgentRole
    content: str
    tool_calls: list[ToolCall] = field(default_factory=list)
    cited_sources: list[str] = field(default_factory=list)
    timestamp: datetime = field(default_factory=datetime.utcnow)

    def to_dict(self) -> dict[str, Any]:
        return {
            "role": self.role.value,
            "content": self.content,
            "tool_calls": [tc.to_dict() for tc in self.tool_calls],
            "cited_sources": list(self.cited_sources),
            "timestamp": self.timestamp.isoformat(),
        }


# =============================================================================
# ResearchReport - committee final output
# =============================================================================


@dataclass
class ResearchReport:
    """
    A full research report.

    This is the structured artifact produced by the LLM committee instead of
    free text:
    - free text cannot drive dashboards or auto-trigger experiments
    - structured output is auditable and traceable
    """

    query: str
    """The user's original question."""

    hypothesis: list[str]
    """Proposed hypotheses (multiple allowed, may be in parallel)."""

    evidence: list[dict[str, Any]]
    """Evidence items; each has 'claim' + 'sources' (RAG / tool result refs)."""

    risk_warnings: list[str]
    """Warnings raised by the risk officer."""

    skeptic_objections: list[str]
    """Objections raised by the skeptic agent."""

    next_experiments: list[dict[str, Any]]
    """Experiment configs produced by the experiment manager."""

    confidence: float
    """Committee aggregate confidence in [0, 1]."""

    full_transcript: list[AgentMessage] = field(default_factory=list)
    """Full transcript (for audit)."""

    generated_at: datetime = field(default_factory=datetime.utcnow)

    def to_dict(self) -> dict[str, Any]:
        return {
            "query": self.query,
            "hypothesis": self.hypothesis,
            "evidence": self.evidence,
            "risk_warnings": self.risk_warnings,
            "skeptic_objections": self.skeptic_objections,
            "next_experiments": self.next_experiments,
            "confidence": self.confidence,
            "transcript": [m.to_dict() for m in self.full_transcript],
            "generated_at": self.generated_at.isoformat(),
        }


# =============================================================================
# BaseAgent - shared base for all four roles
# =============================================================================


@dataclass
class BaseAgent(ABC):
    """
    Base class for every LLM role. Provides:
    - LLM invocation (with tool calling)
    - tool call -> structured result
    - multi-turn conversation state

    Subclasses implement ``system_prompt`` and ``parse_output``.
    """

    role: AgentRole
    llm: LLMClient
    tool_registry: ToolRegistry | None = None
    rag_context: list[str] = field(default_factory=list)
    """RAG context to inject into the system prompt."""

    @abstractmethod
    def system_prompt(self) -> str:
        """Role-specific system prompt (defines persona and output schema)."""

    @abstractmethod
    def parse_output(self, response: LLMResponse) -> AgentMessage:
        """Convert the raw LLM output into a structured AgentMessage."""

    def think(
        self,
        user_query: str,
        prior_messages: list[AgentMessage] | None = None,
    ) -> AgentMessage:
        """
        Given a user query plus history, emit one utterance from this agent.

        1. Build messages = [system, prior..., user_query].
        2. Call the LLM (with tool calling).
        3. If tool calls arrive -> execute -> append results -> call again
           (loop until no more tool calls).
        4. ``parse_output`` converts to AgentMessage.
        """
        messages: list[LLMMessage] = []

        # 1) system prompt + RAG context
        system_content = self.system_prompt()
        if self.rag_context:
            system_content += (
                "\n\nRelevant context retrieved from knowledge base:\n"
                + "\n---\n".join(self.rag_context)
            )
        messages.append(LLMMessage(role="system", content=system_content))

        # 2) prior agent messages -> user/assistant role mapping
        if prior_messages:
            for pm in prior_messages:
                # Inject other agents' utterances as user messages (natural language).
                messages.append(
                    LLMMessage(
                        role="user",
                        content=f"[{pm.role.value}] {pm.content}",
                    )
                )

        messages.append(LLMMessage(role="user", content=user_query))

        # 3) Call the LLM and handle tool calls.
        tools = self.tool_registry.tool_specs() if self.tool_registry else []
        for _ in range(8):  # cap tool-calling at 8 rounds to avoid infinite loops
            response = self.llm.chat(messages, tools=tools)
            if not response.tool_calls:
                break
            # Execute tools.
            tool_results: list[ToolResult] = []
            for tc in response.tool_calls:
                if self.tool_registry is None:
                    tr = ToolResult(call_id=tc.call_id, ok=False, error="no tool registry")
                else:
                    tr = self.tool_registry.execute(tc)
                tool_results.append(tr)
            # Append assistant tool-calls plus tool results, then ask again.
            messages.append(LLMMessage.assistant_with_tool_calls(response.tool_calls))
            for tr in tool_results:
                messages.append(LLMMessage.tool_result(tr))

        return self.parse_output(response)
