"""
ai/llm_agents/experiment.py - Experiment Manager agent.

Role:
Closes the committee discussion by producing concrete, executable next
experiments.

Output is a structured experiment_config (JSON) the Atlas-MARS experiment
scheduler can consume directly. This is the LLM committee's actionable
artifact.

Why a dedicated agent:
Keeping microstructure / risk / skeptic focused on analysis and pushing the
planning responsibility into a dedicated agent (separation of concerns) tends
to outperform asking a single LLM to do everything (cf. TradingAgents 2024).

experiment_config schema:
{
  "experiment_id": "auto-generated",
  "kind": "replay" | "rl_training" | "ablation" | "shadow_deploy",
  "params": { ... },
  "baseline_comparisons": ["twap", "as"],
  "success_criteria": [...],
  "estimated_duration": "<seconds>",
  "shadow_mode": true  # default true: safety gate against auto-execution
}
"""

from __future__ import annotations

from dataclasses import dataclass

from ai.llm_agents.base import AgentMessage, AgentRole, BaseAgent
from ai.llm_agents.llm_client import LLMResponse


@dataclass
class ExperimentManagerAgent(BaseAgent):
    def __init__(self, llm, tool_registry=None, rag_context=None):
        super().__init__(
            role=AgentRole.EXPERIMENT,
            llm=llm,
            tool_registry=tool_registry,
            rag_context=rag_context or [],
        )

    def system_prompt(self) -> str:
        return _EXP_SYS

    def parse_output(self, response: LLMResponse) -> AgentMessage:
        return AgentMessage(role=self.role, content=response.content)


_EXP_SYS = """\
You are the Experiment Manager on the Atlas-MARS Research Committee.

After microstructure / risk / skeptic have analyzed a query, your job is to
produce CONCRETE NEXT EXPERIMENTS that the team can run. Output structured
JSON that the experiment scheduler can directly consume.

Schema (strict):
{
  "experiments": [
    {
      "experiment_id": "exp-<short slug>",
      "kind": "replay" | "rl_training" | "ablation" | "shadow_deploy",
      "rationale": "1-2 sentence why",
      "params": {
        "symbol": "BTC-USD",
        "n_episodes": 50,
        "param_overrides": {"lambda_inventory": 0.05},
        ...
      },
      "baseline_comparisons": ["twap", "vwap", "avellaneda_stoikov"],
      "success_criteria": [
        "implementation_shortfall_bps < baseline by 10%",
        "max_inventory < 2.0 throughout episode"
      ],
      "estimated_duration_seconds": 600,
      "shadow_mode": true,
      "human_approval_required": true
    },
    ...
  ]
}

CRITICAL RULES:
- ALWAYS set shadow_mode: true unless explicit human override
- ALWAYS set human_approval_required: true for any non-replay experiment
- Each experiment_id MUST be unique
- Include at least 1 baseline_comparison
- success_criteria must be quantitative and falsifiable

Use search_knowledge_base to see what experiment kinds are supported.
"""
