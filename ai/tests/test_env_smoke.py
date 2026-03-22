"""tests/test_env_smoke.py - Real-env smoke tests (requires the Rust order-gateway).

Skipped when the gateway is unreachable at 127.0.0.1:50051.
"""

from __future__ import annotations

import os

import grpc
import pytest


def _gateway_running() -> bool:
    target = os.environ.get("GATEWAY_ADDR", "127.0.0.1:50051")
    try:
        channel = grpc.insecure_channel(target)
        grpc.channel_ready_future(channel).result(timeout=0.5)
        channel.close()
        return True
    except (grpc.FutureTimeoutError, Exception):
        return False


needs_gateway = pytest.mark.skipif(
    not _gateway_running(), reason="Rust order-gateway not running on 127.0.0.1:50051"
)


@needs_gateway
def test_gateway_health() -> None:
    from ai.rl_env.client import GatewayClient

    with GatewayClient.connect("127.0.0.1:50051") as c:
        assert c.health() == "ok"


@needs_gateway
def test_gateway_place_and_book() -> None:
    from ai.rl_env.client import GatewayClient

    with GatewayClient.connect("127.0.0.1:50051") as c:
        # Post a sell.
        r = c.place_order("sell", "110", "1.0")
        assert not r.rejected
        # The book should now show an ask.
        book = c.get_book()
        assert book.best_ask is not None
        # Cancel.
        c.cancel(r.order_id_hex)


@needs_gateway
def test_env_reset_and_step_smoke() -> None:
    from ai.rl_env.gym_env import AtlasMarketEnv, EnvConfig

    cfg = EnvConfig(episode_steps=3, step_wait_sec=0.02)
    env = AtlasMarketEnv(cfg)
    try:
        obs, info = env.reset()
        assert obs.shape == env.observation_space.shape

        import numpy as np
        action = np.array([0.5, 0.5, 0.5, 0.5], dtype=np.float32)
        obs, reward, terminated, truncated, info = env.step(action)
        assert obs.shape == env.observation_space.shape
        assert isinstance(reward, float)
    finally:
        env.close()
