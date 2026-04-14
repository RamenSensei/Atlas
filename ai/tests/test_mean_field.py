"""tests/test_mean_field.py - Mean-field equilibrium tests."""

from __future__ import annotations

from ai.game_theory.mean_field import (
    MeanFieldMMConfig,
    avellaneda_stoikov_spread,
    market_quality_at_equilibrium,
    mean_field_spread,
)


def test_as_spread_positive() -> None:
    s = avellaneda_stoikov_spread(
        sigma_squared=1e-4, gamma=0.01, arrival_rate=1.5, time_remaining=1.0
    )
    assert s > 0


def test_mean_field_spread_compressed_with_more_makers() -> None:
    """
    More makers -> tighter spread (relative to the monopoly benchmark).
    """
    cfg_mono = MeanFieldMMConfig(n_makers=1)
    cfg_many = MeanFieldMMConfig(n_makers=100)
    mono = mean_field_spread(inventory=0.0, cfg=cfg_mono)
    many = mean_field_spread(inventory=0.0, cfg=cfg_many)
    assert many < mono


def test_inventory_skew_increases_spread() -> None:
    """Non-zero inventory -> inventory skew -> wider spread."""
    cfg = MeanFieldMMConfig()
    s0 = mean_field_spread(inventory=0.0, cfg=cfg)
    s1 = mean_field_spread(inventory=10.0, cfg=cfg)
    assert s1 > s0


def test_market_quality_metrics() -> None:
    cfg = MeanFieldMMConfig(n_makers=20)
    q = market_quality_at_equilibrium(cfg)
    assert q["monopoly_spread"] > q["mf_spread"]
    assert q["spread_compression"] > 0
    assert 0 <= q["spread_compression_ratio"] <= 1
