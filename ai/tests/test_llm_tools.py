"""tests/test_llm_tools.py - ToolSpec / ToolCall / ToolRegistry tests."""

from __future__ import annotations

from ai.llm_agents.tools import (
    ToolCall,
    ToolRegistry,
    ToolResult,
    ToolSpec,
    default_tool_registry,
)


def test_toolspec_anthropic_format() -> None:
    s = ToolSpec(
        name="echo", description="echo back", parameters_schema={"type": "object"}
    )
    a = s.to_anthropic_format()
    assert a == {"name": "echo", "description": "echo back", "input_schema": {"type": "object"}}


def test_toolspec_openai_format() -> None:
    s = ToolSpec(name="echo", description="d", parameters_schema={"type": "object"})
    o = s.to_openai_format()
    assert o["type"] == "function"
    assert o["function"]["name"] == "echo"


def test_tool_registry_register_and_execute() -> None:
    reg = ToolRegistry()
    reg.register(
        ToolSpec(name="add", description="add a+b", parameters_schema={"type": "object"}),
        handler=lambda args: args["a"] + args["b"],
    )
    result = reg.execute(ToolCall(call_id="c1", tool_name="add", arguments={"a": 2, "b": 3}))
    assert result.ok
    assert result.output == 5


def test_tool_registry_unknown_tool() -> None:
    reg = ToolRegistry()
    result = reg.execute(ToolCall(call_id="c1", tool_name="nope", arguments={}))
    assert not result.ok
    assert "unknown" in result.error.lower()


def test_tool_registry_handler_error_propagates() -> None:
    reg = ToolRegistry()

    def bad(args):
        raise ValueError("oops")

    reg.register(
        ToolSpec(name="bad", description="", parameters_schema={"type": "object"}),
        handler=bad,
    )
    result = reg.execute(ToolCall(call_id="c1", tool_name="bad", arguments={}))
    assert not result.ok
    assert "oops" in result.error


def test_default_tool_registry_has_core_tools() -> None:
    reg = default_tool_registry()
    names = [s.name for s in reg.tool_specs()]
    assert "search_knowledge_base" in names
    assert "query_trades" in names
    assert "query_risk_events" in names
    assert "book_snapshot" in names
    assert "run_counterfactual_replay" in names
    assert "compare_against_baseline" in names


def test_default_tool_call_mock_returns_data() -> None:
    reg = default_tool_registry()
    r = reg.execute(
        ToolCall(call_id="c1", tool_name="query_trades", arguments={
            "symbol": "BTC-USD", "start_iso": "2026-01-01", "end_iso": "2026-01-02"
        })
    )
    assert r.ok
    assert r.output["symbol"] == "BTC-USD"
    assert r.output["_mock"] is True


def test_tool_result_to_json() -> None:
    r = ToolResult(call_id="c1", ok=True, output={"x": 1})
    import json
    parsed = json.loads(r.to_json())
    assert parsed["ok"] is True
    assert parsed["output"] == {"x": 1}
