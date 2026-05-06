"""tests/test_rag.py - RAG store / retriever tests."""

from __future__ import annotations

from pathlib import Path

from ai.rag.indexer import DocumentIndexer, chunk_markdown, chunk_plain_text
from ai.rag.retriever import Retriever
from ai.rag.store import InMemoryVectorStore, TfIdfVectorizer, tokenize


# =============================================================================
# Tokenization
# =============================================================================


def test_tokenize_english() -> None:
    toks = tokenize("Hello World, This Is FrontIER!")
    assert "hello" in toks
    assert "world" in toks
    assert "frontier" in toks


def test_tokenize_lowercase() -> None:
    assert tokenize("ABC abc") == ["abc", "abc"]


def test_tokenize_mixed_chinese() -> None:
    # CJK tokenization smoke test: the tokenizer must capture contiguous CJK
    # runs. Build the CJK input via chr() so this file stays ASCII-only.
    cjk_token = chr(0x4EF7) + chr(0x683C)  # U+4EF7 U+683C
    text = "BTC " + cjk_token + " 50000 USD"
    toks = tokenize(text)
    assert "btc" in toks
    assert "usd" in toks
    assert cjk_token in toks
    assert "50000" in toks


# =============================================================================
# TfIdfVectorizer
# =============================================================================


def test_tfidf_fit_creates_vocab() -> None:
    v = TfIdfVectorizer()
    v.fit(["foo bar baz", "bar qux"])
    assert v.fitted
    assert "foo" in v.vocab
    assert "bar" in v.vocab
    # Common word "bar" appears in 2/2 docs -> lower IDF than unique words.
    bar_idf = v.idf[v.vocab["bar"]]
    foo_idf = v.idf[v.vocab["foo"]]
    assert foo_idf > bar_idf


def test_tfidf_transform_l2_normalized() -> None:
    v = TfIdfVectorizer()
    v.fit(["alpha beta", "gamma delta"])
    vec = v.transform("alpha beta")
    norm_sq = sum(w * w for w in vec.values())
    assert abs(norm_sq - 1.0) < 1e-6


def test_tfidf_unknown_terms_ignored() -> None:
    v = TfIdfVectorizer()
    v.fit(["alpha beta"])
    vec = v.transform("alpha gamma")  # gamma not in vocab
    # Only "alpha" survives; after normalization its weight is 1.
    assert len(vec) == 1
    assert abs(list(vec.values())[0] - 1.0) < 1e-6


# =============================================================================
# Chunking
# =============================================================================


def test_chunk_markdown_by_heading() -> None:
    md = "# Title\nintro\n\n## Section A\nbody A\n\n## Section B\nbody B"
    chunks = chunk_markdown(md, max_chunk_chars=1000)
    assert len(chunks) >= 2  # at least one chunk per section


def test_chunk_long_section_sliding() -> None:
    long_text = "x" * 5000
    chunks = chunk_plain_text(long_text, max_chunk_chars=1500)
    assert len(chunks) >= 3
    assert all(len(c) <= 1500 for c in chunks)


# =============================================================================
# Vector store + retriever
# =============================================================================


def test_store_query_relevance() -> None:
    store = InMemoryVectorStore()
    docs = [
        ("doc1", "Mamba is a selective state space model with linear complexity", {}),
        ("doc2", "Avellaneda-Stoikov is a closed-form market making solution", {}),
        ("doc3", "GRPO is DeepSeek's policy optimizer without value network", {}),
    ]
    store.fit_and_index(docs)
    assert len(store) == 3

    results = store.query("state space model", top_k=2)
    # doc1 (Mamba / SSM) should rank first.
    assert results[0][1].id == "doc1"


def test_retriever_min_score_filter() -> None:
    store = InMemoryVectorStore()
    store.fit_and_index([("d", "hello world", {})])
    r = Retriever(store, min_score=0.99)  # very high threshold
    hits = r.retrieve("totally unrelated query", top_k=5)
    # Filtered out.
    assert hits == []


def test_retriever_returns_hits() -> None:
    store = InMemoryVectorStore()
    store.fit_and_index([
        ("a", "Avellaneda Stoikov market making spread skew inventory", {"tag": "fin"}),
        ("b", "Transformer attention quadratic complexity", {"tag": "ml"}),
    ])
    r = Retriever(store)
    hits = r.retrieve("market making spread", top_k=2)
    assert len(hits) >= 1
    assert hits[0].doc_id == "a"
    assert hits[0].score > 0
    assert hits[0].metadata["tag"] == "fin"


# =============================================================================
# DocumentIndexer
# =============================================================================


def test_indexer_on_real_docs(tmp_path: Path) -> None:
    """Create a few markdown files under tmp_path and confirm indexing."""
    (tmp_path / "a.md").write_text("# Doc A\nMamba selective SSM linear")
    (tmp_path / "b.md").write_text("# Doc B\nAvellaneda Stoikov closed form")
    store = InMemoryVectorStore()
    idx = DocumentIndexer(roots=[tmp_path])
    n = idx.index(store)
    assert n >= 2
    # Retrieve.
    r = Retriever(store)
    hits = r.retrieve("SSM linear time", top_k=2)
    assert len(hits) > 0
    # Doc A should rank ahead.
    assert "a.md" in hits[0].doc_id
