"""
ai/rag/indexer.py - Document indexer.

Scans Atlas-MARS docs / replay reports / ADRs / model cards, splits them into
chunks, and ingests them into a vector store for LLM RAG.

Chunking strategy:
- Markdown: split by H1/H2; long chunks fall back to an 800-character sliding window
- Code (with comments): one chunk per file (preserves function-level semantics)
- JSON reports: split by top-level key
"""

from __future__ import annotations

import re
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from ai.rag.store import InMemoryVectorStore


# =============================================================================
# Chunk strategy
# =============================================================================


def chunk_markdown(text: str, max_chunk_chars: int = 1500) -> list[str]:
    """
    Split markdown by H1/H2/H3 headings, then sliding-window long sections.
    """
    # Split by heading.
    sections = re.split(r"\n(?=#{1,3} )", text)
    chunks: list[str] = []
    for s in sections:
        s = s.strip()
        if not s:
            continue
        if len(s) <= max_chunk_chars:
            chunks.append(s)
            continue
        # Long section: sliding window with 200-char overlap.
        step = max_chunk_chars - 200
        for i in range(0, len(s), step):
            chunk = s[i : i + max_chunk_chars]
            if chunk.strip():
                chunks.append(chunk)
    return chunks


def chunk_plain_text(text: str, max_chunk_chars: int = 1500) -> list[str]:
    """Sliding-window chunking for non-markdown text."""
    if len(text) <= max_chunk_chars:
        return [text.strip()] if text.strip() else []
    step = max_chunk_chars - 200
    return [text[i : i + max_chunk_chars] for i in range(0, len(text), step) if text[i : i + max_chunk_chars].strip()]


# =============================================================================
# DocumentIndexer
# =============================================================================


@dataclass
class DocumentIndexer:
    """
    Walk the given paths, chunk the files, and batch-add them to a store.

    Example:
        store = InMemoryVectorStore()
        idx = DocumentIndexer(roots=[Path("docs"), Path("ai/README.md")])
        n = idx.index(store)
        print(f"indexed {n} chunks")
    """

    roots: list[Path]
    include_glob: tuple[str, ...] = ("*.md", "*.rs", "*.py", "*.go")
    max_chunk_chars: int = 1500

    def collect_files(self) -> list[Path]:
        files: list[Path] = []
        for root in self.roots:
            if root.is_file():
                files.append(root)
                continue
            if not root.exists():
                continue
            for pattern in self.include_glob:
                files.extend(root.rglob(pattern))
        return files

    def file_to_chunks(self, path: Path) -> list[tuple[str, str, dict[str, Any]]]:
        """
        Convert a single file into a list of ``(id, text, metadata)`` triples.
        id = "{path}::chunk-{idx}"
        """
        try:
            text = path.read_text(encoding="utf-8")
        except Exception:
            return []

        suffix = path.suffix.lower()
        if suffix == ".md":
            chunks = chunk_markdown(text, self.max_chunk_chars)
        elif suffix in {".py", ".rs", ".go"}:
            # Code: prefer whole file with sliding fallback for oversized files.
            chunks = chunk_plain_text(text, self.max_chunk_chars * 2)
        else:
            chunks = chunk_plain_text(text, self.max_chunk_chars)

        result: list[tuple[str, str, dict[str, Any]]] = []
        for i, chunk in enumerate(chunks):
            meta = {"path": str(path), "chunk_index": i, "suffix": suffix}
            doc_id = f"{path}::chunk-{i}"
            result.append((doc_id, chunk, meta))
        return result

    def index(self, store: InMemoryVectorStore) -> int:
        """Index every chunk into the store. Returns the chunk count."""
        all_chunks: list[tuple[str, str, dict[str, Any]]] = []
        for f in self.collect_files():
            all_chunks.extend(self.file_to_chunks(f))
        if not all_chunks:
            return 0
        store.fit_and_index(all_chunks)
        return len(all_chunks)
