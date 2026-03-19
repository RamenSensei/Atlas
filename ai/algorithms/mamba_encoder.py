"""Mamba selective state-space encoder.

References
----------
- Gu, A. & Dao, T. (2024). "Mamba: Linear-Time Sequence Modeling with
  Selective State Spaces". ICLR 2024. https://arxiv.org/abs/2312.00752

Order-book histories are long sequences (e.g. ~360k tokens for an hour
of 100 Hz ticks) for which Transformer attention is prohibitive at
O(N^2). Mamba replaces attention with an input-dependent state-space
model

    h_{k+1} = A_bar h_k + B_bar x_k
    y_k     = C h_k

with O(N) complexity and O(d_state) memory while preserving content-
based selectivity (``B``, ``C`` and the discretisation step ``Delta``
are all functions of the input).

Implementation notes
--------------------
The reference Mamba kernel is written in Triton and runs an O(N)
parallel scan. This file provides a pure-PyTorch selective scan that is
still O(N) but with a Python ``for`` loop and so has a large constant
factor. It is sufficient for short observation windows (64–256 ticks)
and is intentionally readable; production code should use the official
kernel.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import torch
import torch.nn as nn
import torch.nn.functional as F

# =============================================================================
# SSM block
# =============================================================================


@dataclass
class MambaConfig:
    """Mamba block hyperparameters."""

    d_model: int = 64           # token embedding dimension
    d_state: int = 16           # SSM state dimension N (paper uses 16-64)
    d_conv: int = 4             # local conv kernel size
    expand: int = 2             # inner expansion factor
    dt_min: float = 0.001       # lower bound for Delta initialisation
    dt_max: float = 0.1
    dt_init_floor: float = 1e-4
    bias: bool = False


class MambaBlock(nn.Module):
    """Single Mamba layer: input-dependent SSM + 1D conv + gating.

    Input shape ``(batch, seq_len, d_model)``; output has the same shape.
    """

    def __init__(self, cfg: MambaConfig):
        super().__init__()
        self.cfg = cfg
        d = cfg.d_model
        d_inner = cfg.expand * d
        self.d_inner = d_inner

        # Input projection produces two streams: u (fed to SSM) and z
        # (gating stream, GLU-style).
        self.in_proj = nn.Linear(d, d_inner * 2, bias=cfg.bias)

        # Depthwise (groups=d_inner) 1D conv for short-range dependencies.
        self.conv1d = nn.Conv1d(
            in_channels=d_inner,
            out_channels=d_inner,
            kernel_size=cfg.d_conv,
            groups=d_inner,
            padding=cfg.d_conv - 1,
            bias=True,
        )

        # Input-dependent SSM parameters (Delta, B, C); called ``x_proj``
        # in the paper.
        self.x_proj = nn.Linear(d_inner, cfg.d_state * 2 + d_inner, bias=False)

        # Separate projection for the Delta bias (paper convention).
        self.dt_proj = nn.Linear(d_inner, d_inner, bias=True)
        self._init_dt(d_inner, cfg)

        # HiPPO-style real-valued ``A``. We store ``log(-A)`` so that the
        # learned matrix stays negative after ``-exp``.
        A = -torch.arange(1, cfg.d_state + 1, dtype=torch.float32)
        A_log = torch.log(-A)
        # One independent SSM per inner channel.
        self.A_log = nn.Parameter(A_log.repeat(d_inner, 1))  # (d_inner, d_state)
        self.D = nn.Parameter(torch.ones(d_inner))            # skip connection

        self.out_proj = nn.Linear(d_inner, d, bias=cfg.bias)

    def _init_dt(self, d_inner: int, cfg: MambaConfig) -> None:
        """Initialise ``Delta`` log-uniformly in ``[dt_min, dt_max]`` (paper Sec. 3.6)."""
        dt_init_std = cfg.d_state ** -0.5 * cfg.expand
        nn.init.uniform_(self.dt_proj.weight, -dt_init_std, dt_init_std)
        dt = torch.exp(
            torch.rand(d_inner) * (math.log(cfg.dt_max) - math.log(cfg.dt_min))
            + math.log(cfg.dt_min)
        ).clamp(min=cfg.dt_init_floor)
        # Inverse softplus so that softplus(bias) lands in [dt_min, dt_max].
        inv_dt = dt + torch.log(-torch.expm1(-dt))
        with torch.no_grad():
            self.dt_proj.bias.copy_(inv_dt)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        """Apply the block to ``(B, L, d_model)`` and return the same shape."""
        B, L, _ = x.shape

        # 1) Project to (u, z).
        proj = self.in_proj(x)  # (B, L, 2*d_inner)
        u, z = proj.chunk(2, dim=-1)

        # 2) Local 1D conv. Conv1d expects (B, C, L).
        u_c = u.transpose(1, 2)
        u_c = self.conv1d(u_c)[:, :, :L]  # drop right padding
        u_c = u_c.transpose(1, 2)
        u_c = F.silu(u_c)

        # 3) Selective SSM.
        y = self._selective_scan(u_c)

        # 4) Per-channel skip connection.
        y = y + self.D.view(1, 1, -1) * u_c

        # 5) GLU-style gating.
        y = y * F.silu(z)

        return self.out_proj(y)

    def _selective_scan(self, u: torch.Tensor) -> torch.Tensor:
        """Pure-PyTorch selective scan; O(L) compute, large constant.

        Implements zero-order-hold discretisation followed by a sequential
        update loop. The official kernel performs this with a parallel
        prefix sum; this version is acceptable when ``L`` is small
        (typical for order-book history windows).
        """
        B, L, d_inner = u.shape
        d_state = self.cfg.d_state

        proj = self.x_proj(u)  # (B, L, d_state*2 + d_inner)
        dt_raw, B_param, C_param = torch.split(
            proj, [d_inner, d_state, d_state], dim=-1,
        )
        # Softplus keeps Delta strictly positive.
        delta = F.softplus(self.dt_proj(dt_raw))  # (B, L, d_inner)

        # A < 0 for numerical stability.
        A = -torch.exp(self.A_log)  # (d_inner, d_state)

        # Zero-order-hold discretisation: A_bar = exp(Delta * A); B_bar ~= Delta * B.
        delta_A = delta.unsqueeze(-1) * A.view(1, 1, d_inner, d_state)
        A_hat = torch.exp(delta_A)
        B_hat = delta.unsqueeze(-1) * B_param.unsqueeze(-2)  # (B, L, d_inner, d_state)

        h = torch.zeros(B, d_inner, d_state, device=u.device, dtype=u.dtype)
        outputs = []
        for k in range(L):
            h = A_hat[:, k] * h + B_hat[:, k] * u[:, k].unsqueeze(-1)
            y_k = (h * C_param[:, k].unsqueeze(1)).sum(dim=-1)  # (B, d_inner)
            outputs.append(y_k)

        return torch.stack(outputs, dim=1)  # (B, L, d_inner)


# =============================================================================
# Full encoder
# =============================================================================


class MambaEncoder(nn.Module):
    """Stack of :class:`MambaBlock` layers producing a global representation.

    Example
    -------
    >>> enc = MambaEncoder(input_dim=50, d_model=64, n_layers=4)
    >>> feats = torch.randn(B, L, 50)
    >>> z = enc(feats)  # (B, d_model)
    """

    def __init__(
        self,
        input_dim: int,
        d_model: int = 64,
        d_state: int = 16,
        n_layers: int = 4,
        d_conv: int = 4,
        expand: int = 2,
        pool: str = "last",   # "last" or "mean"
    ):
        super().__init__()
        self.input_proj = nn.Linear(input_dim, d_model)
        cfg = MambaConfig(d_model=d_model, d_state=d_state, d_conv=d_conv, expand=expand)
        self.blocks = nn.ModuleList([MambaBlock(cfg) for _ in range(n_layers)])
        self.norms = nn.ModuleList([nn.LayerNorm(d_model) for _ in range(n_layers)])
        self.final_norm = nn.LayerNorm(d_model)
        self.pool = pool

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        """Encode ``(B, L, input_dim)`` to ``(B, d_model)``."""
        h = self.input_proj(x)
        for block, norm in zip(self.blocks, self.norms, strict=True):
            # Pre-norm residual.
            h = h + block(norm(h))
        h = self.final_norm(h)

        if self.pool == "last":
            return h[:, -1, :]  # causal: use the last token
        if self.pool == "mean":
            return h.mean(dim=1)
        raise ValueError(f"unknown pool: {self.pool}")
