"""
app/main.py — FastAPI application factory + uvicorn entry point.

The factory pattern (``create_app()``) keeps testing easy: pytest builds a
fresh app per session, while ``cli()`` is the ``[project.scripts]``
entrypoint used by ``atlas-ai-gateway``.
"""

from __future__ import annotations

import logging
import sys
import traceback
from contextlib import asynccontextmanager
from typing import AsyncIterator

from fastapi import FastAPI, Request
from fastapi.exceptions import RequestValidationError
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import JSONResponse
from pydantic import ValidationError

from app import __version__
from app.routes import (
    amm_router,
    committee_router,
    games_router,
    meta_router,
    rag_router,
    web3_router,
)
from app.routes.rag import ensure_index
from app.settings import get_settings


# =============================================================================
# Logging
# =============================================================================


def _configure_logging(level: str) -> None:
    """
    Configure root + uvicorn loggers.

    Uvicorn ships its own loggers (``uvicorn.error``, ``uvicorn.access``)
    that don't inherit propagation by default. Setting them in sync with
    the requested level prevents the "INFO doesn't show" footgun.
    """
    numeric = getattr(logging, level.upper(), logging.INFO)
    logging.basicConfig(
        level=numeric,
        format="%(asctime)s %(levelname)s %(name)s :: %(message)s",
    )
    for name in ("uvicorn", "uvicorn.error", "uvicorn.access"):
        logging.getLogger(name).setLevel(numeric)


# =============================================================================
# Factory
# =============================================================================


def create_app() -> FastAPI:
    """
    Build the FastAPI app.

    Wires CORS, mounts all routers, registers exception handlers, and
    builds the RAG index at startup (so the first ``/rag/search`` request
    isn't penalized by a cold-start).
    """
    settings = get_settings()
    _configure_logging(settings.log_level)

    @asynccontextmanager
    async def _lifespan(_: FastAPI) -> AsyncIterator[None]:
        """Build the RAG index on startup; release nothing on shutdown."""
        try:
            built = ensure_index()
            logging.getLogger(__name__).info(
                "ai-gateway startup complete: rag_index_live=%s demo_mode=%s",
                built,
                settings.demo_mode,
            )
        except Exception as exc:  # pragma: no cover
            logging.getLogger(__name__).warning("startup: RAG index build failed: %s", exc)
        yield

    app = FastAPI(
        title="Atlas-MARS AI Gateway",
        version=__version__,
        description=(
            "Thin FastAPI surface over the Atlas-MARS ai/* plane "
            "(AMM / Web3 / game theory / LLM committee / RAG). "
            "Proxied by the Go control-plane behind /api/v1/."
        ),
        lifespan=_lifespan,
    )

    # CORS for the dev Vite server + the prod control-plane port.
    app.add_middleware(
        CORSMiddleware,
        allow_origins=list(settings.cors_origins),
        allow_credentials=True,
        allow_methods=["*"],
        allow_headers=["*"],
    )

    # Routers.
    app.include_router(meta_router)
    app.include_router(amm_router)
    app.include_router(web3_router)
    app.include_router(games_router)
    app.include_router(committee_router)
    app.include_router(rag_router)

    # Exception handlers.
    _register_exception_handlers(app)

    return app


# =============================================================================
# Exception handlers
# =============================================================================


def _register_exception_handlers(app: FastAPI) -> None:
    """
    Register exception handlers per the API contract:

    - :class:`ValueError` / :class:`ValidationError` -> ``400`` with
      ``{"error": ..., "code": "bad_request"}``.
    - Any other :class:`Exception` -> ``500`` with a truncated message,
      full traceback to stderr.
    """

    @app.exception_handler(RequestValidationError)
    async def _on_validation(_: Request, exc: RequestValidationError) -> JSONResponse:
        """Pydantic request-shape validation -> 400."""
        return JSONResponse(
            status_code=400,
            content={"error": str(exc.errors()), "code": "validation_error"},
        )

    @app.exception_handler(ValidationError)
    async def _on_pydantic_validation(_: Request, exc: ValidationError) -> JSONResponse:
        """Pydantic core ValidationError raised outside the request layer -> 400."""
        return JSONResponse(
            status_code=400,
            content={"error": str(exc), "code": "validation_error"},
        )

    @app.exception_handler(ValueError)
    async def _on_value_error(_: Request, exc: ValueError) -> JSONResponse:
        """Any ValueError from underlying ``ai/*`` math -> 400."""
        return JSONResponse(
            status_code=400,
            content={"error": str(exc), "code": "bad_request"},
        )

    @app.exception_handler(Exception)
    async def _on_unexpected(_: Request, exc: Exception) -> JSONResponse:
        """Catch-all -> 500. Truncate message; dump traceback to stderr."""
        traceback.print_exception(type(exc), exc, exc.__traceback__, file=sys.stderr)
        msg = str(exc)
        if len(msg) > 500:
            msg = msg[:500] + "...(truncated)"
        return JSONResponse(
            status_code=500,
            content={"error": msg, "code": "internal_error"},
        )


# =============================================================================
# Module-level app (used by ``uvicorn app.main:app`` and tests)
# =============================================================================


app = create_app()


# =============================================================================
# CLI entry point
# =============================================================================


def cli() -> None:
    """
    Run the gateway under uvicorn.

    Bound to ``[project.scripts] atlas-ai-gateway`` so
    ``pip install -e .`` then ``atlas-ai-gateway`` starts the service.

    Also reachable as ``python -m app.main`` (see ``__main__`` block).
    """
    import uvicorn

    settings = get_settings()
    uvicorn.run(
        "app.main:app",
        host=settings.host,
        port=settings.port,
        log_level=settings.log_level.lower(),
        reload=False,
    )


if __name__ == "__main__":
    cli()
