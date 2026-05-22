"""
app/routes/__init__.py — re-exports each FastAPI router for ``app.main``.

Routers stay flat (one module per domain). ``main.py`` mounts them in
order so the OpenAPI tag list is stable.
"""

from app.routes.amm import router as amm_router
from app.routes.committee import router as committee_router
from app.routes.games import router as games_router
from app.routes.meta import router as meta_router
from app.routes.rag import router as rag_router
from app.routes.web3 import router as web3_router

__all__ = [
    "amm_router",
    "committee_router",
    "games_router",
    "meta_router",
    "rag_router",
    "web3_router",
]
