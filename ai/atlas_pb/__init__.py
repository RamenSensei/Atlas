"""
ai/atlas_pb/__init__.py - Namespace adapter for Atlas proto-generated stubs.

Background:
``protoc-gen-python`` does not support Go-style ``paths=source_relative``;
the generated ``control_plane_pb2.py`` uses absolute imports such as
``from atlas.v1 import types_pb2``.

We add ``ai/atlas_pb`` to ``sys.path`` so those absolute imports resolve.
"""

from __future__ import annotations

import sys
from pathlib import Path

_pb_root = Path(__file__).parent.resolve()
if str(_pb_root) not in sys.path:
    sys.path.insert(0, str(_pb_root))

from atlas.v1 import (  # noqa: E402
    control_plane_pb2,
    control_plane_pb2_grpc,
    types_pb2,
)

__all__ = ["control_plane_pb2", "control_plane_pb2_grpc", "types_pb2"]
