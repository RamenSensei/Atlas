"""Synchronous gRPC client for the Rust ``order-gateway``.

The default Python gRPC stub is blocking; this wrapper exposes a small,
friendly API suitable for Gymnasium synchronous ``step`` loops::

    client = GatewayClient.connect("127.0.0.1:50051")
    book = client.get_book()
    resp = client.place_order(side="buy", price="50000", qty="0.1")
    client.cancel(order_id)

For asynchronous training (e.g. Ray RLlib) use ``grpc.aio`` instead.
"""

from __future__ import annotations

import time
import uuid
from dataclasses import dataclass
from typing import Iterator

import grpc

from ai.atlas_pb import control_plane_pb2 as pb
from ai.atlas_pb import control_plane_pb2_grpc as pb_grpc
from ai.atlas_pb import types_pb2 as t

# =============================================================================
# Domain objects (avoid leaking raw protobuf messages into RL code)
# =============================================================================


@dataclass(frozen=True)
class Level:
    """Order-book level. Price/qty are raw i64 with scale=8."""

    price_raw: int
    qty_raw: int


@dataclass(frozen=True)
class BookSnapshot:
    """Order-book snapshot with raw-int prices and quantities."""

    symbol: str
    bids: tuple[Level, ...]
    asks: tuple[Level, ...]

    @property
    def best_bid(self) -> Level | None:
        return self.bids[0] if self.bids else None

    @property
    def best_ask(self) -> Level | None:
        return self.asks[0] if self.asks else None

    @property
    def mid_raw(self) -> int | None:
        """Mid price as raw i64 (scale=8); ``None`` if one side is empty."""
        if not (self.bids and self.asks):
            return None
        return (self.bids[0].price_raw + self.asks[0].price_raw) // 2

    @property
    def spread_raw(self) -> int | None:
        if not (self.bids and self.asks):
            return None
        return self.asks[0].price_raw - self.bids[0].price_raw

    @property
    def is_crossed(self) -> bool:
        if not (self.bids and self.asks):
            return False
        return self.bids[0].price_raw >= self.asks[0].price_raw


@dataclass(frozen=True)
class ExecResult:
    """Result of ``PlaceOrder`` / ``CancelOrder``."""

    order_id_hex: str
    exec_type: str         # e.g. "EXEC_TYPE_NEW", "EXEC_TYPE_REJECTED"
    remaining_raw: int
    rejected: bool


# =============================================================================
# Client
# =============================================================================


