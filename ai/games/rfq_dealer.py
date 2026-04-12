"""
ai/games/rfq_dealer.py — RFQ dealer imperfect-information game.

RFQ (Request For Quote) is the standard OTC / interbank trading workflow:
    1. The client wants to buy or sell an asset.
    2. The client requests quotes from N dealers.
    3. Each dealer responds with a quote (private info: inventory + valuation).
    4. The client picks the best quote, or rejects all.

Why this is a good frontier test bed:
- Imperfect information (dealers do not see each other's inventories).
- Multi-player (two dealers in this implementation).
- Highly relevant to real markets: dealer-RFQ is the core of bank FICC desks.
- Suitable for CFR (Counterfactual Regret Minimization) - same family as Pluribus.
- Simpler than poker (small state space) but with the same mathematical structure.

Game tree (Phase 7 simplified version):
    Chance:     client side (buy/sell, 50/50)
                dealer A's private inventory (short/flat/long)
                dealer B's private inventory
    Dealer A:   choose quote in {tight, mid, wide, refuse}
    Dealer B:   same as above
    Client:     pick A, B, or refuse (based on observed quotes)
    Reward:     dealer profit = (exec price - fair price) * sign * qty
                client profit = (fair price - exec price) * sign * qty (symmetric)

Implementation:
- GameTree: dict-style info_set -> action; supports traversal.
- RFQState bundles chance outcomes, public info, and private info.
- enumerate_terminals + leaf-level payoff computation.
- Can be consumed by Deep CFR / PSRO.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import IntEnum
from itertools import product
from typing import Iterator


# =============================================================================
# Game actions & states
# =============================================================================


class Side(IntEnum):
    """Direction the client wants to trade."""

    BUY = 0
    SELL = 1


class Inventory(IntEnum):
    """Dealer's private inventory state."""

    SHORT = 0     # short position - prefers to buy back
    FLAT = 1
    LONG = 2      # long position - prefers to sell


class Quote(IntEnum):
    """Dealer quote tiers."""

    TIGHT = 0     # tight spread (favorable to client)
    MID = 1
    WIDE = 2      # wide spread (unfavorable to client)
    REFUSE = 3    # refuse to quote


class ClientChoice(IntEnum):
    """Which dealer the client picks (or refuse all)."""

    A = 0
    B = 1
    REFUSE = 2


# Integer-encoded action lists (convenient for CFR).
DEALER_ACTIONS = list(Quote)
CLIENT_ACTIONS = list(ClientChoice)
N_DEALER_ACTIONS = len(DEALER_ACTIONS)
N_CLIENT_ACTIONS = len(CLIENT_ACTIONS)


# =============================================================================
# RFQState: flattened chance + action sequence
# =============================================================================


@dataclass(frozen=True)
class RFQState:
    """
    Complete state of an RFQ game instance.

    Chance: client side + private inventories of both dealers.
    Decisions: dealer A quote -> dealer B quote -> client choice.
    """

    side: Side
    inv_a: Inventory
    inv_b: Inventory
    quote_a: Quote | None = None
    quote_b: Quote | None = None
    client_choice: ClientChoice | None = None

    # -- Information sets --
    def info_set_dealer_a(self) -> tuple:
        """Dealer A's view: side + own inventory."""
        return ("A", int(self.side), int(self.inv_a))

    def info_set_dealer_b(self) -> tuple:
        """Dealer B's view: side + own inventory + A's quote."""
        return ("B", int(self.side), int(self.inv_b), int(self.quote_a or 0))

    def info_set_client(self) -> tuple:
        """Client's view: side + both quotes."""
        return ("C", int(self.side), int(self.quote_a or 0), int(self.quote_b or 0))

    def is_terminal(self) -> bool:
        return self.client_choice is not None


# =============================================================================
# Payoff
# =============================================================================


def quote_to_price_offset(quote: Quote) -> float:
    """
    Quote -> price offset relative to mid (in 1/10^4 bps).
    TIGHT = 1 bp, MID = 5 bps, WIDE = 20 bps, REFUSE = inf.
    """
    return {
        Quote.TIGHT: 1.0,
        Quote.MID: 5.0,
        Quote.WIDE: 20.0,
        Quote.REFUSE: float("inf"),
    }[quote]


def inventory_pref_bonus(inv: Inventory, side: Side) -> float:
    """
    Dealer inventory-preference bonus:
        Client BUY (=> dealer sells) and dealer LONG -> +bonus
        Client SELL (=> dealer buys) and dealer SHORT -> +bonus
        Otherwise zero, with penalties for unfavorable directions.
    """
    if side == Side.BUY and inv == Inventory.LONG:
        return 3.0
    if side == Side.SELL and inv == Inventory.SHORT:
        return 3.0
    if side == Side.BUY and inv == Inventory.SHORT:
        return -3.0  # already short and selling more -> worse
    if side == Side.SELL and inv == Inventory.LONG:
        return -3.0
    return 0.0


