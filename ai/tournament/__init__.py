"""ai/tournament/__init__.py — Multi-strategy tournament."""

from ai.tournament.runner import (
    TournamentResult,
    run_pairwise_tournament,
)

__all__ = ["TournamentResult", "run_pairwise_tournament"]
