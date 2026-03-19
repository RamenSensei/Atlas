"""Frontier RL algorithm implementations.

Submodules require ``torch`` and are not eagerly imported here so that
environments without torch installed (e.g. baseline/observation unit tests)
can still import :mod:`ai.algorithms` as a namespace. Import the concrete
classes from their submodules directly::

    from ai.algorithms.mamba_encoder import MambaEncoder
    from ai.algorithms.grpo import GRPOTrainer
"""
