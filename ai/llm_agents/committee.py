"""
ai/llm_agents/committee.py - Multi-agent committee orchestration.

Coordinates the four LLM roles to produce a structured ResearchReport.

Workflow (inspired by TradingAgents 2024 and Multi-Agent Debate, Du et al. 2023):

  user_query
       |
       v
  +------------------------+
  | 1. RAG: retrieve docs  |  <- search knowledge_base
  +------------+-----------+
               |
               v
  +------------------------+
  | 2. Microstructure      |
  +------------+-----------+
               |
               v
  +------------------------+
  | 3. Risk review         |  <- on veto, jump to final report
  +------------+-----------+
               |
               v
  +------------------------+
  | 4. Skeptic red-team    |  <- rebut microstructure's conclusions
  +------------+-----------+
               |
               v
  +------------------------+
  | 5. (optional) rebuttal |  <- microstructure defends, risk re-reviews
  +------------+-----------+
               |
               v
  +------------------------+
  | 6. Experiment Manager  |  <- aggregates everything, emits next_experiments
  +------------+-----------+
               |
               v
  +------------------------+
  | 7. ResearchReport      |  <- structured output
  +------------------------+

Why this order:
- Microstructure first (proposes hypothesis).
- Risk reviews immediately (can veto early).
- Skeptic attacks (find flaws).
- Rebuttal round gives the original hypothesis a chance to defend itself.
- Experiment Manager closes with an actionable plan.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from ai.llm_agents.base import AgentMessage, AgentRole, ResearchReport
from ai.llm_agents.experiment import ExperimentManagerAgent
from ai.llm_agents.llm_client import LLMClient
from ai.llm_agents.microstructure import MicrostructureAgent
from ai.llm_agents.risk import RiskOfficerAgent
from ai.llm_agents.skeptic import SkepticAgent
from ai.llm_agents.tools import ToolRegistry
from ai.rag.retriever import Retriever


# =============================================================================
# CommitteeConfig
# =============================================================================


@dataclass
class CommitteeConfig:
    """Committee runtime configuration."""

    # Whether to run a second rebuttal round (microstructure responds to skeptic).
    enable_rebuttal_round: bool = True
    # RAG retrieval top_k.
    rag_top_k: int = 5
    # If True, halt immediately on risk veto.
    halt_on_risk_veto: bool = True


# =============================================================================
# Committee
# =============================================================================


@dataclass
class Committee:
    """
    LLM research committee.

    Example:
        from ai.llm_agents.llm_client import MockLLMClient
        from ai.llm_agents.committee import Committee, CommitteeConfig
        from ai.llm_agents.tools import default_tool_registry

        committee = Committee(
            llm=MockLLMClient(...),
            tools=default_tool_registry(),
        )
        report = committee.investigate(
            "Why did RL-MM-v17 inventory exposure spike on 2026-05-01?"
        )
        print(report.to_dict())
    """

    llm: LLMClient
    tools: ToolRegistry | None = None
    retriever: Retriever | None = None
    cfg: CommitteeConfig = field(default_factory=CommitteeConfig)

    # -------------------------------------------------------------------------
    # Entry point
    # -------------------------------------------------------------------------

    def investigate(self, query: str) -> ResearchReport:
        """Run the full committee workflow and return a structured ResearchReport."""
        transcript: list[AgentMessage] = []

        # 1) RAG retrieval.
        rag_chunks: list[str] = []
        cited_sources: list[str] = []
        if self.retriever is not None:
            hits = self.retriever.retrieve(query, top_k=self.cfg.rag_top_k)
            for h in hits:
                rag_chunks.append(f"[{h.doc_id}]\n{h.text[:600]}")
                cited_sources.append(h.doc_id)

        # 2) Microstructure.
        micro = MicrostructureAgent(
            llm=self.llm, tool_registry=self.tools, rag_context=rag_chunks
        )
        micro_msg = micro.think(query)
        micro_msg.cited_sources = cited_sources
        transcript.append(micro_msg)

        # 3) Risk.
        risk = RiskOfficerAgent(
            llm=self.llm, tool_registry=self.tools, rag_context=rag_chunks
        )
        risk_msg = risk.think(query, prior_messages=transcript)
        transcript.append(risk_msg)

        risk_vetoed = self._detect_veto(risk_msg.content)
        if risk_vetoed and self.cfg.halt_on_risk_veto:
            return self._assemble_report(
                query=query,
                transcript=transcript,
                cited_sources=cited_sources,
                vetoed=True,
            )

        # 4) Skeptic.
        skeptic = SkepticAgent(
            llm=self.llm, tool_registry=self.tools, rag_context=rag_chunks
        )
        skeptic_msg = skeptic.think(query, prior_messages=transcript)
        transcript.append(skeptic_msg)

        # 5) Optional rebuttal: microstructure responds to the skeptic.
        if self.cfg.enable_rebuttal_round:
            rebut_query = (
                f"Original query: {query}\n\n"
                f"The Skeptic raised these objections:\n{skeptic_msg.content}\n\n"
                "Please respond: which objections are valid (and how to address), "
                "and which are unfounded (with evidence)."
            )
            micro_rebut = micro.think(rebut_query, prior_messages=transcript)
            transcript.append(micro_rebut)

        # 6) Experiment Manager closes the loop.
        exp_mgr = ExperimentManagerAgent(
            llm=self.llm, tool_registry=self.tools, rag_context=rag_chunks
        )
        exp_msg = exp_mgr.think(query, prior_messages=transcript)
        transcript.append(exp_msg)

        # 7) Assemble the ResearchReport.
        return self._assemble_report(
            query=query,
            transcript=transcript,
            cited_sources=cited_sources,
            vetoed=False,
        )

    # -------------------------------------------------------------------------
    # Assembly: extract structured fields from the transcript.
    # -------------------------------------------------------------------------

    def _assemble_report(
        self,
        query: str,
        transcript: list[AgentMessage],
        cited_sources: list[str],
        vetoed: bool,
    ) -> ResearchReport:
        """
        Extract hypothesis / evidence / risks / objections / experiments from the
        transcript.

        Simplification: keyword-scan each agent's content. Production should
        force every agent to emit JSON and parse with ``json.loads``. This
        implementation is intentionally permissive.
        """
        hypothesis: list[str] = []
        evidence: list[dict[str, Any]] = []
        risk_warnings: list[str] = []
        objections: list[str] = []
        experiments: list[dict[str, Any]] = []

        for m in transcript:
            txt = m.content
            if m.role == AgentRole.MICROSTRUCTURE:
                hypothesis.append(txt)
                evidence.append({"claim": txt[:300], "sources": cited_sources, "agent": "microstructure"})
            elif m.role == AgentRole.RISK:
                risk_warnings.append(txt)
            elif m.role == AgentRole.SKEPTIC:
                objections.append(txt)
            elif m.role == AgentRole.EXPERIMENT:
                # Try to parse JSON; fall back to text.
                import json
                import re
                # Find a ```json ... ``` block or the first JSON object.
                match = re.search(r"\{[\s\S]*\}", txt)
                if match:
                    try:
                        parsed = json.loads(match.group(0))
                        if isinstance(parsed, dict) and "experiments" in parsed:
                            experiments = parsed["experiments"]
                        else:
                            experiments = [parsed]
                    except Exception:
                        experiments.append({"raw": txt, "_parse_failed": True})
                else:
                    experiments.append({"raw": txt, "_parse_failed": True})

        # Confidence heuristic.
        confidence = 0.5
        if vetoed:
            confidence = 0.0
        elif objections and len(objections[-1]) > 200:
            confidence = 0.4  # lengthy skeptic output -> lower confidence
        elif experiments:
            confidence = 0.7

        return ResearchReport(
            query=query,
            hypothesis=hypothesis,
            evidence=evidence,
            risk_warnings=risk_warnings,
            skeptic_objections=objections,
            next_experiments=experiments,
            confidence=confidence,
            full_transcript=list(transcript),
        )

    # -------------------------------------------------------------------------
    # Helper: risk veto detection.
    # -------------------------------------------------------------------------

    @staticmethod
    def _detect_veto(text: str) -> bool:
        """
        Heuristically detect whether the risk agent vetoed.

        Strict JSON-like matching:
            "veto": true     -> veto
            "veto": false    -> not vetoed
        The word "veto" elsewhere does not count.
        """
        import re
        # Strict JSON match first.
        if re.search(r'"veto"\s*:\s*true', text, re.IGNORECASE):
            return True
        if re.search(r'"veto"\s*:\s*false', text, re.IGNORECASE):
            return False
        # Also accept an explicit standalone "VETO" token in upper case.
        if re.search(r'\bVETO\b', text):
            # ... but exclude "no veto" / "not vetoed".
            if re.search(r'\b(no|not|never|without)\s+veto', text, re.IGNORECASE):
                return False
            return True
        return False
