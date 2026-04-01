"""
ai/game_theory/__init__.py — Game-theoretic algorithms.

Modules:
- payoff_matrix: empirical payoff matrix collection and queries
- regret_matching: Hart-Mas-Colell (2000) regret matching, converges to Nash
- exploitability: measure how exploitable a strategy is
- psro: Policy Space Response Oracles (Lanctot 2017)
- deep_cfr: Deep Counterfactual Regret Minimization (Brown 2019)
- mean_field: simplified mean-field game equilibrium
"""

from ai.game_theory.exploitability import exploitability_matrix_game
from ai.game_theory.payoff_matrix import EmpiricalPayoff, PayoffMatrix
from ai.game_theory.regret_matching import RegretMatcher, regret_matching_loop

__all__ = [
    "EmpiricalPayoff",
    "PayoffMatrix",
    "RegretMatcher",
    "exploitability_matrix_game",
    "regret_matching_loop",
]
