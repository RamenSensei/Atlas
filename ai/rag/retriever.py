"""
ai/rag/retriever.py - Retrieval interface.

Thin wrapper exposing a uniform interface compatible with chromadb, pgvector,
and OpenAI embeddings.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from ai.rag.store import InMemoryVectorStore


@dataclass
class Hit:
    """A single retrieval result."""

    doc_id: str
    text: str
    score: float
    metadata: dict[str, Any]

    def to_dict(self) -> dict[str, Any]:
        return {
            "doc_id": self.doc_id,
            "text": self.text,
            "score": float(self.score),
            "metadata": dict(self.metadata),
        }


@dataclass
class Retriever:
    """
    Wrap a vector store for LLM-agent consumption.

    Example:
        retriever = Retriever(store)
        hits = retriever.retrieve("how does GRPO work?", top_k=3)
    """

    store: InMemoryVectorStore
    min_score: float = 0.0  # filter low-similarity hits

    def retrieve(self, query: str, top_k: int = 5) -> list[Hit]:
        results = self.store.query(query, top_k=top_k)
        return [
            Hit(doc_id=e.id, text=e.text, score=float(score), metadata=dict(e.metadata))
            for score, e in results
            if score >= self.min_score
        ]
