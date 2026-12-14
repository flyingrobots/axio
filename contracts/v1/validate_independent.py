#!/usr/bin/env python3
"""Standalone Python 3 standard-library verifier for Axio v1 contracts and RFC 8785 vectors."""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

MAX_INPUT_BYTES = 16_777_216
JCS_MIN_SAFE_INT = -9_007_199_254_740_991
JCS_MAX_SAFE_INT = 9_007_199_254_740_991

EXPECTED_DRAFT = "https://json-schema.org/draft/2020-12/schema"
SCHEMA_FILENAMES = (
    "merge-input.schema.json",
    "receipt.schema.json",
    "evaluation-error.schema.json",
    "in-toto-decision.schema.json",
)
VECTORS_FILENAME = "golden-vectors.json"


class ContractValidationError(ValueError):
    """Raised when a contract schema or golden vector fails independent verification."""


def _reject_duplicate_keys(pairs: list[tuple[str, object]]) -> dict[str, object]:
    mapping: dict[str, object] = {}
    for key, value in pairs:
        if key in mapping:
            raise ContractValidationError(f"duplicate JSON object key: {key!r}")
        mapping[key] = value
    return mapping


def _reject_non_finite_constant(token: str) -> object:
    raise ContractValidationError(f"non-finite JSON numeric constant forbidden: {token!r}")


def _load_strict_json(path: Path) -> object:
    raw_bytes = path.read_bytes()
    if len(raw_bytes) > MAX_INPUT_BYTES:
        raise ContractValidationError(
            f"{path.name} exceeds MAX_INPUT_BYTES ({len(raw_bytes)} > {MAX_INPUT_BYTES})"
        )
    text = raw_bytes.decode("utf-8")
    return json.loads(
        text,
        object_pairs_hook=_reject_duplicate_keys,
        parse_constant=_reject_non_finite_constant,
    )


def _escape_jcs_string(value: str) -> str:
    parts: list[str] = ['"']
    for ch in value:
        code = ord(ch)
        if ch == '"':
            parts.append('\\"')
        elif ch == "\\":
            parts.append("\\\\")
        elif ch == "\b":
            parts.append("\\b")
        elif ch == "\t":
            parts.append("\\t")
        elif ch == "\n":
            parts.append("\\n")
        elif ch == "\f":
            parts.append("\\f")
        elif ch == "\r":
            parts.append("\\r")
        elif code < 0x20:
            parts.append(f"\\u{code:04x}")
        else:
            parts.append(ch)
    parts.append('"')
    return "".join(parts)


def canonicalize_jcs(value: object) -> str:
    """Serialize a decoded JSON value into canonical RFC 8785 (JCS) text without trailing newline."""
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        if value < JCS_MIN_SAFE_INT or value > JCS_MAX_SAFE_INT:
            raise ContractValidationError(
                f"integer {value} outside IEEE-754 safe range "
                f"[{JCS_MIN_SAFE_INT}, {JCS_MAX_SAFE_INT}]"
            )
        return str(value)
    if isinstance(value, float):
        raise ContractValidationError(f"floating-point number forbidden in v1 canonical JSON: {value!r}")
    if isinstance(value, str):
        return _escape_jcs_string(value)
    if isinstance(value, list):
        encoded_items = [canonicalize_jcs(item) for item in value]
        return "[" + ",".join(encoded_items) + "]"
    if isinstance(value, dict):
        entries: list[tuple[str, object]] = []
        for raw_key, item_val in value.items():
            if not isinstance(raw_key, str):
                raise ContractValidationError(f"object key must be str, got {type(raw_key).__name__}")
            entries.append((raw_key, item_val))
        entries.sort(key=lambda pair: pair[0].encode("utf-16-be"))
        encoded_pairs = [f"{_escape_jcs_string(k)}:{canonicalize_jcs(v)}" for k, v in entries]
        return "{" + ",".join(encoded_pairs) + "}"
    raise ContractValidationError(f"unsupported JSON value type: {type(value).__name__}")


def _validate_schemas(contracts_dir: Path) -> int:
    for filename in SCHEMA_FILENAMES:
        schema_path = contracts_dir / filename
        if not schema_path.is_file():
            raise ContractValidationError(f"missing required schema file: {filename}")
        doc = _load_strict_json(schema_path)
        if not isinstance(doc, dict):
            raise ContractValidationError(f"{filename} must decode to a JSON object")
        if doc.get("$schema") != EXPECTED_DRAFT:
            raise ContractValidationError(
                f"{filename} must declare $schema == {EXPECTED_DRAFT!r}, got {doc.get('$schema')!r}"
            )
        if doc.get("additionalProperties") is not False:
            raise ContractValidationError(f"{filename} root object must set additionalProperties: false")
    return len(SCHEMA_FILENAMES)


def _validate_golden_vectors(contracts_dir: Path) -> int:
    vectors_path = contracts_dir / VECTORS_FILENAME
    if not vectors_path.is_file():
        raise ContractValidationError(f"missing required golden vectors file: {VECTORS_FILENAME}")
    payload = _load_strict_json(vectors_path)
    if not isinstance(payload, dict):
        raise ContractValidationError(f"{VECTORS_FILENAME} must decode to a JSON object")
    vectors = payload.get("vectors")
    if not isinstance(vectors, list) or len(vectors) < 5:
        raise ContractValidationError(f"{VECTORS_FILENAME} must contain at least 5 vectors")

    for index, entry in enumerate(vectors):
        if not isinstance(entry, dict):
            raise ContractValidationError(f"vector[{index}] must be a JSON object")
        vector_id = entry.get("id")
        expected_canonical = entry.get("canonical_json")
        expected_sha256 = entry.get("sha256")
        if not isinstance(vector_id, str) or not vector_id:
            raise ContractValidationError(f"vector[{index}] missing non-empty string id")
        if "document" not in entry:
            raise ContractValidationError(f"vector {vector_id!r} missing document")
        if not isinstance(expected_canonical, str):
            raise ContractValidationError(f"vector {vector_id!r} missing string canonical_json")
        if not isinstance(expected_sha256, str) or len(expected_sha256) != 64:
            raise ContractValidationError(f"vector {vector_id!r} missing 64-hex sha256")

        actual_canonical = canonicalize_jcs(entry["document"])
        if actual_canonical != expected_canonical:
            raise ContractValidationError(
                f"vector {vector_id!r} canonical_json mismatch:\n"
                f"  expected: {expected_canonical}\n"
                f"  actual:   {actual_canonical}"
            )

        actual_sha256 = hashlib.sha256(actual_canonical.encode("utf-8")).hexdigest()
        if actual_sha256 != expected_sha256:
            raise ContractValidationError(
                f"vector {vector_id!r} sha256 mismatch: expected {expected_sha256}, got {actual_sha256}"
            )

    return len(vectors)


def main() -> int:
    """Validate all v1 schemas and RFC 8785 golden vectors in this directory."""
    contracts_dir = Path(__file__).resolve().parent
    try:
        schema_count = _validate_schemas(contracts_dir)
        vector_count = _validate_golden_vectors(contracts_dir)
    except (ContractValidationError, OSError, UnicodeDecodeError, json.JSONDecodeError) as err:
        print(f"axio v1 independent validation FAILED: {err}", file=sys.stderr)
        return 1

    print(
        f"axio v1 independent validation PASSED: "
        f"{schema_count} schemas, {vector_count} RFC 8785 golden vectors verified."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
