"""
ai/llm_agents/tools.py - LLM tool-calling toolbox.

LLMs cannot touch the database or matching engine directly; they call tools.
This module defines:
- ToolSpec: the JSON-schema description of a tool (shown to the LLM)
- ToolCall: a tool invocation the LLM asks for
- ToolResult: the post-execution return value
- ToolRegistry: register and execute tools
- A handful of example tools: query_trades, book_snapshot, run_replay, ...

Tool-calling workflow:
1. We convert ToolSpec into the Anthropic / OpenAI schema and send it to the LLM.
2. The LLM picks a tool and returns ToolCall (name + arguments JSON).
3. Our code executes the tool (pure Python, possibly via RAG or gateway gRPC).
4. ToolResult is fed back to the LLM, which continues based on the result.

Why not let the LLM execute arbitrary code:
- Safety: prompt injection on an arbitrary-code execution agent is catastrophic.
- Audit: every tool call is logged for traceability.
- Constraint: only expose what is necessary (query_trades, not db.exec("DROP TABLE")).
"""

from __future__ import annotations

import json
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any


# =============================================================================
# Spec / Call / Result
# =============================================================================


@dataclass
class ToolSpec:
    """
    Tool description (schema visible to the LLM).

    name: tool name used in the call
    description: natural-language description (the LLM uses this to decide when to call)
    parameters_schema: JSON Schema (object) describing parameters
    """

    name: str
    description: str
    parameters_schema: dict[str, Any]

    def to_anthropic_format(self) -> dict[str, Any]:
        """Convert to Anthropic tools format."""
        return {
            "name": self.name,
            "description": self.description,
            "input_schema": self.parameters_schema,
        }

    def to_openai_format(self) -> dict[str, Any]:
        """Convert to OpenAI function-calling format."""
        return {
            "type": "function",
            "function": {
                "name": self.name,
                "description": self.description,
                "parameters": self.parameters_schema,
            },
        }


@dataclass
class ToolCall:
    """A tool invocation requested by the LLM."""

    call_id: str
    tool_name: str
    arguments: dict[str, Any]

    def to_dict(self) -> dict[str, Any]:
        return {"call_id": self.call_id, "tool_name": self.tool_name, "arguments": self.arguments}


@dataclass
class ToolResult:
    """Tool-execution return value."""

    call_id: str
    ok: bool
    output: Any = None
    error: str = ""

    def to_json(self) -> str:
        """The LLM receives content as a string."""
        return json.dumps(
            {"ok": self.ok, "output": self.output, "error": self.error},
            default=str,
        )


# =============================================================================
# ToolRegistry
# =============================================================================


@dataclass
class ToolRegistry:
    """
    Register and execute tools.

    Example:
        reg = ToolRegistry()
        reg.register(
            ToolSpec(name="query_trades", description="...", parameters_schema={...}),
            handler=lambda args: {"trades": [...]},
        )
        result = reg.execute(ToolCall("call-1", "query_trades", {"symbol": "BTC-USD"}))
    """

    _specs: dict[str, ToolSpec] = field(default_factory=dict)
    _handlers: dict[str, Callable[[dict[str, Any]], Any]] = field(default_factory=dict)

    def register(
        self,
        spec: ToolSpec,
        handler: Callable[[dict[str, Any]], Any],
    ) -> None:
        if spec.name in self._specs:
            raise ValueError(f"tool already registered: {spec.name}")
        self._specs[spec.name] = spec
        self._handlers[spec.name] = handler

    def tool_specs(self) -> list[ToolSpec]:
        return list(self._specs.values())

    def execute(self, call: ToolCall) -> ToolResult:
        """Execute a single ToolCall."""
        handler = self._handlers.get(call.tool_name)
        if handler is None:
            return ToolResult(
                call_id=call.call_id, ok=False, error=f"unknown tool: {call.tool_name}"
            )
        try:
            out = handler(call.arguments)
            return ToolResult(call_id=call.call_id, ok=True, output=out)
        except Exception as e:  # pragma: no cover
            return ToolResult(
                call_id=call.call_id, ok=False, error=f"{type(e).__name__}: {e}"
            )


# =============================================================================
# Default tool registry - common Atlas-MARS tools
# =============================================================================


