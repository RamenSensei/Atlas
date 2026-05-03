"""
ai/rag/store.py - Vector store and text vectorizer.

A lightweight self-contained vector store (no heavy external dependencies).

Why not chromadb or pgvector:
- chromadb adds ~200MB of binaries.
- pgvector requires Docker plus a Postgres extension.
- For a learning project, transparency outweighs SOTA tooling.

Provided implementations:
- TfIdfVectorizer: classic TF-IDF (term frequency x inverse document frequency)
- InMemoryVectorStore: stores (id, text, vector, metadata) and queries by cosine

Upgrade path: the interface mirrors chromadb / pgvector, so swapping the store
is a localized change.
"""

from __future__ import annotations

import math
import re
from collections import Counter, defaultdict
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any


# =============================================================================
# Tokenizer
# =============================================================================


# Build the CJK Unified Ideographs char class via chr() so no literal CJK
# code points appear in source. This lets the tokenizer capture contiguous
# CJK runs while keeping the file ASCII-only.
_CJK_RANGE = "[" + chr(0x4E00) + "-" + chr(0x9FFF) + "]+"
_TOKEN_RE = re.compile(
    "[a-zA-Z][a-zA-Z0-9_\\-]+|\\d+(?:\\.\\d+)?|" + _CJK_RANGE
)


def tokenize(text: str) -> list[str]:
    """
    Simple tokenizer: English words, numbers, and contiguous CJK runs.

    Production should use BPE / SentencePiece; this is enough for the demo.
    """
    return [t.lower() for t in _TOKEN_RE.findall(text or "")]


# =============================================================================
# TfIdfVectorizer
# =============================================================================


@dataclass
class TfIdfVectorizer:
    """
    Classic TF-IDF.

    ``fit()`` collects IDF over the corpus; ``transform()`` converts a single
    document into a sparse weighted vector.
    """

    vocab: dict[str, int] = field(default_factory=dict)
    idf: list[float] = field(default_factory=list)
    fitted: bool = False

    def fit(self, docs: Iterable[str]) -> "TfIdfVectorizer":
        df: Counter[str] = Counter()
        n_docs = 0
        for d in docs:
            n_docs += 1
            tokens = set(tokenize(d))  # set: each term counted once per doc
            for t in tokens:
                df[t] += 1
        # vocab + idf
        vocab = {term: i for i, term in enumerate(sorted(df.keys()))}
        idf = [0.0] * len(vocab)
        for term, i in vocab.items():
            # Smoothed IDF: log((1+N)/(1+df)) + 1.
            idf[i] = math.log((1 + n_docs) / (1 + df[term])) + 1.0
        self.vocab = vocab
        self.idf = idf
        self.fitted = True
        return self

    def transform(self, doc: str) -> dict[int, float]:
        """
        Return a sparse vector ``dict[term_index -> tf-idf weight]`` (L2-normalized).
        """
        if not self.fitted:
            raise RuntimeError("vectorizer not fitted")
        tokens = tokenize(doc)
        tf: Counter[str] = Counter(tokens)
        weights: dict[int, float] = {}
        for term, freq in tf.items():
            i = self.vocab.get(term)
            if i is None:
                continue
            tf_w = 1 + math.log(freq) if freq > 0 else 0
            weights[i] = tf_w * self.idf[i]
        # L2 normalize.
        norm = math.sqrt(sum(w * w for w in weights.values())) or 1.0
        return {i: w / norm for i, w in weights.items()}

    def fit_transform(self, docs: list[str]) -> list[dict[int, float]]:
        self.fit(docs)
        return [self.transform(d) for d in docs]


def cosine_sparse(a: dict[int, float], b: dict[int, float]) -> float:
    """
    Cosine similarity for sparse vectors.

    Assumes both vectors are already L2-normalized -> cosine = dot product.
    """
    # Iterate over the smaller dict.
    if len(a) > len(b):
        a, b = b, a
    return sum(v * b.get(i, 0.0) for i, v in a.items())


# =============================================================================
# InMemoryVectorStore
# =============================================================================


@dataclass
class _Entry:
    id: str
    text: str
    vector: dict[int, float]
    metadata: dict[str, Any]


@dataclass
class InMemoryVectorStore:
    """
    In-memory vector store.

    Example:
        store = InMemoryVectorStore()
        store.fit_and_index(documents)
        hits = store.query("how does Mamba SSM work?", top_k=3)
    """

    vectorizer: TfIdfVectorizer = field(default_factory=TfIdfVectorizer)
    _entries: list[_Entry] = field(default_factory=list)

    def fit_and_index(
        self,
        documents: list[tuple[str, str, dict[str, Any] | None]],
    ) -> None:
        """
        documents: [(id, text, metadata), ...]

        Fits the vectorizer once, then transforms each document.
        """
        texts = [d[1] for d in documents]
        self.vectorizer.fit(texts)
        for doc_id, text, meta in documents:
            vec = self.vectorizer.transform(text)
            self._entries.append(
                _Entry(id=doc_id, text=text, vector=vec, metadata=meta or {})
            )

    def add(self, doc_id: str, text: str, metadata: dict[str, Any] | None = None) -> None:
        """Append a single entry (assumes the vectorizer is already fitted)."""
        vec = self.vectorizer.transform(text)
        self._entries.append(
            _Entry(id=doc_id, text=text, vector=vec, metadata=metadata or {})
        )

    def query(self, query_text: str, top_k: int = 5) -> list[tuple[float, _Entry]]:
        """
        Top-k similarity query. Returns ``[(score, entry), ...]`` sorted descending.
        """
        if not self._entries:
            return []
        q_vec = self.vectorizer.transform(query_text)
        scored = [(cosine_sparse(q_vec, e.vector), e) for e in self._entries]
        scored.sort(key=lambda t: t[0], reverse=True)
        return scored[:top_k]

    def __len__(self) -> int:
        return len(self._entries)

    def entries(self) -> list[_Entry]:
        return list(self._entries)
