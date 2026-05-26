"""
ai/game_theory/__init__.py — Game-theoretic algorithms.

Modules:
- payoff_matrix: empirical payoff matrix collection and queries
- regret_matching: Hart-Mas-Colell (2000) regret matching, converges to Nash
- exploitability: measure how exploitable a strategy is
- psro: Policy Space Response Oracles (Lanctot 2017)
- deep_cfr: Deep Counterfactual Regret Minimization (Brown 2019)
- mean_field: simplified mean-field game equilibrium
- meta_solvers: OMD, QRE, AlphaRank-style empirical-game diagnostics
"""

from ai.game_theory.exploitability import exploitability_matrix_game
from ai.game_theory.meta_solvers import (
    alpharank_symmetric,
    logit_quantal_response_equilibrium,
    nash_conv_general_sum,
    optimistic_mirror_descent_zero_sum,
)
from ai.game_theory.payoff_matrix import EmpiricalPayoff, PayoffMatrix
from ai.game_theory.regret_matching import RegretMatcher, regret_matching_loop

__all__ = [
    "EmpiricalPayoff",
    "PayoffMatrix",
    "RegretMatcher",
    "alpharank_symmetric",
    "exploitability_matrix_game",
    "logit_quantal_response_equilibrium",
    "nash_conv_general_sum",
    "optimistic_mirror_descent_zero_sum",
    "regret_matching_loop",
]
