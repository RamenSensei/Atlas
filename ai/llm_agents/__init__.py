"""
ai/llm_agents/__init__.py — LLM Research Copilot

Architecture:
                  +-------------------------+
                  |  External Query         |
                  |  e.g. "Why did RL-MM-v17|
                  |  inventory exposure spike|
                  |  on 2026-05-01?"        |
                  +------------+------------+
                               |
                  +------------v------------+
                  | Committee Orchestrator  |
                  +-+---+---+---+-----------+
                    |   |   |   |
                    v   v   v   v
       +------------+ +----------+ +---------+ +------------+
       | Microstruct| |  Risk    | | Skeptic | | Experiment |
       | Analyst    | | Officer  | | Red-team| | Manager    |
       +-----+------+ +----+-----+ +----+----+ +-----+------+
             |            |            |            |
             +-------+----+------------+------------+
                     |
                     v
              +--------------+
              | Tool Registry|  <- query_trades / run_replay /
              |  + RAG       |     book_snapshot / risk_events / ...
              +--------------+
                     |
                     v
              +--------------+
              | Research     |  hypothesis / evidence /
              | Report       |  risk_warnings / next_experiments
              +--------------+
"""

from ai.llm_agents.base import AgentMessage, AgentRole, ResearchReport
from ai.llm_agents.committee import Committee, CommitteeConfig
from ai.llm_agents.llm_client import (
    LLMClient,
    LLMMessage,
    LLMResponse,
    MockLLMClient,
)
from ai.llm_agents.tools import ToolCall, ToolResult, ToolSpec, default_tool_registry

__all__ = [
    "AgentMessage",
    "AgentRole",
    "Committee",
    "CommitteeConfig",
    "LLMClient",
    "LLMMessage",
    "LLMResponse",
    "MockLLMClient",
    "ResearchReport",
    "ToolCall",
    "ToolResult",
    "ToolSpec",
    "default_tool_registry",
]
