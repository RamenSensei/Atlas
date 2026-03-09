"""tests/conftest.py - pytest configuration."""

from __future__ import annotations

import sys
from pathlib import Path

# Make ``from ai.xxx import ...`` resolve when running from the repo root.
_repo_root = Path(__file__).resolve().parents[2]
if str(_repo_root) not in sys.path:
    sys.path.insert(0, str(_repo_root))
