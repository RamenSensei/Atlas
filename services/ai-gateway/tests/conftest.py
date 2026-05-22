"""
tests/conftest.py — shared fixtures.

The ``client`` fixture builds a fresh FastAPI app per test session and
wraps it in a TestClient. Path setup ensures both ``app/`` and the parent
``ai/`` module are importable regardless of where pytest is invoked.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

import pytest

# Make ``ai/`` importable. The service lives at
# ``services/ai-gateway/`` and the AI plane is two levels up.
_HERE = Path(__file__).resolve().parent
_SERVICE_ROOT = _HERE.parent
_REPO_ROOT = _SERVICE_ROOT.parent.parent
for p in (str(_SERVICE_ROOT), str(_REPO_ROOT)):
    if p not in sys.path:
        sys.path.insert(0, p)

# Ensure demo mode for every test (no real API key).
os.environ.pop("ANTHROPIC_API_KEY", None)


@pytest.fixture(scope="session")
def client():
    """Return a TestClient bound to a freshly created app."""
    from fastapi.testclient import TestClient

    from app.main import create_app

    app = create_app()
    with TestClient(app) as c:
        yield c
