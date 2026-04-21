"""
ai/llm_agents/llm_client.py - LLM provider abstraction and a mock.

Defines a provider-agnostic interface:
``LLMClient.chat(messages, tools) -> LLMResponse``.

Implementations:
- AnthropicClient (Claude Messages API)
- OpenAIClient (Chat Completions API)
- MockLLMClient (deterministic, for tests)

Why not just use the anthropic / openai SDKs directly:
- SDK upgrades often break the call site; an abstraction localizes the churn.
- Mockable for tests (no network, no API key).
- Lets us route via the Go llm-gateway (rate limiting / audit / approval).

Tool-calling protocol:
Providers differ slightly but share a unified contract:
- requests carry a list of ToolSpec
- responses may carry a list of ToolCall
- the caller executes them and appends ToolResult to messages, then continues
- every provider follows this round-trip
"""

from __future__ import annotations

import json
import os
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from typing import Any, Callable

from ai.llm_agents.tools import ToolCall, ToolResult, ToolSpec


# =============================================================================
# LLMMessage
# =============================================================================


@dataclass
class LLMMessage:
    """
    Generic LLM-API message.

    role: "system" | "user" | "assistant" | "tool"
    content: text (plain str or composite list - we keep it simple with str)
    tool_calls: tool calls carried by an assistant message (optional)
    tool_call_id / tool_name: link a tool-role message to its call
    """

    role: str
    content: str = ""
    tool_calls: list[ToolCall] | None = None
    tool_call_id: str | None = None
    tool_name: str | None = None

    @classmethod
    def assistant_with_tool_calls(cls, calls: list[ToolCall]) -> "LLMMessage":
        return cls(role="assistant", content="", tool_calls=list(calls))

    @classmethod
    def tool_result(cls, result: ToolResult) -> "LLMMessage":
        return cls(
            role="tool",
            content=result.to_json(),
            tool_call_id=result.call_id,
        )


# =============================================================================
# LLMResponse
# =============================================================================


@dataclass
class LLMResponse:
    """
    Provider response.

    content: assistant text
    tool_calls: tools the assistant requests
    stop_reason: "end_turn" | "tool_use" | "max_tokens"
    usage: token usage (for audit / cost tracking)
    """

    content: str
    tool_calls: list[ToolCall] = field(default_factory=list)
    stop_reason: str = "end_turn"
    usage: dict[str, int] = field(default_factory=dict)
    model: str = ""

    @property
    def needs_tools(self) -> bool:
        return bool(self.tool_calls) or self.stop_reason == "tool_use"


# =============================================================================
# LLMClient abstract base
# =============================================================================


class LLMClient(ABC):
    """Provider abstraction for LLMs."""

    @abstractmethod
    def chat(
        self,
        messages: list[LLMMessage],
        tools: list[ToolSpec] | None = None,
        temperature: float = 0.7,
        max_tokens: int = 2048,
    ) -> LLMResponse:
        """Synchronous chat call."""

    @abstractmethod
    def model_name(self) -> str:
        """e.g. 'claude-sonnet-4-6' / 'gpt-4o'."""


# =============================================================================
# MockLLMClient - deterministic, for tests
# =============================================================================


class MockLLMClient(LLMClient):
    """
    Deterministic mock for tests / CI / API-keyless demos.

    Example:
        m = MockLLMClient(responses=[
            LLMResponse(content="hello"),
            LLMResponse(content="another"),
        ])
        # returned in order; after exhaustion falls back to default_response

        # Or inject a responder callable:
        m = MockLLMClient(responder=lambda msgs, tools: LLMResponse(content="..."))
    """

    def __init__(
        self,
        responses: list[LLMResponse] | None = None,
        responder: Callable[[list[LLMMessage], list[ToolSpec]], LLMResponse] | None = None,
        default_response: LLMResponse | None = None,
        model: str = "mock-v1",
    ):
        self._responses = list(responses or [])
        self._responder = responder
        self._default = default_response or LLMResponse(content="(mock fallback)")
        self._model = model
        # Call history (useful for assertions).
        self.history: list[tuple[list[LLMMessage], list[ToolSpec]]] = []

    def chat(
        self,
        messages: list[LLMMessage],
        tools: list[ToolSpec] | None = None,
        temperature: float = 0.7,
        max_tokens: int = 2048,
    ) -> LLMResponse:
        self.history.append((list(messages), list(tools or [])))
        if self._responder is not None:
            return self._responder(messages, tools or [])
        if self._responses:
            return self._responses.pop(0)
        return self._default

    def model_name(self) -> str:
        return self._model


# =============================================================================
# AnthropicClient (Claude Messages API)
# =============================================================================