def compute_payoffs(state: RFQState) -> tuple[float, float, float]:
    """
    Given a terminal state, return (dealer_a_reward, dealer_b_reward, client_reward).

    Rules:
    - If the client picks A: dealer A earns quote_a spread + own inventory bonus,
      dealer B earns 0, client loses quote_a spread.
    - REFUSE: all zero.
    """
    assert state.client_choice is not None
    if state.client_choice == ClientChoice.REFUSE:
        return 0.0, 0.0, 0.0

    chosen_dealer = state.client_choice
    chosen_quote = state.quote_a if chosen_dealer == ClientChoice.A else state.quote_b
    chosen_inv = state.inv_a if chosen_dealer == ClientChoice.A else state.inv_b

    if chosen_quote == Quote.REFUSE:
        # Picked a dealer who refused to quote -> rejected trade.
        return 0.0, 0.0, 0.0

    spread = quote_to_price_offset(chosen_quote)
    # Client pays the spread (assume size=1) -> -spread
    client_reward = -spread

    # Dealer earns the spread + own inventory bonus
    dealer_reward = spread + inventory_pref_bonus(chosen_inv, state.side)

    if chosen_dealer == ClientChoice.A:
        return dealer_reward, 0.0, client_reward
    return 0.0, dealer_reward, client_reward


# =============================================================================
# RFQGame: full game-tree traversal
# =============================================================================


@dataclass
class RFQGame:
    """Full RFQ game (a test bed for CFR/PSRO)."""

    def all_chance_outcomes(self) -> Iterator[tuple[Side, Inventory, Inventory, float]]:
        """
        Distribution over chance nodes:
        - side: uniform 50/50
        - inv_a, inv_b: uniform 1/3 each
        2 x 3 x 3 = 18 combinations, each with probability 1/18.
        """
        p = 1.0 / 18.0
        for side in [Side.BUY, Side.SELL]:
            for ia, ib in product(Inventory, Inventory):
                yield side, ia, ib, p

    def enumerate_terminals(self) -> Iterator[tuple[RFQState, float]]:
        """
        Iterate all terminal states with their prior probability (chance only;
        action probabilities are determined by the strategies).
        """
        for side, ia, ib, p in self.all_chance_outcomes():
            for qa in DEALER_ACTIONS:
                for qb in DEALER_ACTIONS:
                    for cc in CLIENT_ACTIONS:
                        s = RFQState(
                            side=side, inv_a=ia, inv_b=ib,
                            quote_a=qa, quote_b=qb, client_choice=cc,
                        )
                        yield s, p

    # -------------------------------------------------------------------------
    # Strategy representation: dict[info_set tuple -> action probs]
    # -------------------------------------------------------------------------

    def evaluate(
        self,
        strat_a: dict[tuple, list[float]],
        strat_b: dict[tuple, list[float]],
        strat_c: dict[tuple, list[float]],
    ) -> tuple[float, float, float]:
        """
        Compute the expected payoffs (a, b, c) under the given strategies.

        Traverses all chance x dealer_a x dealer_b x client combinations,
        weighted by probability.
        """
        exp_a = exp_b = exp_c = 0.0
        for side, ia, ib, p_chance in self.all_chance_outcomes():
            # Dealer A decision
            info_a = ("A", int(side), int(ia))
            probs_a = strat_a.get(info_a, [1.0 / N_DEALER_ACTIONS] * N_DEALER_ACTIONS)
            for qa_idx, p_qa in enumerate(probs_a):
                if p_qa <= 0:
                    continue
                # Dealer B decision (depends on qa)
                info_b = ("B", int(side), int(ib), qa_idx)
                probs_b = strat_b.get(info_b, [1.0 / N_DEALER_ACTIONS] * N_DEALER_ACTIONS)
                for qb_idx, p_qb in enumerate(probs_b):
                    if p_qb <= 0:
                        continue
                    # Client decision (depends on qa, qb)
                    info_c = ("C", int(side), qa_idx, qb_idx)
                    probs_c = strat_c.get(info_c, [1.0 / N_CLIENT_ACTIONS] * N_CLIENT_ACTIONS)
                    for cc_idx, p_cc in enumerate(probs_c):
                        if p_cc <= 0:
                            continue
                        state = RFQState(
                            side=side, inv_a=ia, inv_b=ib,
                            quote_a=Quote(qa_idx), quote_b=Quote(qb_idx),
                            client_choice=ClientChoice(cc_idx),
                        )
                        ra, rb, rc = compute_payoffs(state)
                        prob = p_chance * p_qa * p_qb * p_cc
                        exp_a += prob * ra
                        exp_b += prob * rb
                        exp_c += prob * rc

        return exp_a, exp_b, exp_c
