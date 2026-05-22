"""
tests/ — pytest test suite for the AI gateway.

Run from the repo root with:

    PYTHONPATH=. python -m pytest services/ai-gateway/tests -q

Or from the service directory with:

    PYTHONPATH=../../:. python -m pytest tests/ -q

All tests use :class:`fastapi.testclient.TestClient`; nothing hits the
network. Anything depending on torch / heavy ML is intentionally skipped.
"""