class GatewayClient:
    """Synchronous gRPC client for the Rust order-gateway.

    Example
    -------
    >>> with GatewayClient.connect("127.0.0.1:50051") as c:
    ...     book = c.get_book()
    ...     r = c.place_order("buy", "50000", "0.1")
    """

    def __init__(self, channel: grpc.Channel, stub: pb_grpc.ControlPlaneStub):
        self._channel = channel
        self._stub = stub

    @classmethod
    def connect(cls, target: str, timeout: float = 5.0) -> "GatewayClient":
        channel = grpc.insecure_channel(target)
        # Force the channel to actually connect; raises grpc.FutureTimeoutError
        # if not ready within ``timeout`` seconds.
        grpc.channel_ready_future(channel).result(timeout=timeout)
        stub = pb_grpc.ControlPlaneStub(channel)
        return cls(channel, stub)

    def __enter__(self) -> "GatewayClient":
        return self

    def __exit__(self, *args) -> None:
        self.close()

    def close(self) -> None:
        self._channel.close()

    # -------------------------------------------------------------------------
    # API methods
    # -------------------------------------------------------------------------

    def health(self) -> str:
        resp = self._stub.HealthCheck(pb.HealthCheckRequest())
        return resp.status

    def get_book(self, symbol: str = "BTC-USD", depth: int = 50) -> BookSnapshot:
        """Fetch a single book snapshot.

        Reads the first frame of ``SubscribeBook`` and immediately drops
        the stream. The server returns the most recently broadcast
        snapshot when no new update is available.
        """
        req = pb.SubscribeBookRequest(
            symbol=t.Symbol(value=symbol),
            depth=depth,
        )
        stream = self._stub.SubscribeBook(req, timeout=2.0)
        first = next(stream)
        # The stream is garbage-collected once we drop the reference.
        return _pb_to_snapshot(first)

    def place_order(
        self,
        side: str,
        price: str,
        qty: str,
        symbol: str = "BTC-USD",
        order_type: str = "limit",
        tif: str = "gtc",
        client_id: str | None = None,
    ) -> ExecResult:
        cid = client_id or f"rl-{uuid.uuid4().hex[:12]}"
        req = pb.PlaceOrderRequest(
            client_id=t.ClientOrderId(value=cid),
            symbol=t.Symbol(value=symbol),
            side=_side_to_enum(side),
            order_type=_otype_to_enum(order_type),
            tif=_tif_to_enum(tif),
            price=t.Price(value=price),
            qty=t.Qty(value=qty),
        )
        resp = self._stub.PlaceOrder(req, timeout=2.0)
        return ExecResult(
            order_id_hex=format(resp.order_id.raw, "016x"),
            exec_type=t.ExecType.Name(resp.initial_report.exec_type),
            remaining_raw=_qty_raw(resp.initial_report.remaining),
            rejected=resp.initial_report.exec_type == t.EXEC_TYPE_REJECTED,
        )

    def cancel(self, order_id_hex: str) -> ExecResult:
        req = pb.CancelOrderRequest(order_id=t.OrderId(raw=int(order_id_hex, 16)))
        resp = self._stub.CancelOrder(req, timeout=2.0)
        return ExecResult(
            order_id_hex=order_id_hex,
            exec_type=t.ExecType.Name(resp.report.exec_type),
            remaining_raw=_qty_raw(resp.report.remaining),
            rejected=False,
        )

    def toggle_kill_switch(self, on: bool, actor: str = "rl") -> bool:
        req = pb.ToggleKillSwitchRequest(on=on, actor=actor)
        resp = self._stub.ToggleKillSwitch(req, timeout=2.0)
        return resp.current

    def subscribe_book(self, symbol: str = "BTC-USD") -> Iterator[BookSnapshot]:
        """Iterate over a long-lived book-snapshot stream.

        This is a gRPC server-streaming call; the synchronous Python API
        blocks the calling thread. Use ``grpc.aio`` or a dedicated thread
        for asynchronous training.
        """
        req = pb.SubscribeBookRequest(symbol=t.Symbol(value=symbol), depth=50)
        for pb_msg in self._stub.SubscribeBook(req):
            yield _pb_to_snapshot(pb_msg)


# =============================================================================
# proto <-> python helpers
# =============================================================================


def _pb_to_snapshot(pb_msg: t.BookSnapshot) -> BookSnapshot:
    return BookSnapshot(
        symbol=pb_msg.symbol.value,
        bids=tuple(_pb_to_level(l) for l in pb_msg.bids),
        asks=tuple(_pb_to_level(l) for l in pb_msg.asks),
    )


def _pb_to_level(pb_level: t.Level) -> Level:
    return Level(
        price_raw=_price_raw(pb_level.price),
        qty_raw=_qty_raw(pb_level.qty),
    )


def _price_raw(p: t.Price) -> int:
    """Convert a proto ``Price.value`` decimal string to raw i64 (scale=8)."""
    if not p.value:
        return 0
    return _decimal_str_to_raw(p.value, scale=8)


def _qty_raw(q: t.Qty) -> int:
    if not q.value:
        return 0
    return _decimal_str_to_raw(q.value, scale=8)


def _decimal_str_to_raw(s: str, scale: int) -> int:
    """Parse a decimal string into a fixed-point integer.

    Examples (``scale=8``)::

        "50000.12345678" -> 5000012345678
        "100"            -> 10000000000
    """
    if "." in s:
        int_part, frac_part = s.split(".", 1)
    else:
        int_part, frac_part = s, ""
    sign = -1 if int_part.startswith("-") else 1
    int_part = int_part.lstrip("-+")

    frac_part = frac_part.ljust(scale, "0")[:scale]
    return sign * (int(int_part) * 10**scale + int(frac_part or 0))


def _side_to_enum(s: str) -> int:
    return {"buy": t.SIDE_BUY, "sell": t.SIDE_SELL}[s.lower()]


def _otype_to_enum(s: str) -> int:
    return {
        "limit": t.ORDER_TYPE_LIMIT,
        "market": t.ORDER_TYPE_MARKET,
        "ioc": t.ORDER_TYPE_IOC,
        "fok": t.ORDER_TYPE_FOK,
        "post_only": t.ORDER_TYPE_POST_ONLY,
    }[s.lower()]


def _tif_to_enum(s: str) -> int:
    return {
        "gtc": t.TIME_IN_FORCE_GTC,
        "day": t.TIME_IN_FORCE_DAY,
        "ioc": t.TIME_IN_FORCE_IOC,
        "fok": t.TIME_IN_FORCE_FOK,
    }[s.lower()]
