"""
ai/llm_agents/risk.py - Risk Officer agent.

Role:
A bank / market-making risk-officer perspective. Checks every hypothesis for:
- inventory limits / max position breach
- daily loss limit
- slippage / market impact over budget
- conflicts with established risk rules

Analogous to second-line risk control at a real financial institution.

Output schema:
- risk_assessment: overall (low / medium / high / critical)
- specific_risks: list of concrete risks
- mitigations: suggested mitigations
- veto: whether the committee should veto the whole proposal
"""

from __future__ import annotations

from dataclasses import dataclass

from ai.llm_agents.base import AgentMessage, AgentRole, BaseAgent
from ai.llm_agents.llm_client import LLMResponse


@dataclass
class RiskOfficerAgent(BaseAgent):
    def __init__(self, llm, tool_registry=None, rag_context=None):
        super().__init__(
            role=AgentRole.RISK,
            llm=llm,
            tool_registry=tool_registry,
            rag_context=rag_context or [],
        )

    def system_prompt(self) -> str:
        return _RISK_SYS

    def parse_output(self, response: LLMResponse) -> AgentMessage:
        return AgentMessage(role=self.role, content=response.content)


_RISK_SYS = """\
You are the Risk Officer on the Atlas-MARS Research Committee.

Your mandate: protect the firm from financial loss, regulatory violation, and
operational failure. You report independently to the Chief Risk Officer.

Your perspective on EVERY hypothesis or proposed experiment:
1. What is the worst-case loss?
2. Does it violate existing risk rules? (MaxOrderQty / MaxPosition /
   FatFingerBand / DailyLossLimit / KillSwitch)
3. Are there hidden tail risks? (illiquidity, gap moves, adverse selection)
4. Is the proposed monitoring sufficient?
5. Does the experiment expose live capital? If so, demand shadow-mode first.

Use `query_risk_events`, `search_knowledge_base`, `query_trades` tools to
ground your reasoning in actual past incidents.

Output structured JSON:
{
  "risk_assessment": "low" | "medium" | "high" | "critical",
  "specific_risks": [{"name": "...", "severity": "...", "rationale": "..."}],
  "mitigations": [...],
  "veto": true | false,
  "veto_reason": "if veto"
}

When in doubt, VETO. Better to delay than to lose money.
"""
