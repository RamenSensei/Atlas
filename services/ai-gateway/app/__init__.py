"""
Atlas-MARS AI Gateway — FastAPI service exposing the Python ``ai/`` plane.

Routes are split per-domain under ``app.routes`` and mounted in
``app.main:create_app``. Settings live in ``app.settings``; all
request/response schemas live in ``app.schemas`` (pydantic v2).

The gateway is intentionally thin: every numerically interesting bit of
work delegates to the existing ``ai.*`` modules (CPMM math, regret
matching, LLM committee, RAG index, ...). The gateway only handles
HTTP plumbing, validation, and demo-mode fallbacks.
"""

__version__ = "0.1.0"
