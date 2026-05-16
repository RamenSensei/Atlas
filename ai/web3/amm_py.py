"""
ai/web3/amm_py.py — Python-side CPMM (matches Rust crate's math).

The Rust `crates/amm-sim` provides a full CPMM implementation, but the Python
AI layer (arbitrage / MEV) calls it frequently and FFI overhead dominates.
This is a Python re-implementation with identical math; float precision is
adequate for simulations.

Math (identical to the Rust version):
    swap dx -> dy:
        dx_eff = dx * (1 - fee)
        dy = y * dx_eff / (x + dx_eff)
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass
class ConstantProductPool:
    """Python-side V2 CPMM."""

    reserve_x: float
    reserve_y: float
    fee_bps: float = 30  # 0.3%
    total_shares: float = 0.0

    @classmethod
    def create(cls, x: float, y: float, fee_bps: float = 30) -> "ConstantProductPool":
        """Initialize with sqrt(x*y) LP shares."""
        p = cls(reserve_x=x, reserve_y=y, fee_bps=fee_bps)
        p.total_shares = (x * y) ** 0.5
        return p

    def k(self) -> float:
        return self.reserve_x * self.reserve_y

    def price(self) -> float:
        """y / x - token X priced in token Y."""
        return self.reserve_y / max(self.reserve_x, 1e-18)

    # -- quote ----------------------------------------------------------------

    def quote_x_to_y(self, dx: float) -> float:
        """For dx of X, return the amount of Y received (fee included)."""
        if dx <= 0:
            return 0.0
        dx_eff = dx * (1 - self.fee_bps / 10_000)
        return self.reserve_y * dx_eff / (self.reserve_x + dx_eff)

    def quote_y_to_x(self, dy: float) -> float:
        if dy <= 0:
            return 0.0
        dy_eff = dy * (1 - self.fee_bps / 10_000)
        return self.reserve_x * dy_eff / (self.reserve_y + dy_eff)

    # -- execute swap ---------------------------------------------------------

    def swap_x_to_y(self, dx: float, min_out: float = 0.0) -> float:
        out = self.quote_x_to_y(dx)
        if out < min_out:
            raise ValueError(f"slippage: out={out:.6f} < min_out={min_out:.6f}")
        self.reserve_x += dx
        self.reserve_y -= out
        return out

    def swap_y_to_x(self, dy: float, min_out: float = 0.0) -> float:
        out = self.quote_y_to_x(dy)
        if out < min_out:
            raise ValueError(f"slippage: out={out:.6f} < min_out={min_out:.6f}")
        self.reserve_y += dy
        self.reserve_x -= out
        return out


def impermanent_loss_pct(price_ratio: float) -> float:
    """IL(r) = 2*sqrt(r)/(1+r) - 1 (negative values indicate a loss)."""
    if price_ratio <= 0:
        return 0.0
    return 2.0 * (price_ratio ** 0.5) / (1 + price_ratio) - 1.0
