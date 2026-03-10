"""Classical financial baseline strategies.

``DeepHedgingAgent`` requires torch and is therefore not re-exported here.
"""

from ai.baselines.avellaneda_stoikov import (
    AvellanedaStoikovAgent,
    AvellanedaStoikovConfig,
)
from ai.baselines.twap import TWAPAgent, TWAPConfig
from ai.baselines.vwap import VWAPAgent, VWAPConfig

__all__ = [
    "AvellanedaStoikovAgent",
    "AvellanedaStoikovConfig",
    "TWAPAgent",
    "TWAPConfig",
    "VWAPAgent",
    "VWAPConfig",
]
