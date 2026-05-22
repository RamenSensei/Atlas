"""
app/settings.py — env-driven runtime configuration.

Centralizing config in one module keeps env-var names discoverable and
avoids re-parsing the environment per request. The ``Settings`` dataclass
is loaded once at startup and cached.
"""

from __future__ import annotations

import os
from dataclasses import dataclass, field
from functools import lru_cache


# =============================================================================
# Defaults
# =============================================================================


# CORS allowlist for browser callers. The UI is served from the Vite dev
# server (``5173``) in dev and from the Go control-plane (``9091``) in
# prod-style runs. Anything else 4xx-ed.
_DEFAULT_CORS_ORIGINS: tuple[str, ...] = (
    "http://localhost:5173",
    "http://localhost:9091",
)


# =============================================================================
# Settings
# =============================================================================


@dataclass(frozen=True)
class Settings:
    """
    Immutable, cached configuration. Populate via :func:`get_settings`.

    All fields default to safe local-dev values; production overrides come
    from environment variables prefixed ``AI_GATEWAY_*``.
    """

    host: str = "0.0.0.0"
    """Uvicorn bind host."""

    port: int = 8000
    """Uvicorn bind port. The Go control-plane proxies to this port."""

    log_level: str = "INFO"
    """Python logging level for the root + uvicorn loggers."""

    cors_origins: tuple[str, ...] = field(default_factory=lambda: _DEFAULT_CORS_ORIGINS)
    """Allowed CORS origins (no trailing slash, scheme + host + port)."""

    anthropic_api_key: str = ""
    """If set, the committee endpoint hits the Claude API. Otherwise demo mode."""

    docs_root: str = "docs"
    """Where to look for ``*.md`` files at startup for RAG indexing."""

    @property
    def demo_mode(self) -> bool:
        """``True`` when the LLM committee should serve canned responses."""
        return not bool(self.anthropic_api_key)


# =============================================================================
# Loader
# =============================================================================


@lru_cache(maxsize=1)
def get_settings() -> Settings:
    """
    Load the singleton :class:`Settings` from the environment.

    Cached via :func:`functools.lru_cache` so successive calls are O(1).
    Tests that need a fresh load should call ``get_settings.cache_clear()``.
    """
    cors_raw = os.environ.get(
        "AI_GATEWAY_CORS_ORIGINS",
        ",".join(_DEFAULT_CORS_ORIGINS),
    )
    cors_origins = tuple(
        o.strip() for o in cors_raw.split(",") if o.strip()
    )

    return Settings(
        host=os.environ.get("AI_GATEWAY_HOST", "0.0.0.0"),
        port=int(os.environ.get("AI_GATEWAY_PORT", "8000")),
        log_level=os.environ.get("AI_GATEWAY_LOG_LEVEL", "INFO"),
        cors_origins=cors_origins,
        anthropic_api_key=os.environ.get("ANTHROPIC_API_KEY", ""),
        docs_root=os.environ.get("AI_GATEWAY_DOCS_ROOT", "docs"),
    )
