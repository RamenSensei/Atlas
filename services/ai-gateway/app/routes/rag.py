"""
app/routes/rag.py — Retrieval-Augmented Generation endpoint.

On startup ``ensure_index()`` walks ``./docs/*.md`` and ``./README.md`` and
ingests them into an in-memory TF-IDF vector store via
:class:`ai.rag.indexer.DocumentIndexer`. If the indexer module cannot be
imported, or the docs root is missing, we fall back to a canned 3-result
response so the UI always renders.

The index is process-local. Restarts re-index; the inputs are tiny so the
cost is < 100ms.
"""

from __future__ import annotations

import logging
import threading
from pathlib import Path

from fastapi import APIRouter

from app.schemas import RagResult, RagSearchRequest, RagSearchResponse
from app.settings import get_settings

_log = logging.getLogger(__name__)

router = APIRouter(tags=["rag"])

# Process-global index handle. Built lazily on first request (and at startup
# from ``main.create_app`` for predictable latency on cold requests).
_index_lock = threading.Lock()
_index_state: dict[str, object | None] = {
    "store": None,
    "retriever": None,
    "available": False,
}


# =============================================================================
# Startup hook
# =============================================================================


def ensure_index(repo_root: Path | None = None) -> bool:
    """
    Build the in-memory RAG index if not already built.

    Returns ``True`` if the real :mod:`ai.rag` index is live, ``False`` if
    we fell back to demo mode (the route will then serve canned results).
    Safe to call repeatedly: the index is constructed only once.
    """
    with _index_lock:
        if _index_state["store"] is not None:
            return bool(_index_state["available"])

        try:
            from ai.rag.indexer import DocumentIndexer
            from ai.rag.retriever import Retriever
            from ai.rag.store import InMemoryVectorStore
        except Exception as exc:
            _log.warning("ai.rag not importable, RAG runs in demo mode: %s", exc)
            _index_state["available"] = False
            _index_state["store"] = object()  # sentinel so we don't retry
            return False

        # Resolve repo root: caller may pass one explicitly; otherwise walk
        # up from this file until we find the ``docs/`` directory.
        root = repo_root or _find_repo_root()
        if root is None:
            _log.warning("repo root not found; RAG in demo mode")
            _index_state["available"] = False
            _index_state["store"] = object()
            return False

        settings = get_settings()
        docs_dir = root / settings.docs_root
        readme = root / "README.md"
        roots: list[Path] = []
        if docs_dir.exists():
            roots.append(docs_dir)
        if readme.exists():
            roots.append(readme)
        if not roots:
            _log.warning("no docs found under %s; RAG in demo mode", root)
            _index_state["available"] = False
            _index_state["store"] = object()
            return False

        try:
            store = InMemoryVectorStore()
            indexer = DocumentIndexer(roots=roots, include_glob=("*.md",))
            n = indexer.index(store)
            _index_state["store"] = store
            _index_state["retriever"] = Retriever(store=store)
            _index_state["available"] = n > 0
            _log.info("RAG index built: %d chunks from %s", n, [str(r) for r in roots])
            return n > 0
        except Exception as exc:
            _log.warning("RAG indexing failed: %s; falling back to demo", exc)
            _index_state["available"] = False
            _index_state["store"] = object()
            return False


# =============================================================================
# POST /rag/search
# =============================================================================


@router.post("/rag/search", response_model=RagSearchResponse)
def rag_search(req: RagSearchRequest) -> RagSearchResponse:
    """
    Top-k retrieval over the indexed docs.

    Falls back to canned demo results if the real index is unavailable
    (no ``ai.rag``, missing docs root, or indexing failure).
    """
    ensure_index()
    k = req.k or 5
    if _index_state.get("available"):
        retriever = _index_state.get("retriever")
        if retriever is None:  # pragma: no cover — guarded by `available`
            return _canned_results(req.query, k)
        hits = retriever.retrieve(req.query, top_k=k)  # type: ignore[union-attr]
        results = [
            RagResult(
                path=hit.metadata.get("path", hit.doc_id),
                score=float(hit.score),
                snippet=hit.text[:600],
            )
            for hit in hits
        ]
        return RagSearchResponse(results=results)

    return _canned_results(req.query, k)


# =============================================================================
# Helpers
# =============================================================================


def _find_repo_root() -> Path | None:
    """
    Walk up from this file looking for the repo root.

    Stops at the first ancestor that contains both ``docs/`` and ``ai/``.
    Returns ``None`` if no such ancestor exists.
    """
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / "docs").exists() and (parent / "ai").exists():
            return parent
    return None


def _canned_results(query: str, k: int) -> RagSearchResponse:
    """Return up to ``k`` canned results so the UI always renders."""
    base = [
        RagResult(
            path="docs/learning-by-reading.md",
            score=0.78,
            snippet=(
                "0-基础学习路线图: this is the canned demo result for query: "
                f"'{query[:120]}'. The real RAG index is unavailable; "
                "set up ai/rag and ensure docs/ is reachable to enable it."
            ),
        ),
        RagResult(
            path="docs/api-contract.md",
            score=0.72,
            snippet=(
                "The UI talks to one origin: the Go control-plane at "
                "http://localhost:9091. Everything is JSON. CORS allows the "
                "Vite dev origin (http://localhost:5173)."
            ),
        ),
        RagResult(
            path="README.md",
            score=0.65,
            snippet=(
                "Atlas-MARS is a multi-language research stack combining "
                "Rust + Go + Python for HFT microstructure research."
            ),
        ),
    ]
    return RagSearchResponse(results=base[:k])
