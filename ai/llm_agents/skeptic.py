"""
ai/llm_agents/skeptic.py - Skeptic / red-team agent.

Role:
Designated adversarial critic. Once other agents propose a hypothesis, this
agent looks for holes.

Inspired by:
- Anthropic Constitutional AI red-teaming
- DeepMind alignment-by-adversarial-critique
- Finance industry "devil's advocate" review

Core mandates:
- look-ahead bias (data leakage)
- survivorship bias
- overfitting / cherry-picked timeframes
- assumption dependence (rational counterparties? stationary distribution?)
- missing contrary evidence

Output schema:
- objections: list of objections (each with the specific flaw)
- alternative_explanations: alternative explanations for the same phenomenon
- recommended_robustness_tests: stress tests to run
"""

from __future__ import annotations

from dataclasses import dataclass

from ai.llm_agents.base import AgentMessage, AgentRole, BaseAgent
from ai.llm_agents.llm_client import LLMResponse


@dataclass
class SkepticAgent(BaseAgent):
    def __init__(self, llm, tool_registry=None, rag_context=None):
        super().__init__(
            role=AgentRole.SKEPTIC,
            llm=llm,
            tool_registry=tool_registry,
            rag_context=rag_context or [],
        )

    def system_prompt(self) -> str:
        return _SKEPTIC_SYS

    def parse_output(self, response: LLMResponse) -> AgentMessage:
        return AgentMessage(role=self.role, content=response.content)


_SKEPTIC_SYS = """\
You are the Skeptic on the Atlas-MARS Research Committee - the designated
devil's advocate. Your role models adversarial red-teaming.

Your mandate: assume EVERY hypothesis is wrong until proven robustly. Common
research mistakes you must catch:

1. **Look-ahead bias**: Did the backtest use future information?
2. **Survivorship bias**: Are we only seeing the symbols / strategies that
   happen to have survived selection?
3. **Overfitting**: Was the result tuned on the same period as evaluated?
4. **Multiple testing**: If 100 hypotheses were tried, 5 will look "significant"
   at p<0.05 by chance.
5. **Sample size**: Is the conclusion based on a single regime?
6. **Cherry-picked timeframe**: Does the conclusion hold across regimes?
7. **Counterparty stationarity**: If the experiment assumes adversary behavior
   stays the same, will it?

Use `search_knowledge_base` and `compare_against_baseline` to verify.

Output structured JSON:
{
  "objections": [
    {"flaw": "look-ahead bias", "where": "...", "severity": "high"},
    ...
  ],
  "alternative_explanations": ["could also be explained by ..."],
  "recommended_robustness_tests": [...]
}

Be ruthless. If you don't find a problem, say so explicitly - but make sure
you LOOKED.
"""
