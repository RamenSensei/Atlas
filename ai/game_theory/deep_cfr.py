"""
ai/game_theory/deep_cfr.py — Deep Counterfactual Regret Minimization.

Reference:
    Brown, N. et al. (2019). "Deep Counterfactual Regret Minimization". ICML.
    https://arxiv.org/abs/1811.00164

Vanilla CFR (Zinkevich 2007) requires a full game-tree traversal, which is
infeasible for large games (chess, poker). Deep CFR uses neural networks to
approximate regret and strategy and scales to large games; Pluribus (2019)
applied similar ideas to 6-player no-limit Texas hold'em.

Algorithm sketch:
    Two networks:
      1. Regret network R_theta(I, a): predicts cumulative regret of action a
         at infoset I.
      2. Strategy network S_phi(I, a): predicts the time-average mixed strategy.

    Main loop (per iteration):
      1. For each player p, repeatedly run traverse(game_root, traverser=p).
         Each traversal samples (info_set, action_probs) into advantage memory.
      2. Maintain memory via reservoir sampling.
      3. Retrain R_theta_p on the memory.
      4. Add the current mixed strategy derived from R_theta_p to memory M_pi.
      5. Train S_phi on M_pi.

    Output S_phi (average strategy) approximates Nash.

Math:
    Classic CFR regret update:
        R_T(I, a) = sum_t (CFV(I, a, sigma_t) - CFV(I, sigma_t))

    Deep CFR fits R(I, a) with a NN trained on Monte-Carlo samples.

This implementation is a simplified "linear CFR" variant (linear regret
weighting) with a tabular solver targeted at the small RFQ game. The NN
extension is left as a stub; full training (requires torch) lives in
training/.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np


# =============================================================================
# Tabular CFR (reference implementation, torch-free)
# -----------------------------------------------------------------------------
# Phase 7 uses tabular CFR on the small-state RFQ game to validate correctness.
# Deep CFR exposes an NN-friendly interface; real training scripts live in
# training/ and depend on torch.
# =============================================================================


@dataclass
class CFRNode:
    """Cumulative regret and strategy for a single information set."""

    n_actions: int
    regret_sum: np.ndarray = field(init=False)
    strategy_sum: np.ndarray = field(init=False)

    def __post_init__(self) -> None:
        self.regret_sum = np.zeros(self.n_actions)
        self.strategy_sum = np.zeros(self.n_actions)

    def current_strategy(self) -> np.ndarray:
        """Current sigma(I) = positive regret normalized (same as RegretMatcher)."""
        pos = np.maximum(0.0, self.regret_sum)
        s = pos.sum()
        if s > 1e-12:
            return pos / s
        return np.full(self.n_actions, 1.0 / self.n_actions)

    def average_strategy(self) -> np.ndarray:
        """Time-average sigma_bar(I)."""
        s = self.strategy_sum.sum()
        if s > 1e-12:
            return self.strategy_sum / s
        return np.full(self.n_actions, 1.0 / self.n_actions)


# =============================================================================
# Tabular CFR solver for the RFQ game
# =============================================================================


@dataclass
class TabularCFRForRFQ:
    """
    Tabular CFR solver for ai/games/rfq_dealer.RFQGame.

    Usage:
        from ai.games.rfq_dealer import RFQGame
        from ai.game_theory.deep_cfr import TabularCFRForRFQ
        solver = TabularCFRForRFQ(RFQGame())
        solver.train(iterations=2000)
        avg_strats = solver.average_strategies()  # dict[info_set, probs]

    `avg_strats` approximates a Nash equilibrium.
    """

    game: object  # RFQGame
    nodes: dict[tuple, CFRNode] = field(default_factory=dict)
    iters: int = 0

    # -------------------------------------------------------------------------
    # Node management
    # -------------------------------------------------------------------------

    def _get_node(self, info_set: tuple, n_actions: int) -> CFRNode:
        if info_set not in self.nodes:
            self.nodes[info_set] = CFRNode(n_actions=n_actions)
        return self.nodes[info_set]

    # -------------------------------------------------------------------------
    # CFR main loop
    # -------------------------------------------------------------------------

    def train(self, iterations: int = 1000) -> list[float]:
        """
        Run `iterations` CFR sweeps. Returns the exploitability estimate
        (best-response gap on the current average strategy) recorded every
        few iterations.
        """
        from ai.games.rfq_dealer import (
            CLIENT_ACTIONS,
            DEALER_ACTIONS,
            ClientChoice,
            Inventory,
            Quote,
            RFQState,
            Side,
            compute_payoffs,
        )

        history: list[float] = []
        # CFR is run for player 1 = Dealer A, player 2 = Dealer B.
        # The Client is a zero-sum opponent (loss = dealer reward) and is
        # trained jointly.

        for it in range(iterations):
            # Traverse the full game tree, accumulating regret over every chance outcome.
            for side, ia, ib, p_chance in self.game.all_chance_outcomes():
                # Information sets for the three players.
                info_a = ("A", int(side), int(ia))
                info_b_template = ("B", int(side), int(ib))  # add qa below

                # Dealer A current strategy
                node_a = self._get_node(info_a, len(DEALER_ACTIONS))
                sigma_a = node_a.current_strategy()

                # Counterfactual value of each Dealer A action
                cf_value_a = np.zeros(len(DEALER_ACTIONS))
                for qa_idx, qa in enumerate(DEALER_ACTIONS):
                    info_b = info_b_template + (qa_idx,)
                    node_b = self._get_node(info_b, len(DEALER_ACTIONS))
                    sigma_b = node_b.current_strategy()

                    # Counterfactual value of each Dealer B action
                    cf_value_b = np.zeros(len(DEALER_ACTIONS))
                    for qb_idx, qb in enumerate(DEALER_ACTIONS):
                        info_c = ("C", int(side), qa_idx, qb_idx)
                        node_c = self._get_node(info_c, len(CLIENT_ACTIONS))
                        sigma_c = node_c.current_strategy()

                        # Payoffs for each client action
                        client_payoffs = np.zeros(len(CLIENT_ACTIONS))
                        a_payoffs_per_c = np.zeros(len(CLIENT_ACTIONS))
                        b_payoffs_per_c = np.zeros(len(CLIENT_ACTIONS))
                        for cc_idx, cc in enumerate(CLIENT_ACTIONS):
                            state = RFQState(
                                side=side, inv_a=ia, inv_b=ib,
                                quote_a=qa, quote_b=qb, client_choice=cc,
                            )
                            ra, rb, rc = compute_payoffs(state)
                            a_payoffs_per_c[cc_idx] = ra
                            b_payoffs_per_c[cc_idx] = rb
                            client_payoffs[cc_idx] = rc

                        # Client value under sigma_c
                        v_c = float(sigma_c @ client_payoffs)
                        # Accumulate client regret
                        node_c.regret_sum += p_chance * (client_payoffs - v_c)
                        node_c.strategy_sum += p_chance * sigma_c

                        # Dealer A/B expected payoffs at (qa, qb) under sigma_c
                        cf_value_b[qb_idx] = float(sigma_c @ b_payoffs_per_c)
                        # Dealer A value at fixed qa averaged over sigma_b (accumulated below)
                        cf_value_a[qa_idx] += sigma_b[qb_idx] * float(sigma_c @ a_payoffs_per_c)

                    # Accumulate Dealer B regret
                    v_b = float(sigma_b @ cf_value_b)
                    node_b.regret_sum += p_chance * (cf_value_b - v_b)
                    node_b.strategy_sum += p_chance * sigma_b

                # Accumulate Dealer A regret
                v_a = float(sigma_a @ cf_value_a)
                node_a.regret_sum += p_chance * (cf_value_a - v_a)
                node_a.strategy_sum += p_chance * sigma_a

            self.iters += 1

            # Periodically record exploitability
            if (it + 1) % max(iterations // 50, 1) == 0:
                history.append(self._estimate_exploitability())

        return history

    # -------------------------------------------------------------------------
    # Output
    # -------------------------------------------------------------------------

    def average_strategies(self) -> dict[tuple, np.ndarray]:
        """Time-average strategy for every information set."""
        return {k: node.average_strategy() for k, node in self.nodes.items()}

    def current_strategies(self) -> dict[tuple, np.ndarray]:
        return {k: node.current_strategy() for k, node in self.nodes.items()}

    def _estimate_exploitability(self) -> float:
        """
        Estimate Dealer A's best-response gain against the current average
        strategy.
        """
        from ai.games.rfq_dealer import (
            DEALER_ACTIONS,
            N_DEALER_ACTIONS,
            N_CLIENT_ACTIONS,
        )

        avg = self.average_strategies()
        strat_a = {k: list(v) for k, v in avg.items() if k[0] == "A"}
        strat_b = {k: list(v) for k, v in avg.items() if k[0] == "B"}
        strat_c = {k: list(v) for k, v in avg.items() if k[0] == "C"}

        # Current value
        a_val, b_val, _ = self.game.evaluate(strat_a, strat_b, strat_c)

        # Best-response brute force over Dealer A's pure strategies.
        # Dealer A has 6 info sets x 4 actions = 4^6 = 4096 pure strategies.
        return self._brute_force_br_gap(strat_a, strat_b, strat_c, "A")

    def _brute_force_br_gap(self, sa, sb, sc, who: str) -> float:
        """
        Brute-force best-response gap: with (sb, sc) fixed, find a pure
        strategy for Dealer A that maximizes reward; gap = best - current.
        """
        from ai.games.rfq_dealer import DEALER_ACTIONS, Inventory, Side

        # Current value
        cur_a, cur_b, _ = self.game.evaluate(sa, sb, sc)
        current = cur_a if who == "A" else cur_b

        # Enumerate all pure strategies for Dealer A.
        # Info sets: (side in 2, inv_a in 3) -> 6 info sets, 4 actions each.
        # Since info sets are independent, choose the best action greedily per info set.
        n_act = len(DEALER_ACTIONS)
        new_strat = dict(sa)
        best_val = current
        for side in [Side.BUY, Side.SELL]:
            for inv in Inventory:
                key = (who, int(side), int(inv))
                # Try every pure action
                best_a = 0
                best_v = -1e18
                for a_idx in range(n_act):
                    pure = [0.0] * n_act
                    pure[a_idx] = 1.0
                    new_strat[key] = pure
                    if who == "A":
                        v, _, _ = self.game.evaluate(new_strat, sb, sc)
                    else:
                        _, v, _ = self.game.evaluate(sa, new_strat, sc)
                    if v > best_v:
                        best_v = v
                        best_a = a_idx
                pure = [0.0] * n_act
                pure[best_a] = 1.0
                new_strat[key] = pure
        if who == "A":
            best_val, _, _ = self.game.evaluate(new_strat, sb, sc)
        else:
            _, best_val, _ = self.game.evaluate(sa, new_strat, sc)
        return max(0.0, best_val - current)
