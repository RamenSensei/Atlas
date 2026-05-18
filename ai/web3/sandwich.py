"""
ai/web3/sandwich.py — MEV sandwich-attack simulator.

The classic MEV (Maximum Extractable Value) attack:
    1. Attacker spots a large victim swap (X -> Y) in the mempool that will
       move the price.
    2. Attacker front-runs: places the same-direction swap before the victim,
       pushing the price further against the victim.
    3. Victim trades at the worse price.
    4. Attacker back-runs: swaps the opposite direction to return the price
       toward its starting point, extracting the difference.

Net result:
- Attacker pockets a portion of the victim's loss.
- Victim pays excess slippage.
- The pool is essentially restored (X*Y=k holds).

Math (fixed victim_dx, optimize attacker_dx for max profit), simplified from
Daian et al. (2019) "Flash Boys 2.0":
    1. Front-run: attacker swaps dx_a -> dy_a.
    2. Victim swaps dx_v -> dy_v on the new pool.
    3. Back-run: attacker swaps dy_a back to dx_a'.
    4. attacker_profit = dx_a' - dx_a (in token X).

Mitigations:
- Flashbots private mempool (2022+).
- CoW Swap uniform clearing price (2023+).
- Anoma intent-based architectures (2024+).

This file implements the attacker and quantifies the victim's loss.
"""

from __future__ import annotations

from dataclasses import dataclass

from ai.web3.amm_py import ConstantProductPool


@dataclass
class SandwichResult:
    """Outcome of a sandwich-attack execution."""

    attacker_frontrun_dx: float
    attacker_frontrun_dy: float
    victim_dx: float
    victim_dy_actual: float
    victim_dy_no_sandwich: float  # what the victim would have received without the attack
    victim_loss: float            # = victim_dy_no_sandwich - victim_dy_actual
    attacker_backrun_dy: float
    attacker_backrun_dx: float
    attacker_profit_x: float
    is_profitable_for_attacker: bool


@dataclass
class SandwichAttacker:
    """
    Sandwich attacker.

    Usage:
        atk = SandwichAttacker(max_frontrun_size=100.0, gas_cost_x=0.1)
        result = atk.execute(pool, victim_dx=50.0)
        if result.is_profitable_for_attacker:
            print(f"attacker profit: {result.attacker_profit_x:.4f} X")
            print(f"victim loss:     {result.victim_loss:.4f} Y")
    """

    # Upper bound for the front-run size search (in token X).
    max_frontrun_size: float = 1000.0
    # Attacker's gas (two swaps).
    gas_cost_x: float = 0.0
    # Ternary-search iterations.
    search_iters: int = 30

    def execute(
        self, pool: ConstantProductPool, victim_dx: float
    ) -> SandwichResult:
        """
        For a given victim_dx, search the optimal frontrun_dx and simulate
        the full sandwich.
        """
        # 0) Victim's output if not sandwiched (uses current pool quote).
        victim_dy_no_atk = pool.quote_x_to_y(victim_dx)

        # 1) Search for the optimal front-run size.
        best_frontrun, best_profit = self._search_optimal_frontrun(pool, victim_dx)

        # 2) Execute the full three-leg sandwich on a copy of the pool to
        # avoid mutating external state.
        sim = ConstantProductPool(
            reserve_x=pool.reserve_x,
            reserve_y=pool.reserve_y,
            fee_bps=pool.fee_bps,
            total_shares=pool.total_shares,
        )

        if best_frontrun <= 0:
            # Not profitable - return a zero-attack result.
            return SandwichResult(
                attacker_frontrun_dx=0.0,
                attacker_frontrun_dy=0.0,
                victim_dx=victim_dx,
                victim_dy_actual=victim_dy_no_atk,
                victim_dy_no_sandwich=victim_dy_no_atk,
                victim_loss=0.0,
                attacker_backrun_dy=0.0,
                attacker_backrun_dx=0.0,
                attacker_profit_x=0.0,
                is_profitable_for_attacker=False,
            )

        # Frontrun
        frontrun_dy = sim.swap_x_to_y(best_frontrun)
        # Victim swap on the moved pool
        victim_dy = sim.swap_x_to_y(victim_dx)
        # Backrun: swap frontrun_dy back to X
        backrun_dx = sim.swap_y_to_x(frontrun_dy)
        # Net profit
        net = backrun_dx - best_frontrun - self.gas_cost_x

        return SandwichResult(
            attacker_frontrun_dx=best_frontrun,
            attacker_frontrun_dy=frontrun_dy,
            victim_dx=victim_dx,
            victim_dy_actual=victim_dy,
            victim_dy_no_sandwich=victim_dy_no_atk,
            victim_loss=max(0.0, victim_dy_no_atk - victim_dy),
            attacker_backrun_dy=frontrun_dy,
            attacker_backrun_dx=backrun_dx,
            attacker_profit_x=net,
            is_profitable_for_attacker=net > 0,
        )

    # -------------------------------------------------------------------------
    # Internal: optimal frontrun search
    # -------------------------------------------------------------------------

    def _search_optimal_frontrun(
        self, pool: ConstantProductPool, victim_dx: float
    ) -> tuple[float, float]:
        def profit_for(frontrun_dx: float) -> float:
            if frontrun_dx <= 0:
                return -1e18
            sim = ConstantProductPool(
                reserve_x=pool.reserve_x,
                reserve_y=pool.reserve_y,
                fee_bps=pool.fee_bps,
            )
            try:
                dy_f = sim.swap_x_to_y(frontrun_dx)
                _ = sim.swap_x_to_y(victim_dx)
                dx_b = sim.swap_y_to_x(dy_f)
            except ValueError:
                return -1e18
            return dx_b - frontrun_dx - self.gas_cost_x

        lo, hi = 1e-9, self.max_frontrun_size
        best_x = 0.0
        best_y = 0.0
        for _ in range(self.search_iters):
            m1 = lo + (hi - lo) / 3.0
            m2 = hi - (hi - lo) / 3.0
            f1 = profit_for(m1)
            f2 = profit_for(m2)
            if f1 > best_y:
                best_y = f1
                best_x = m1
            if f2 > best_y:
                best_y = f2
                best_x = m2
            if f1 < f2:
                lo = m1
            else:
                hi = m2
        return best_x, best_y