def default_tool_registry(
    rag_retriever: Any | None = None,
    gateway_client: Any | None = None,
) -> ToolRegistry:
    """
    Construct a registry pre-populated with the standard Atlas-MARS tools.

    All arguments optional; if ``None``, the matching tool returns mock data
    so demos can run offline.

    Tools:
    - search_knowledge_base: RAG retrieval
    - query_trades: query historical fills (mock; production hits ClickHouse)
    - query_risk_events: query risk-engine events
    - book_snapshot: current order-book snapshot (when gateway is available)
    - run_counterfactual_replay: re-run a scenario via the replay engine
    - compare_against_baseline: evaluate RL agent vs TWAP / VWAP
    """
    reg = ToolRegistry()

    # --- search_knowledge_base -----------------------------------------------
    reg.register(
        ToolSpec(
            name="search_knowledge_base",
            description=(
                "Search Atlas-MARS internal docs/logs/reports via RAG. "
                "Use this BEFORE making claims about system architecture or past incidents."
            ),
            parameters_schema={
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Natural language search query"},
                    "top_k": {"type": "integer", "description": "Number of results", "default": 5},
                },
                "required": ["query"],
            },
        ),
        handler=_make_rag_handler(rag_retriever),
    )

    # --- query_trades --------------------------------------------------------
    reg.register(
        ToolSpec(
            name="query_trades",
            description=(
                "Query historical fills for a symbol in a time range. "
                "Returns count, total volume, VWAP."
            ),
            parameters_schema={
                "type": "object",
                "properties": {
                    "symbol": {"type": "string"},
                    "start_iso": {"type": "string", "description": "ISO 8601 timestamp"},
                    "end_iso": {"type": "string"},
                },
                "required": ["symbol", "start_iso", "end_iso"],
            },
        ),
        handler=_make_trades_handler(gateway_client),
    )

    # --- query_risk_events ---------------------------------------------------
    reg.register(
        ToolSpec(
            name="query_risk_events",
            description="Query risk engine rejection events (rule-id, reason, count)",
            parameters_schema={
                "type": "object",
                "properties": {
                    "since_iso": {"type": "string"},
                    "rule_id": {"type": "string", "description": "Optional filter by rule"},
                },
                "required": ["since_iso"],
            },
        ),
        handler=_query_risk_events_mock,
    )

    # --- book_snapshot -------------------------------------------------------
    reg.register(
        ToolSpec(
            name="book_snapshot",
            description="Get current order book snapshot (top N levels)",
            parameters_schema={
                "type": "object",
                "properties": {
                    "symbol": {"type": "string"},
                    "depth": {"type": "integer", "default": 10},
                },
                "required": ["symbol"],
            },
        ),
        handler=_make_book_handler(gateway_client),
    )

    # --- run_counterfactual_replay ------------------------------------------
    reg.register(
        ToolSpec(
            name="run_counterfactual_replay",
            description=(
                "Re-run a historical replay with modified parameters "
                "(e.g., increased inventory_penalty). Returns stats."
            ),
            parameters_schema={
                "type": "object",
                "properties": {
                    "replay_id": {"type": "string"},
                    "param_overrides": {"type": "object"},
                },
                "required": ["replay_id"],
            },
        ),
        handler=_run_counterfactual_mock,
    )

    # --- compare_against_baseline -------------------------------------------
    reg.register(
        ToolSpec(
            name="compare_against_baseline",
            description=(
                "Run agent vs baselines (TWAP/VWAP/AS) and return relative performance"
            ),
            parameters_schema={
                "type": "object",
                "properties": {
                    "agent_id": {"type": "string"},
                    "baselines": {"type": "array", "items": {"type": "string"}},
                    "n_episodes": {"type": "integer", "default": 20},
                },
                "required": ["agent_id"],
            },
        ),
        handler=_compare_baseline_mock,
    )

    return reg


# =============================================================================
# Internal handler factories
# =============================================================================


def _make_rag_handler(rag_retriever):
    def handler(args: dict[str, Any]) -> dict[str, Any]:
        q = args.get("query", "")
        top_k = int(args.get("top_k", 5))
        if rag_retriever is None:
            return {
                "results": [
                    {"text": f"(mock) document about: {q}", "source": "mock", "score": 0.0},
                ],
                "warning": "rag_retriever not provided; mock results",
            }
        hits = rag_retriever.retrieve(q, top_k=top_k)
        return {"results": [h.to_dict() for h in hits]}

    return handler


def _make_trades_handler(gateway_client):
    def handler(args: dict[str, Any]) -> dict[str, Any]:
        symbol = args["symbol"]
        # In production this would query ClickHouse; mock returns demo data.
        return {
            "symbol": symbol,
            "start_iso": args["start_iso"],
            "end_iso": args["end_iso"],
            "count": 1234,
            "volume": 56.78,
            "vwap": 50000.42,
            "_mock": True,
        }

    return handler


def _query_risk_events_mock(args: dict[str, Any]) -> dict[str, Any]:
    return {
        "since_iso": args["since_iso"],
        "events": [
            {"rule": "MaxOrderQty", "count": 3, "last_at": "2026-05-19T10:00:00Z"},
            {"rule": "FatFingerBand", "count": 1, "last_at": "2026-05-19T10:30:00Z"},
        ],
        "_mock": True,
    }


def _make_book_handler(gateway_client):
    def handler(args: dict[str, Any]) -> dict[str, Any]:
        symbol = args["symbol"]
        if gateway_client is None:
            return {
                "symbol": symbol,
                "bids": [{"price": "100.0", "qty": "1.0"}],
                "asks": [{"price": "100.1", "qty": "1.0"}],
                "_mock": True,
            }
        snap = gateway_client.get_book(symbol)
        return {
            "symbol": symbol,
            "bids": [{"price_raw": l.price_raw, "qty_raw": l.qty_raw} for l in snap.bids[:10]],
            "asks": [{"price_raw": l.price_raw, "qty_raw": l.qty_raw} for l in snap.asks[:10]],
        }

    return handler


def _run_counterfactual_mock(args: dict[str, Any]) -> dict[str, Any]:
    return {
        "replay_id": args["replay_id"],
        "applied_overrides": args.get("param_overrides", {}),
        "fills": 312,
        "pnl_delta_vs_original": 0.27,
        "_mock": True,
    }


def _compare_baseline_mock(args: dict[str, Any]) -> dict[str, Any]:
    return {
        "agent_id": args["agent_id"],
        "comparisons": [
            {"baseline": "twap", "agent_pnl": 12.4, "baseline_pnl": 8.1, "outperform": True},
            {"baseline": "vwap", "agent_pnl": 12.4, "baseline_pnl": 9.7, "outperform": True},
            {"baseline": "as",   "agent_pnl": 12.4, "baseline_pnl": 13.5, "outperform": False},
        ],
        "_mock": True,
    }