class AnthropicClient(LLMClient):
    """
    Hits the Claude Messages API directly via ``requests`` to avoid the SDK dep.

    Requires the ``ANTHROPIC_API_KEY`` env var.

    Note: as of 2026-05, the latest Claude 4.6 / 4.7 line is recommended
    (sonnet-4-6 / haiku-4-5).
    """

    DEFAULT_MODEL = "claude-sonnet-4-6"
    BASE_URL = "https://api.anthropic.com/v1/messages"
    API_VERSION = "2023-06-01"

    def __init__(
        self,
        model: str = DEFAULT_MODEL,
        api_key: str | None = None,
        gateway_url: str | None = None,
    ):
        self.model = model
        self.api_key = api_key or os.environ.get("ANTHROPIC_API_KEY", "")
        # gateway_url lets us proxy through services/llm-gateway (rate limit / audit).
        self.endpoint = gateway_url or self.BASE_URL

    def model_name(self) -> str:
        return self.model

    def chat(
        self,
        messages: list[LLMMessage],
        tools: list[ToolSpec] | None = None,
        temperature: float = 0.7,
        max_tokens: int = 2048,
    ) -> LLMResponse:
        if not self.api_key:
            raise RuntimeError("ANTHROPIC_API_KEY not set and no gateway")

        import requests  # lazy import to keep base tests dep-free

        # Claude Messages API: ``system`` is passed separately from user/assistant.
        system_msgs = [m.content for m in messages if m.role == "system"]
        chat_msgs = []
        for m in messages:
            if m.role == "system":
                continue
            entry: dict[str, Any] = {"role": m.role if m.role in ("user", "assistant") else "user"}
            if m.role == "tool" and m.tool_call_id:
                # Anthropic encodes tool results as a user message with a
                # "tool_result" content block.
                entry["role"] = "user"
                entry["content"] = [
                    {
                        "type": "tool_result",
                        "tool_use_id": m.tool_call_id,
                        "content": m.content,
                    }
                ]
            elif m.tool_calls:
                # Assistant tool_use blocks.
                blocks = [
                    {
                        "type": "tool_use",
                        "id": tc.call_id,
                        "name": tc.tool_name,
                        "input": tc.arguments,
                    }
                    for tc in m.tool_calls
                ]
                entry["content"] = blocks
            else:
                entry["content"] = m.content or ""
            chat_msgs.append(entry)

        body: dict[str, Any] = {
            "model": self.model,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "messages": chat_msgs,
        }
        if system_msgs:
            body["system"] = "\n\n".join(system_msgs)
        if tools:
            body["tools"] = [t.to_anthropic_format() for t in tools]

        headers = {
            "x-api-key": self.api_key,
            "anthropic-version": self.API_VERSION,
            "content-type": "application/json",
        }
        resp = requests.post(self.endpoint, headers=headers, json=body, timeout=120)
        resp.raise_for_status()
        data = resp.json()

        # Parse content: a mix of text and tool_use blocks.
        text_parts: list[str] = []
        tool_calls: list[ToolCall] = []
        for block in data.get("content", []):
            if block.get("type") == "text":
                text_parts.append(block.get("text", ""))
            elif block.get("type") == "tool_use":
                tool_calls.append(
                    ToolCall(
                        call_id=block.get("id", ""),
                        tool_name=block.get("name", ""),
                        arguments=block.get("input", {}),
                    )
                )

        return LLMResponse(
            content="\n".join(text_parts),
            tool_calls=tool_calls,
            stop_reason=data.get("stop_reason", "end_turn"),
            usage=data.get("usage", {}),
            model=data.get("model", self.model),
        )


# =============================================================================
# OpenAIClient (Chat Completions API)
# =============================================================================


class OpenAIClient(LLMClient):
    """Minimal OpenAI Chat Completions implementation."""

    DEFAULT_MODEL = "gpt-4o"
    BASE_URL = "https://api.openai.com/v1/chat/completions"

    def __init__(
        self,
        model: str = DEFAULT_MODEL,
        api_key: str | None = None,
        gateway_url: str | None = None,
    ):
        self.model = model
        self.api_key = api_key or os.environ.get("OPENAI_API_KEY", "")
        self.endpoint = gateway_url or self.BASE_URL

    def model_name(self) -> str:
        return self.model

    def chat(
        self,
        messages: list[LLMMessage],
        tools: list[ToolSpec] | None = None,
        temperature: float = 0.7,
        max_tokens: int = 2048,
    ) -> LLMResponse:
        if not self.api_key:
            raise RuntimeError("OPENAI_API_KEY not set and no gateway")

        import requests

        oai_msgs: list[dict[str, Any]] = []
        for m in messages:
            entry: dict[str, Any] = {"role": m.role, "content": m.content}
            if m.tool_calls:
                entry["tool_calls"] = [
                    {
                        "id": tc.call_id,
                        "type": "function",
                        "function": {
                            "name": tc.tool_name,
                            "arguments": json.dumps(tc.arguments),
                        },
                    }
                    for tc in m.tool_calls
                ]
            if m.role == "tool":
                entry["tool_call_id"] = m.tool_call_id
                entry["name"] = m.tool_name
            oai_msgs.append(entry)

        body: dict[str, Any] = {
            "model": self.model,
            "messages": oai_msgs,
            "temperature": temperature,
            "max_tokens": max_tokens,
        }
        if tools:
            body["tools"] = [t.to_openai_format() for t in tools]
            body["tool_choice"] = "auto"

        headers = {
            "authorization": f"Bearer {self.api_key}",
            "content-type": "application/json",
        }
        resp = requests.post(self.endpoint, headers=headers, json=body, timeout=120)
        resp.raise_for_status()
        data = resp.json()
        choice = data["choices"][0]
        msg = choice["message"]
        tool_calls: list[ToolCall] = []
        if msg.get("tool_calls"):
            for tc in msg["tool_calls"]:
                args_str = tc["function"]["arguments"]
                args = json.loads(args_str) if isinstance(args_str, str) else args_str
                tool_calls.append(
                    ToolCall(call_id=tc["id"], tool_name=tc["function"]["name"], arguments=args)
                )

        return LLMResponse(
            content=msg.get("content") or "",
            tool_calls=tool_calls,
            stop_reason=choice.get("finish_reason", "stop"),
            usage=data.get("usage", {}),
            model=data.get("model", self.model),
        )
