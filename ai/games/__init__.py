"""ai/games/__init__.py — Toy games for validating PSRO/Deep CFR."""

from ai.games.cournot import cournot_payoff_matrix
from ai.games.rfq_dealer import RFQGame, RFQState

__all__ = ["RFQGame", "RFQState", "cournot_payoff_matrix"]
