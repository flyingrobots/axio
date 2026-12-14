"""Independent RFC 8785 (JSON Canonicalization Scheme) serializer using the Python 3 standard library."""

from __future__ import annotations


def canonicalize(value: object) -> str:
    """Serialize a JSON-compatible Python value into an RFC 8785 canonical JSON string."""
    raise NotImplementedError("RFC 8785 canonicalization is not implemented yet")


def canonicalize_bytes(value: object) -> bytes:
    """Serialize a JSON-compatible Python value into UTF-8 RFC 8785 canonical JSON bytes."""
    return canonicalize(value).encode("utf-8")
