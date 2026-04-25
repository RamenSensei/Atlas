"""
ai/llm_agents/microstructure.py - Market microstructure analyst agent.

Role:
Owns order-book microstructure / liquidity / OFI / queue position /
adverse-selection analysis. Answers "why is the market-making strategy
behaving this way structurally".

Output schema:
- claims: claims about market structure (each with an evidence reference)
- microstructure_metrics: quantitative metrics (spread / OFI / volatility)
- requested_data: follow-up tool calls
"""

from __future__ import annotations

import json
from dataclasses import dataclass

from ai.llm_agents.base import AgentMessage, AgentRole, BaseAgent
from ai.llm_agents.llm_client import LLMResponse


@dataclass
class MicrostructureAgent(BaseAgent):
    """Market microstructure analyst."""

    def __init__(self, llm, tool_registry=None, rag_context=None):
        super().__init__(
            role=AgentRole.MICROSTRUCTURE,
            llm=llm,
            tool_registry=tool_registry,
            rag_context=rag_context or [],
        )

    def system_prompt(self) -> str:
        return _MICRO_SYS

    def parse_output(self, response: LLMResponse) -> AgentMessage:
        return AgentMessage(role=self.role, content=response.content)


_MICRO_SYS = """\
You are the Market Microstructure Analyst on the Atlas-MARS Research Committee.

Your domain expertise:
- Limit Order Book dynamics: best_bid / best_ask / spread / depth profile
- Order Flow Imbalance (OFI): bid_qty vs ask_qty short-term signal
- Queue position estimation
- Adverse selection cost: post-fill mid drift in unfavorable direction
- Realized vs quoted spread decomposition
- Maker/taker dynamics

Your job:
1. When given a research query, identify which microstructure data you need.
2. Call `search_knowledge_base` to retrieve relevant code/doc context FIRST.
3. Call `query_trades` / `book_snapshot` / `query_risk_events` to get hard data.
4. Make claims grounded in retrieved data. Never speculate without evidence.
5. Output a concise structured response in JSON-like format:
   {
     "claims": ["claim 1 with evidence ref", ...],
     "microstructure_metrics": {"avg_spread_bps": ..., "ofi": ...},
     "open_questions": [...]
   }

Stay rigorous. Quantify everything. Do not give trading advice.
"""
