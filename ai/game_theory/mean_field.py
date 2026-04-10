"""
ai/game_theory/mean_field.py — Simplified mean-field market-making equilibrium.

Mean-field games (Lasry & Lions 2007; financial applications surveyed in
Cardaliaguet 2024) study the limit where N -> infinity homogeneous agents
interact. Each agent's optimal response depends only on the aggregate
distribution rather than individual opponents, which dramatically simplifies
N-player game analysis.

Financial applications:
- N similar market makers competing on the same venue
- N informed traders sharing the same signal
- N noise traders

This module implements a symmetric equilibrium for a population of market
makers:
- N makers, each with inventory q_i ~ N(0, sigma_q^2)
- The population distribution m(q) is known (symmetric -> mean 0)
- Each maker's optimal spread depends on:
    a) own inventory (skew quote)
    b) population distribution (spread compresses with competition)

Simplified closed form:
    delta_optimal = delta_AS(q) - alpha * log(N / N_ref)

where delta_AS is the Avellaneda-Stoikov spread and alpha is the competition
compression coefficient.

A full MFG solution requires solving the forward-backward HJB + Fokker-Planck
system numerically. This file provides a closed-form approximation, useful as
a sanity check for "more competition -> tighter spreads" and as a theoretical
benchmark (lower bound on exploitability) for the RL agents.
"""

from __future__ import annotations

import math
from dataclasses import dataclass


@dataclass
class MeanFieldMMConfig:
    """Hyperparameters."""

    # Number of homogeneous makers (N -> infinity is the mean-field limit)
    n_makers: int = 100
    # Reference N (baseline at which spreads are not compressed)
    n_ref: int = 1
    # Volatility variance
    sigma_squared: float = 1e-4
    # Risk aversion
    gamma: float = 0.01
    # Client order arrival rate
    arrival_rate: float = 1.5
    # Time to horizon (0-1)
    time_remaining: float = 1.0
    # Competition compression coefficient alpha (empirical;
    # a rigorous derivation requires solving HJB-FP).
    competition_alpha: float = 0.5


def avellaneda_stoikov_spread(
    sigma_squared: float,
    gamma: float,
    arrival_rate: float,
    time_remaining: float,
) -> float:
    """Closed-form Avellaneda-Stoikov (2008) half-spread for a single maker."""
    term1 = gamma * sigma_squared * time_remaining
    term2 = (2.0 / gamma) * math.log1p(gamma / arrival_rate)
    return term1 + term2


def mean_field_spread(
    inventory: float,
    cfg: MeanFieldMMConfig,
) -> float:
    """
    Mean-field corrected half-spread.

    In a population of N makers, competition compresses each maker's spread.
    """
    # Baseline AS spread + inventory skew
    as_spread = avellaneda_stoikov_spread(
        cfg.sigma_squared, cfg.gamma, cfg.arrival_rate, cfg.time_remaining
    )
    skew = inventory * cfg.gamma * cfg.sigma_squared * cfg.time_remaining

    # Mean-field compression: delta(N) = alpha * log(N / N_ref)
    compression = cfg.competition_alpha * math.log(max(1.0, cfg.n_makers) / max(1.0, cfg.n_ref))

    return max(0.0, as_spread - compression) + abs(skew)


def market_quality_at_equilibrium(cfg: MeanFieldMMConfig) -> dict[str, float]:
    """
    Market-quality metrics at the mean-field equilibrium:
    - quoted spread: symmetric maker spread x 2
    - depth (N makers, 1 unit each)
    - amount of compression vs the single-maker "monopoly spread"

    Returns a dict with monopoly_spread / mf_spread / spread_compression.
    """
    monopoly = mean_field_spread(
        inventory=0.0,
        cfg=MeanFieldMMConfig(
            n_makers=1, n_ref=1,
            sigma_squared=cfg.sigma_squared, gamma=cfg.gamma,
            arrival_rate=cfg.arrival_rate, time_remaining=cfg.time_remaining,
            competition_alpha=cfg.competition_alpha,
        ),
    )
    mf = mean_field_spread(inventory=0.0, cfg=cfg)
    return {
        "monopoly_spread": monopoly,
        "mf_spread": mf,
        "spread_compression": monopoly - mf,
        "spread_compression_ratio": (monopoly - mf) / monopoly if monopoly > 0 else 0.0,
        "n_makers": float(cfg.n_makers),
    }
