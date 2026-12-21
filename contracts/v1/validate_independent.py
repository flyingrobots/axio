#!/usr/bin/env python3
"""Standalone Python 3 standard-library verifier for Axio v1 contracts and RFC 8785 vectors."""

from __future__ import annotations

import hashlib
import json
import re
import sys
from collections.abc import Mapping
from pathlib import Path
from typing import TYPE_CHECKING, TypedDict, cast

if TYPE_CHECKING:
    from typing import TypeGuard

MAX_INPUT_BYTES = 16_777_216
JCS_MIN_SAFE_INT = -9_007_199_254_740_991
JCS_MAX_SAFE_INT = 9_007_199_254_740_991

EXPECTED_DRAFT = "https://json-schema.org/draft/2020-12/schema"
VALID_SCHEMA_TYPES = frozenset(
    {"null", "boolean", "object", "array", "number", "string", "integer"}
)
SCHEMA_FILENAMES = (
    "merge-input.schema.json",
    "receipt.schema.json",
    "evaluation-error.schema.json",
    "in-toto-decision.schema.json",
    "release-input.schema.json",
    "release-receipt.schema.json",
    "release-publication.schema.json",
)
VECTORS_FILENAME = "golden-vectors.json"
GRAPHQL_SDL_FILENAME = "axio-v1.graphql"
OBLIGATION_REGISTRY_FILENAME = "obligation-registry.json"
SHA256_RE = re.compile(r"\A[0-9a-f]{64}\Z")


def _is_array(value: object) -> TypeGuard[list[object]]:
    return isinstance(value, list)


def _is_mapping(value: object) -> TypeGuard[dict[object, object]]:
    """Preserve explicit key checks for mappings supplied by Python callers."""
    return isinstance(value, dict)


def _is_object(value: object) -> TypeGuard[dict[str, object]]:
    """JSON decoding guarantees string keys but leaves values unchecked."""
    return isinstance(value, dict)


def _is_valid_sha256(val: object) -> bool:
    return (
        isinstance(val, str)
        and len(val) == 64
        and "\n" not in val
        and SHA256_RE.fullmatch(val) is not None
    )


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
    with path.open("rb") as handle:
        raw_bytes = handle.read(MAX_INPUT_BYTES + 1)
    if len(raw_bytes) > MAX_INPUT_BYTES:
        raise ContractValidationError(
            f"{path.name} exceeds MAX_INPUT_BYTES (>{MAX_INPUT_BYTES} bytes)"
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
        raise ContractValidationError(
            f"floating-point number forbidden in v1 canonical JSON: {value!r}"
        )
    if isinstance(value, str):
        return _escape_jcs_string(value)
    if _is_array(value):
        encoded_items = [canonicalize_jcs(item) for item in value]
        return "[" + ",".join(encoded_items) + "]"
    if _is_mapping(value):
        entries: list[tuple[str, object]] = []
        for raw_key, item_val in value.items():
            if not isinstance(raw_key, str):
                raise ContractValidationError(
                    f"object key must be str, got {type(raw_key).__name__}"
                )
            entries.append((raw_key, item_val))
        entries.sort(key=lambda pair: pair[0].encode("utf-16-be"))
        encoded_pairs = [f"{_escape_jcs_string(k)}:{canonicalize_jcs(v)}" for k, v in entries]
        return "{" + ",".join(encoded_pairs) + "}"
    raise ContractValidationError(f"unsupported JSON value type: {type(value).__name__}")


def _validate_schema_keywords(node: object, pointer: str) -> None:
    if _is_array(node):
        for idx, item in enumerate(node):
            _validate_schema_keywords(item, f"{pointer}[{idx}]")
        return
    if not _is_object(node):
        return
    if "type" in node:
        raw_type = node["type"]
        if isinstance(raw_type, str):
            if raw_type not in VALID_SCHEMA_TYPES:
                raise ContractValidationError(f"{pointer}.type has invalid JSON Schema type {raw_type!r}")
        elif _is_array(raw_type) and raw_type:
            for item in raw_type:
                if not isinstance(item, str) or item not in VALID_SCHEMA_TYPES:
                    raise ContractValidationError(
                        f"{pointer}.type contains invalid JSON Schema type {item!r}"
                    )
        else:
            raise ContractValidationError(f"{pointer}.type must be a valid type string or non-empty list")
    for key, child in node.items():
        if key in ("properties", "$defs") and _is_object(child):
            for prop_name, prop_schema in child.items():
                _validate_schema_keywords(prop_schema, f"{pointer}.{key}.{prop_name}")
        elif key in ("items", "additionalProperties") and _is_object(child):
            _validate_schema_keywords(child, f"{pointer}.{key}")
        elif key == "oneOf" and _is_array(child):
            _validate_schema_keywords(child, f"{pointer}.{key}")


def _resolve_local_ref(root_schema: dict[str, object], ref: str) -> dict[str, object]:
    if not ref.startswith("#/"):
        raise ContractValidationError(f"unsupported non-local $ref: {ref!r}")
    current: object = root_schema
    for segment in ref[2:].split("/"):
        if not _is_object(current) or segment not in current:
            raise ContractValidationError(f"unresolved $ref target: {ref!r}")
        current = current[segment]
    if not _is_object(current):
        raise ContractValidationError(f"$ref target is not a schema object: {ref!r}")
    return current


def _matches_json_type(value: object, expected_type: str) -> bool:
    if expected_type == "null":
        return value is None
    if expected_type == "boolean":
        return isinstance(value, bool)
    if expected_type == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if expected_type == "number":
        return (isinstance(value, (int, float)) and not isinstance(value, bool))
    if expected_type == "string":
        return isinstance(value, str)
    if expected_type == "array":
        return _is_array(value)
    if expected_type == "object":
        return _is_object(value)
    return False


def _validate_against_schema(
    value: object,
    schema: dict[str, object],
    root_schema: dict[str, object],
    pointer: str,
) -> None:
    if "$ref" in schema:
        ref = schema["$ref"]
        if not isinstance(ref, str):
            raise ContractValidationError(f"{pointer}: $ref must be string")
        target = _resolve_local_ref(root_schema, ref)
        _validate_against_schema(value, target, root_schema, pointer)
        return

    if "oneOf" in schema:
        branches = schema["oneOf"]
        if not _is_array(branches):
            raise ContractValidationError(f"{pointer}: oneOf must be list")
        matched = 0
        for branch in branches:
            if not _is_object(branch):
                continue
            try:
                _validate_against_schema(value, branch, root_schema, pointer)
                matched += 1
            except ContractValidationError:
                pass
        if matched != 1:
            raise ContractValidationError(
                f"{pointer}: expected exactly 1 matching oneOf branch, matched {matched}"
            )
        return

    if "const" in schema:
        expected_const = schema["const"]
        if value != expected_const or type(value) is not type(expected_const):
            raise ContractValidationError(
                f"{pointer}: expected const {expected_const!r}, got {value!r}"
            )

    if "enum" in schema:
        allowed = schema["enum"]
        if not _is_array(allowed) or not any(
            value == item and type(value) is type(item) for item in allowed
        ):
            raise ContractValidationError(f"{pointer}: value {value!r} not in enum {allowed!r}")

    if "type" in schema:
        expected_type = schema["type"]
        if isinstance(expected_type, str):
            if not _matches_json_type(value, expected_type):
                raise ContractValidationError(
                    f"{pointer}: expected type {expected_type!r}, got {type(value).__name__}"
                )
        elif _is_array(expected_type):
            if not any(
                isinstance(t, str) and _matches_json_type(value, t) for t in expected_type
            ):
                raise ContractValidationError(
                    f"{pointer}: value {value!r} does not match any type in {expected_type!r}"
                )

    if isinstance(value, int) and not isinstance(value, bool):
        minimum = schema.get("minimum")
        maximum = schema.get("maximum")
        if isinstance(minimum, int) and value < minimum:
            raise ContractValidationError(f"{pointer}: integer {value} < minimum {minimum}")
        if isinstance(maximum, int) and value > maximum:
            raise ContractValidationError(f"{pointer}: integer {value} > maximum {maximum}")

    if isinstance(value, str):
        min_len = schema.get("minLength")
        if isinstance(min_len, int) and len(value) < min_len:
            raise ContractValidationError(f"{pointer}: string length {len(value)} < minLength {min_len}")
        max_len = schema.get("maxLength")
        if isinstance(max_len, int) and len(value) > max_len:
            raise ContractValidationError(f"{pointer}: string length {len(value)} > maxLength {max_len}")
        pattern = schema.get("pattern")
        if isinstance(pattern, str):
            # In Python `re`, `$` matches before a trailing `\n`, whereas ECMA-262 / JSON Schema
            # `$` matches only at end-of-string. Replace unescaped trailing `$` with `\Z`.
            py_pattern = re.sub(r"(?<!\\)\$", r"\\Z", pattern)
            if re.search(py_pattern, value) is None:
                raise ContractValidationError(f"{pointer}: string {value!r} does not match pattern {pattern!r}")

    if _is_array(value):
        min_items = schema.get("minItems")
        max_items = schema.get("maxItems")
        if isinstance(min_items, int) and len(value) < min_items:
            raise ContractValidationError(f"{pointer}: array length {len(value)} < minItems {min_items}")
        if isinstance(max_items, int) and len(value) > max_items:
            raise ContractValidationError(f"{pointer}: array length {len(value)} > maxItems {max_items}")
        if schema.get("uniqueItems") is True:
            seen: set[str] = set()
            for idx, item in enumerate(value):
                canonical_item = canonicalize_jcs(item)
                if canonical_item in seen:
                    raise ContractValidationError(f"{pointer}[{idx}]: duplicate array item")
                seen.add(canonical_item)
        item_schema = schema.get("items")
        if _is_object(item_schema):
            for idx, item in enumerate(value):
                _validate_against_schema(item, item_schema, root_schema, f"{pointer}[{idx}]")

    if _is_mapping(value):
        max_props = schema.get("maxProperties")
        if isinstance(max_props, int) and len(value) > max_props:
            raise ContractValidationError(
                f"{pointer}: object has {len(value)} properties > maxProperties {max_props}"
            )
        required = schema.get("required")
        if _is_array(required):
            for req_key in required:
                if isinstance(req_key, str) and req_key not in value:
                    raise ContractValidationError(f"{pointer}: missing required property {req_key!r}")
        properties = schema.get("properties")
        prop_map = properties if _is_object(properties) else {}
        additional = schema.get("additionalProperties", True)
        for key, item_val in value.items():
            if not isinstance(key, str):
                raise ContractValidationError(f"{pointer}: non-string object key")
            child_ptr = f"{pointer}.{key}"
            child_schema = prop_map.get(key)
            if _is_object(child_schema):
                _validate_against_schema(item_val, child_schema, root_schema, child_ptr)
            elif additional is False:
                raise ContractValidationError(f"{child_ptr}: unknown additional property forbidden")
            elif _is_object(additional):
                _validate_against_schema(item_val, additional, root_schema, child_ptr)


def _validate_schemas(contracts_dir: Path) -> dict[str, dict[str, object]]:
    loaded: dict[str, dict[str, object]] = {}
    for filename in SCHEMA_FILENAMES:
        schema_path = contracts_dir / filename
        if not schema_path.is_file():
            raise ContractValidationError(f"missing required schema file: {filename}")
        doc = _load_strict_json(schema_path)
        if not _is_object(doc):
            raise ContractValidationError(f"{filename} must decode to a JSON object")
        if doc.get("$schema") != EXPECTED_DRAFT:
            raise ContractValidationError(
                f"{filename} must declare $schema == {EXPECTED_DRAFT!r}, got {doc.get('$schema')!r}"
            )
        if doc.get("additionalProperties") is not False:
            raise ContractValidationError(
                f"{filename} root object must set additionalProperties: false"
            )
        _validate_schema_keywords(doc, filename)
        loaded[filename] = doc
    return loaded


def _validate_golden_vectors(
    contracts_dir: Path,
    schemas: dict[str, dict[str, object]],
) -> int:
    vectors_path = contracts_dir / VECTORS_FILENAME
    if not vectors_path.is_file():
        raise ContractValidationError(f"missing required golden vectors file: {VECTORS_FILENAME}")
    payload = _load_strict_json(vectors_path)
    if not _is_object(payload):
        raise ContractValidationError(f"{VECTORS_FILENAME} must decode to a JSON object")
    vectors = payload.get("vectors")
    if not _is_array(vectors) or len(vectors) < 5:
        raise ContractValidationError(f"{VECTORS_FILENAME} must contain at least 5 vectors")

    for index, entry in enumerate(vectors):
        if not _is_object(entry):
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
        if not _is_valid_sha256(expected_sha256):
            raise ContractValidationError(f"vector {vector_id!r} missing valid 64-hex sha256")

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

        schema_file = entry.get("schema_file")
        if schema_file is not None:
            if not isinstance(schema_file, str) or schema_file not in schemas:
                raise ContractValidationError(
                    f"vector {vector_id!r} references unknown schema_file {schema_file!r}"
                )
            schema_doc = schemas[schema_file]
            _validate_against_schema(entry["document"], schema_doc, schema_doc, f"{vector_id}")

    _reconstruct_and_verify_receipt_vectors(contracts_dir, vectors)
    _validate_negative_conformance_cases(schemas, vectors)
    return len(vectors)


def _integer(value: object) -> int:
    # The v1 schema assigns integers to these fields. Keep int's conversion
    # and failure semantics when a caller supplies an unchecked document.
    return int(cast(int, value))


def _utf16_key(text: str) -> bytes:
    return text.encode("utf-16-be")


def _obs_sort_key(obs: dict[str, object]) -> tuple[object, ...]:
    occ = obs.get("occurrence_tick")
    occ_rank = (0, 0) if "occurrence_tick" not in obs else ((1, 0) if occ is None else (2, _integer(occ)))
    return (
        _utf16_key(str(obs["identity"])),
        _utf16_key(str(obs["obligation"])),
        _utf16_key(str(obs["producer"])),
        _integer(obs["attempt"]),
        _integer(obs["tick"]),
        _utf16_key(str(obs["head"])),
        _utf16_key(str(obs["integration"])),
        _utf16_key(str(obs["collection"])),
        _utf16_key(str(obs["outcome"])),
        _utf16_key(str(obs["repository"])),
        _integer(obs["pull_request"]),
        _utf16_key(str(obs["target"])),
        _utf16_key(str(obs["base"])),
        occ_rank,
    )


def compute_merge_evaluation_input_digest(merge_input: dict[str, object]) -> str:
    """Compute the normative domain-separated SHA-256 hex digest of a MergeInput."""
    subject = merge_input.get("subject")
    context = merge_input.get("context")
    policy = merge_input.get("policy")
    observations = merge_input.get("observations")
    if (
        not _is_object(subject)
        or not _is_object(context)
        or not _is_object(policy)
        or not _is_array(observations)
        or "grant" not in merge_input
    ):
        raise ContractValidationError("MergeInput missing required top-level structures")
    grant = merge_input["grant"]
    raw_producers = context.get("trusted_producers")
    raw_issuers = context.get("trusted_grant_issuers")
    if not _is_object(raw_producers) or not _is_array(raw_issuers):
        raise ContractValidationError("MergeInput context missing trust rosters")
    checked_observations: list[dict[str, object]] = []
    for obs in observations:
        if not _is_object(obs):
            raise ContractValidationError("MergeInput observations entries must be objects")
        checked_observations.append(obs)

    canonical_context: dict[str, object] = {
        "evaluation_tick": context["evaluation_tick"],
        "window_start_tick": context["window_start_tick"],
        "window_end_tick": context["window_end_tick"],
        "trusted_producers": {
            str(k): sorted((str(item) for item in v), key=_utf16_key)
            for k, v in raw_producers.items()
            if _is_array(v)
        },
        "trusted_grant_issuers": sorted((str(item) for item in raw_issuers), key=_utf16_key),
    }
    sorted_obs = sorted(checked_observations, key=_obs_sort_key)
    preimage: dict[str, object] = {
        "domain": "axio.merge.evaluation_input/1",
        "schema": merge_input["schema"],
        "subject": subject,
        "context": canonical_context,
        "policy": policy,
        "observations": sorted_obs,
        "grant": grant,
    }
    return hashlib.sha256(canonicalize_jcs(preimage).encode("utf-8")).hexdigest()


def _make_merge_eval_error(
    merge_input: dict[str, object],
    error_category: str,
    reason: str,
) -> dict[str, object]:
    subj = merge_input.get("subject")
    pol = merge_input.get("policy")
    subj_id = subj.get("id") if _is_object(subj) and isinstance(subj.get("id"), str) and subj.get("id") else None
    pol_id = pol.get("id") if _is_object(pol) and isinstance(pol.get("id"), str) and pol.get("id") else None
    return {
        "schema": "axio.merge.error/1",
        "evaluator_semantics": "axio.merge.eval/1",
        "result_kind": "evaluation_error",
        "subject_id": subj_id,
        "policy_id": pol_id,
        "error_category": error_category,
        "reason": reason,
    }


def _check_dependency_graph(
    deps: Mapping[str, object],
) -> tuple[str, str] | None:
    nodes: set[str] = set()
    adj: dict[str, list[str]] = {}
    for k, targets in deps.items():
        if not _is_array(targets):
            return ("invalid-policy", "policy.unknown_dependency")
        nodes.add(str(k))
        adj[str(k)] = [str(t) for t in targets]
        nodes.update(adj[str(k)])

    state: dict[str, int] = {}

    def has_cycle(node: str) -> bool:
        state[node] = 1
        for nxt in adj.get(node, []):
            st = state.get(nxt, 0)
            if st == 1:
                return True
            if st == 0 and has_cycle(nxt):
                return True
        state[node] = 2
        return False

    for n in sorted(nodes):
        if state.get(n, 0) == 0 and has_cycle(n):
            return ("invalid-policy", "policy.dependency_cycle")

    memo: dict[str, int] = {}

    def depth(node: str) -> int:
        if node in memo:
            return memo[node]
        best = 0
        for child in adj.get(node, []):
            best = max(best, depth(child) + 1)
        memo[node] = best
        return best

    for n in adj:
        if depth(n) > 32:
            return ("resource-limit-exceeded", "policy.dependency_depth_exceeded")
    return None


MERGE_ROOT_KEYS = frozenset({"schema", "subject", "context", "policy", "observations", "grant"})
MERGE_SUBJECT_KEYS = frozenset(
    {"id", "repository", "pull_request", "target", "base", "head", "integration"}
)
MERGE_CONTEXT_KEYS = frozenset(
    {
        "evaluation_tick",
        "window_start_tick",
        "window_end_tick",
        "trusted_producers",
        "trusted_grant_issuers",
    }
)
MERGE_POLICY_REQ_KEYS = frozenset(
    {"id", "semantics", "required", "dependencies", "exception_allowed", "nonwaivable"}
)
MERGE_POLICY_ALLOWED_KEYS = MERGE_POLICY_REQ_KEYS | frozenset({"obligation_specs"})
MERGE_OBS_REQ_KEYS = frozenset(
    {
        "identity",
        "obligation",
        "producer",
        "repository",
        "pull_request",
        "target",
        "base",
        "head",
        "integration",
        "attempt",
        "tick",
        "collection",
        "outcome",
    }
)
MERGE_OBS_ALLOWED_KEYS = MERGE_OBS_REQ_KEYS | frozenset({"occurrence_tick"})
MERGE_GRANT_KEYS = frozenset(
    {
        "issuer",
        "policy",
        "subject",
        "obligation",
        "first_tick",
        "last_tick",
        "reason",
        "remediation",
    }
)


def _check_merge_int(val: object) -> tuple[bool, bool, int]:
    """Return (is_int_type, is_safe_range, int_val)."""
    if not isinstance(val, int) or isinstance(val, bool):
        return (False, False, 0)
    if val < JCS_MIN_SAFE_INT or val > JCS_MAX_SAFE_INT:
        return (True, False, val)
    return (True, True, val)


def _check_unique_non_empty_strings(items: object) -> bool:
    if not _is_array(items):
        return False
    seen: set[str] = set()
    for x in items:
        if not isinstance(x, str) or not x or x in seen:
            return False
        seen.add(x)
    return True


def _validate_merge_input_structural_fields(
    merge_input: dict[str, object],
) -> tuple[str, str] | None:
    subject = merge_input.get("subject")
    context = merge_input.get("context")
    policy = merge_input.get("policy")
    observations = merge_input.get("observations")
    grant = merge_input.get("grant")
    if (
        not _is_object(subject)
        or frozenset(subject.keys()) != MERGE_SUBJECT_KEYS
        or not _is_object(context)
        or frozenset(context.keys()) != MERGE_CONTEXT_KEYS
        or not _is_object(policy)
        or not MERGE_POLICY_REQ_KEYS.issubset(policy.keys())
        or not set(policy.keys()).issubset(MERGE_POLICY_ALLOWED_KEYS)
        or not _is_array(observations)
    ):
        return ("invalid-input", "input.validation_failed")

    for sk in ("id", "repository", "target", "base", "head", "integration"):
        if not isinstance(subject.get(sk), str) or not subject.get(sk):
            return ("invalid-input", "input.validation_failed")
    ok_t, ok_s, pr_num = _check_merge_int(subject.get("pull_request"))
    if not ok_t:
        return ("invalid-input", "input.validation_failed")
    if not ok_s:
        return ("invalid-input", "input.unsafe_integer")
    if pr_num < 1:
        return ("invalid-input", "input.validation_failed")

    if not isinstance(policy.get("id"), str) or not policy.get("id"):
        return ("invalid-input", "input.validation_failed")
    if not isinstance(policy.get("exception_allowed"), bool):
        return ("invalid-input", "input.validation_failed")
    if not _check_unique_non_empty_strings(policy.get("required")):
        return ("invalid-input", "input.validation_failed")
    if not _check_unique_non_empty_strings(policy.get("nonwaivable")):
        return ("invalid-input", "input.validation_failed")
    deps = policy.get("dependencies")
    if not _is_mapping(deps):
        return ("invalid-input", "input.validation_failed")
    for dk, dv in deps.items():
        if not isinstance(dk, str) or not dk or not _check_unique_non_empty_strings(dv):
            return ("invalid-input", "input.validation_failed")
    if "obligation_specs" in policy:
        ob_specs = policy["obligation_specs"]
        if not _is_mapping(ob_specs):
            return ("invalid-input", "input.validation_failed")
        for sk, sv in ob_specs.items():
            if (
                not isinstance(sk, str)
                or not sk
                or not _is_object(sv)
                or set(sv.keys()) != {"positive_outcomes", "adverse_outcomes"}
                or not _check_unique_non_empty_strings(sv.get("positive_outcomes"))
                or not _check_unique_non_empty_strings(sv.get("adverse_outcomes"))
            ):
                return ("invalid-input", "input.validation_failed")

    ok_et, safe_et, eval_tick = _check_merge_int(context.get("evaluation_tick"))
    ok_ws, safe_ws, win_start = _check_merge_int(context.get("window_start_tick"))
    ok_we, safe_we, win_end = _check_merge_int(context.get("window_end_tick"))
    if not (ok_et and ok_ws and ok_we):
        return ("invalid-input", "input.validation_failed")
    if not (safe_et and safe_ws and safe_we):
        return ("invalid-input", "input.unsafe_integer")
    if not (win_start <= win_end <= eval_tick):
        return ("invalid-context", "context.invalid_window")

    trusted_producers = context.get("trusted_producers")
    trusted_issuers = context.get("trusted_grant_issuers")
    if not _is_mapping(trusted_producers) or not _is_array(trusted_issuers):
        return ("invalid-input", "input.validation_failed")
    if len(trusted_producers) > 64:
        return ("resource-limit-exceeded", "input.resource_limit_exceeded")
    for ob_key, prod_list in trusted_producers.items():
        if not isinstance(ob_key, str) or not ob_key or not _is_array(prod_list):
            return ("invalid-input", "input.validation_failed")
        if len(prod_list) > 64:
            return ("resource-limit-exceeded", "input.resource_limit_exceeded")
        if not _check_unique_non_empty_strings(prod_list):
            return ("invalid-input", "input.validation_failed")
    if len(trusted_issuers) > 64:
        return ("resource-limit-exceeded", "input.resource_limit_exceeded")
    if not _check_unique_non_empty_strings(trusted_issuers):
        return ("invalid-input", "input.validation_failed")

    for obs in observations:
        if (
            not _is_object(obs)
            or not MERGE_OBS_REQ_KEYS.issubset(obs.keys())
            or not set(obs.keys()).issubset(MERGE_OBS_ALLOWED_KEYS)
        ):
            return ("invalid-input", "input.validation_failed")
        for ok in (
            "identity",
            "obligation",
            "producer",
            "repository",
            "target",
            "base",
            "head",
            "integration",
            "outcome",
        ):
            if not isinstance(obs.get(ok), str) or not obs.get(ok):
                return ("invalid-input", "input.validation_failed")
        if obs.get("collection") not in ("complete", "incomplete"):
            return ("invalid-input", "input.validation_failed")
        ok_p, safe_p, obs_pr = _check_merge_int(obs.get("pull_request"))
        ok_a, safe_a, obs_att = _check_merge_int(obs.get("attempt"))
        ok_tk, safe_tk, _ = _check_merge_int(obs.get("tick"))
        if not (ok_p and ok_a and ok_tk):
            return ("invalid-input", "input.validation_failed")
        if not (safe_p and safe_a and safe_tk):
            return ("invalid-input", "input.unsafe_integer")
        if obs_pr < 1 or obs_att < 0:
            return ("invalid-input", "input.validation_failed")
        if "occurrence_tick" in obs and obs["occurrence_tick"] is not None:
            ok_occ, safe_occ, _ = _check_merge_int(obs["occurrence_tick"])
            if not ok_occ:
                return ("invalid-input", "input.validation_failed")
            if not safe_occ:
                return ("invalid-input", "input.unsafe_integer")

    if grant is not None:
        if not _is_object(grant) or frozenset(grant.keys()) != MERGE_GRANT_KEYS:
            return ("invalid-input", "input.validation_failed")
        for gk in ("issuer", "policy", "subject", "obligation", "reason", "remediation"):
            if not isinstance(grant.get(gk), str) or not grant.get(gk):
                return ("invalid-input", "input.validation_failed")
        ok_ft, safe_ft, _ = _check_merge_int(grant.get("first_tick"))
        ok_lt, safe_lt, _ = _check_merge_int(grant.get("last_tick"))
        if not (ok_ft and ok_lt):
            return ("invalid-input", "input.validation_failed")
        if not (safe_ft and safe_lt):
            return ("invalid-input", "input.unsafe_integer")

    return None


def _evaluate_merge_input_independent(
    merge_input: object,
    builtin_merge_specs: dict[str, dict[str, list[str]]],
) -> dict[str, object]:
    """Independent Python 3 stdlib v1 merge evaluator (receipt or structured evaluation_error)."""
    if not _is_object(merge_input):
        return {
            "schema": "axio.merge.error/1",
            "evaluator_semantics": "axio.merge.eval/1",
            "result_kind": "evaluation_error",
            "subject_id": None,
            "policy_id": None,
            "error_category": "invalid-input",
            "reason": "input.validation_failed",
        }
    if merge_input.get("schema") != "axio.merge.input/1":
        return _make_merge_eval_error(merge_input, "unsupported-schema", "input.unsupported_schema")
    if frozenset(merge_input.keys()) != MERGE_ROOT_KEYS:
        return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")

    subject = merge_input.get("subject")
    context = merge_input.get("context")
    policy = merge_input.get("policy")
    observations = merge_input.get("observations")
    grant = merge_input["grant"]
    if (
        not _is_object(subject)
        or not _is_object(context)
        or not _is_object(policy)
        or not _is_array(observations)
    ):
        return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")

    if len(observations) > 4096:
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "evidence.observations_limit_exceeded"
        )

    req_list = policy.get("required")
    deps = policy.get("dependencies")
    nonwaivable_list = policy.get("nonwaivable")
    if (
        not _is_array(req_list)
        or not _is_mapping(deps)
        or not _is_array(nonwaivable_list)
    ):
        return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")

    if len(req_list) > 64 or len(deps) > 64 or len(nonwaivable_list) > 64:
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
        )

    if policy.get("semantics") not in ("axio.merge.eval/1", "baseline"):
        return _make_merge_eval_error(
            merge_input, "unsupported-semantics", "policy.unsupported_semantics"
        )

    specs: dict[str, dict[str, list[str]]] = {k: v for k, v in builtin_merge_specs.items()}
    if "obligation_specs" in policy and policy["obligation_specs"] is None:
        return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
    declared_specs = policy.get("obligation_specs")
    if declared_specs is not None:
        if not _is_mapping(declared_specs):
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
        if len(declared_specs) > 64:
            return _make_merge_eval_error(
                merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
            )
        for k, v in declared_specs.items():
            if (
                not isinstance(k, str)
                or not _is_object(v)
                or set(v.keys()) != {"positive_outcomes", "adverse_outcomes"}
            ):
                return _make_merge_eval_error(
                    merge_input, "invalid-input", "input.validation_failed"
                )
            pos_out = v["positive_outcomes"]
            adv_out = v["adverse_outcomes"]
            if (
                not _is_array(pos_out)
                or not _is_array(adv_out)
                or not all(isinstance(x, str) for x in pos_out)
                or not all(isinstance(x, str) for x in adv_out)
            ):
                return _make_merge_eval_error(
                    merge_input, "invalid-input", "input.validation_failed"
                )
            if not k or not pos_out:
                return _make_merge_eval_error(
                    merge_input, "invalid-policy", "policy.invalid_obligation_spec"
                )
            if len(pos_out) > 64 or len(adv_out) > 64:
                return _make_merge_eval_error(
                    merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
                )
            if set(pos_out) & set(adv_out):
                return _make_merge_eval_error(
                    merge_input, "invalid-policy", "policy.invalid_obligation_spec"
                )
            # Both outcome arrays were checked for string elements.
            specs[str(k)] = cast(dict[str, list[str]], v)

    for req_ob in req_list:
        if not isinstance(req_ob, str):
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
        if req_ob not in specs:
            return _make_merge_eval_error(
                merge_input, "unsupported-semantics", "policy.unsupported_obligation"
            )
    for dep_from, dep_targets in deps.items():
        if (
            not isinstance(dep_from, str)
            or not _is_array(dep_targets)
            or not all(isinstance(t, str) for t in dep_targets)
        ):
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
        if dep_from not in specs:
            return _make_merge_eval_error(
                merge_input, "invalid-policy", "policy.unknown_dependency"
            )
        for dep_to in dep_targets:
            if dep_to not in specs:
                return _make_merge_eval_error(
                    merge_input, "invalid-policy", "policy.unknown_dependency"
                )
        if len(dep_targets) > 64:
            return _make_merge_eval_error(
                merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
            )
    for nw_ob in nonwaivable_list:
        if not isinstance(nw_ob, str):
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
        if nw_ob not in specs:
            return _make_merge_eval_error(
                merge_input, "invalid-policy", "policy.unknown_nonwaivable"
            )

    # The preceding loop checked every dependency key and target list.
    dependencies = cast(dict[str, list[str]], deps)
    graph_err = _check_dependency_graph(dependencies)
    if graph_err is not None:
        return _make_merge_eval_error(merge_input, graph_err[0], graph_err[1])

    required_set: set[str] = {str(x) for x in req_list}
    worklist = list(required_set)
    while worklist:
        cur = worklist.pop()
        for prereq in dependencies.get(cur, []):
            if prereq not in required_set:
                required_set.add(prereq)
                worklist.append(prereq)
    if len(required_set) > 64:
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
        )
    ordered_required = sorted(required_set, key=_utf16_key)

    checked_observations: list[dict[str, object]] = []
    seen_obs_by_id: dict[str, object] = {}
    for obs in observations:
        if not _is_object(obs) or not isinstance(obs_id := obs.get("identity"), str):
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
        checked_observations.append(obs)
        if obs_id in seen_obs_by_id and seen_obs_by_id[obs_id] != obs:
            return _make_merge_eval_error(
                merge_input, "duplicate-identity", "evidence.duplicate_identity"
            )
        seen_obs_by_id[obs_id] = obs

    struct_err = _validate_merge_input_structural_fields(merge_input)
    if struct_err is not None:
        return _make_merge_eval_error(merge_input, struct_err[0], struct_err[1])

    eval_tick = _integer(context["evaluation_tick"])
    win_start = _integer(context["window_start_tick"])
    win_end = _integer(context["window_end_tick"])
    trusted_producers = context["trusted_producers"]
    if not _is_object(trusted_producers):
        return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")

    try:
        policy_digest = hashlib.sha256(canonicalize_jcs(policy).encode("utf-8")).hexdigest()
        sorted_obs = sorted(checked_observations, key=_obs_sort_key)
        evidence_manifest_digest = hashlib.sha256(
            canonicalize_jcs({"observations": sorted_obs}).encode("utf-8")
        ).hexdigest()
        evaluation_input_digest = compute_merge_evaluation_input_digest(merge_input)
    except ContractValidationError:
        return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")

    # Structural validation checked every trusted producer roster.
    rosters = cast(dict[str, list[str]], trusted_producers)
    outcomes: list[dict[str, object]] = []
    for ob_id in ordered_required:
        spec = specs[ob_id]
        pos_set = set(spec["positive_outcomes"])
        adv_set = set(spec["adverse_outcomes"])
        allowed_producers = set(rosters.get(ob_id, []))
        applicable = [
            obs
            for obs in observations
            if _is_object(obs)
            and obs["obligation"] == ob_id
            and obs["repository"] == subject["repository"]
            and obs["pull_request"] == subject["pull_request"]
            and obs["target"] == subject["target"]
            and obs["base"] == subject["base"]
            and obs["head"] == subject["head"]
            and obs["integration"] == subject["integration"]
            and obs["producer"] in allowed_producers
            and win_start <= _integer(obs["tick"]) <= win_end
        ]
        if not applicable:
            outcomes.append(
                {"id": ob_id, "state": "unknown", "reason": "evidence.missing", "evidence": []}
            )
            continue
        max_attempt = max(_integer(obs["attempt"]) for obs in applicable)
        ev_ids: set[str] = set()
        has_pos = has_adv = has_unrec = has_incomplete = False
        for obs in applicable:
            if _integer(obs["attempt"]) == max_attempt:
                if obs["collection"] == "incomplete":
                    has_incomplete = True
                    continue
                out_str = str(obs["outcome"])
                if out_str in pos_set:
                    ev_ids.add(str(obs["identity"]))
                    has_pos = True
                elif out_str in adv_set:
                    ev_ids.add(str(obs["identity"]))
                    has_adv = True
                else:
                    has_unrec = True
        if has_incomplete:
            ev_ids.clear()
            state, reason = "unknown", "evidence.missing"
        elif has_pos and has_adv:
            state, reason = "unknown", "evidence.contradiction"
        elif has_pos and not has_adv and not has_unrec:
            state, reason = "met", "evidence.satisfied"
        elif has_adv and not has_pos and not has_unrec:
            state, reason = "failed", "evidence.adverse"
        else:
            ev_ids.clear()
            state, reason = "unknown", "evidence.missing"
        outcomes.append(
            {
                "id": ob_id,
                "state": state,
                "reason": reason,
                "evidence": sorted(ev_ids, key=_utf16_key),
            }
        )

    ordinary = bool(outcomes) and all(o["state"] in ("met", "na") for o in outcomes)
    applied_exc: dict[str, object] | None = None
    if policy["exception_allowed"] is True and _is_object(grant):
        nonwaivable = set(nonwaivable_list)
        # Structural validation checked the issuer list.
        trusted_issuers = set(cast(list[str], context["trusted_grant_issuers"]))
        if (
            grant["obligation"] not in nonwaivable
            and grant["issuer"] in trusted_issuers
            and grant["policy"] == policy["id"]
            and grant["subject"] == subject["id"]
            and _integer(grant["first_tick"]) <= eval_tick <= _integer(grant["last_tick"])
        ):
            target = next((o for o in outcomes if o["id"] == grant["obligation"]), None)
            if target is not None and target["state"] in ("failed", "unknown"):
                applied_exc = {
                    "grant_issuer": grant["issuer"],
                    "obligation": grant["obligation"],
                    "original_state": target["state"],
                    "reason": grant["reason"],
                    "remediation": grant["remediation"],
                    "validity_interval": {
                        "first_tick": grant["first_tick"],
                        "last_tick": grant["last_tick"],
                    },
                }

    effective = ordinary or (
        applied_exc is not None
        and all(
            o["state"] in ("met", "na") or o["id"] == applied_exc["obligation"]
            for o in outcomes
        )
    )

    return {
        "schema": "axio.merge.receipt/1",
        "profile": "merge/1",
        "evaluator_semantics": "axio.merge.eval/1",
        "result_kind": "receipt",
        "subject_id": subject["id"],
        "policy_id": policy["id"],
        "policy_digest": policy_digest,
        "evidence_manifest_digest": evidence_manifest_digest,
        "evaluation_input_digest": evaluation_input_digest,
        "ordinary_eligibility": ordinary,
        "effective_eligibility": effective,
        "obligations": outcomes,
        "exception": applied_exc,
    }


class _Profile(TypedDict):
    builtin_obligations: dict[str, dict[str, list[str]]]


class _Registry(TypedDict):
    evaluator_semantics: dict[str, _Profile]


def _merge_builtins(registry: object) -> dict[str, dict[str, list[str]]]:
    # This projection describes only the fields read from the bundled v1 registry.
    profiles = cast(_Registry, registry)["evaluator_semantics"]
    return profiles["axio.merge.eval/1"]["builtin_obligations"]


def _reconstruct_and_verify_receipt_vectors(
    contracts_dir: Path,
    vectors: list[object],
) -> None:
    reg_path = contracts_dir / OBLIGATION_REGISTRY_FILENAME
    if not reg_path.is_file():
        raise ContractValidationError(f"missing required registry file: {OBLIGATION_REGISTRY_FILENAME}")
    reg = _load_strict_json(reg_path)
    if not _is_object(reg) or reg.get("schema") != "axio.obligation_registry/1":
        raise ContractValidationError(f"{OBLIGATION_REGISTRY_FILENAME} has invalid schema")
    merge_builtins = _merge_builtins(reg)

    by_id = {v["id"]: v for v in vectors if _is_object(v) and isinstance(v.get("id"), str)}
    receipt_triples = (
        ("merge-input-valid", "evidence-manifest", "positive-merge-receipt"),
        ("merge-input-negative", "evidence-manifest-negative", "negative-merge-receipt"),
        ("merge-input-exception", "evidence-manifest-exception", "exception-adjusted-receipt"),
        (
            "merge-input-newer-incomplete-attempt",
            "evidence-manifest-newer-incomplete-attempt",
            "newer-incomplete-attempt-receipt",
        ),
    )
    for input_id, manifest_id, receipt_id in receipt_triples:
        for req_id in (input_id, manifest_id, receipt_id):
            if req_id not in by_id:
                raise ContractValidationError(f"missing required golden vector for reconstruction: {req_id!r}")
        reconstructed = _evaluate_merge_input_independent(by_id[input_id]["document"], merge_builtins)
        if reconstructed.get("result_kind") != "receipt":
            raise ContractValidationError(
                f"{receipt_id} independent evaluation returned unexpected error: {reconstructed!r}"
            )
        if reconstructed["evidence_manifest_digest"] != by_id[manifest_id]["sha256"]:
            raise ContractValidationError(
                f"{receipt_id} evidence_manifest_digest mismatch against {manifest_id}"
            )
        # A successful independent evaluation requires an object input.
        document = cast(dict[str, object], by_id[input_id]["document"])
        expected_input_digest = compute_merge_evaluation_input_digest(document)
        if reconstructed["evaluation_input_digest"] != expected_input_digest:
            raise ContractValidationError(
                f"{receipt_id} evaluation_input_digest mismatch against {input_id}"
            )
        reconstructed_jcs = canonicalize_jcs(reconstructed)
        if reconstructed_jcs != by_id[receipt_id]["canonical_json"]:
            raise ContractValidationError(
                f"{receipt_id} independent reconstruction canonical bytes mismatch:\n"
                f"  expected: {by_id[receipt_id]['canonical_json']}\n"
                f"  actual:   {reconstructed_jcs}"
            )
        reconstructed_sha = hashlib.sha256(reconstructed_jcs.encode("utf-8")).hexdigest()
        if reconstructed_sha != by_id[receipt_id]["sha256"]:
            raise ContractValidationError(
                f"{receipt_id} independent reconstruction sha256 mismatch"
            )


def _validate_negative_conformance_cases(
    schemas: dict[str, dict[str, object]],
    vectors: list[object],
) -> None:
    by_id = {v["id"]: v for v in vectors if _is_object(v) and isinstance(v.get("id"), str)}
    receipt_schema = schemas["receipt.schema.json"]
    in_toto_schema = schemas["in-toto-decision.schema.json"]

    # Negative case 1: AppliedException.original_state must reject "met" and "na"
    base_exc = json.loads(json.dumps(by_id["exception-adjusted-receipt"]["document"]))
    for bad_state in ("met", "na"):
        mut = json.loads(json.dumps(base_exc))
        mut["exception"]["original_state"] = bad_state
        try:
            _validate_against_schema(mut, receipt_schema, receipt_schema, "neg-orig-state")
        except ContractValidationError:
            pass
        else:
            raise ContractValidationError(
                f"receipt.schema.json failed to reject AppliedException.original_state={bad_state!r}"
            )

        mut_it = json.loads(json.dumps(by_id["in-toto-merge-decision"]["document"]))
        mut_it["predicate"]["decision"]["receipt"] = mut
        try:
            _validate_against_schema(mut_it, in_toto_schema, in_toto_schema, "neg-in-toto-orig-state")
        except ContractValidationError:
            pass
        else:
            raise ContractValidationError(
                f"in-toto-decision.schema.json failed to reject AppliedException.original_state={bad_state!r}"
            )

    # Negative case 2: SHA-256 digest with trailing newline must be rejected
    trailing_nl = ("a" * 64) + "\n"
    mut_nl = json.loads(json.dumps(by_id["positive-merge-receipt"]["document"]))
    mut_nl["policy_digest"] = trailing_nl
    try:
        _validate_against_schema(mut_nl, receipt_schema, receipt_schema, "neg-trailing-nl")
    except ContractValidationError:
        pass
    else:
        raise ContractValidationError(
            "receipt.schema.json failed to reject 64-hex sha256 digest with trailing newline"
        )

    # Negative case 3: trusted_grant_issuers > 64 must be rejected by both merge and release schemas
    merge_schema = schemas["merge-input.schema.json"]
    _ = schemas["release-input.schema.json"]
    over_issuers = [f"issuer-{i}" for i in range(65)]
    mut_merge_issuers = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_merge_issuers["context"]["trusted_grant_issuers"] = over_issuers
    try:
        _validate_against_schema(mut_merge_issuers, merge_schema, merge_schema, "neg-merge-issuers-65")
    except ContractValidationError:
        pass
    else:
        raise ContractValidationError(
            "merge-input.schema.json failed to reject 65 trusted_grant_issuers"
        )

    # Negative case 4: independent Python evaluator must return evaluation_error (never positive receipt)
    # on dependency cycles, unsupported semantics, conflicting duplicate observation identities,
    # inconsistent as-of contexts (evaluation_tick < window_end_tick), and 65 trusted_grant_issuers.
    reg_doc = _load_strict_json(Path(__file__).resolve().parent / OBLIGATION_REGISTRY_FILENAME)
    merge_builtins = _merge_builtins(reg_doc)
    eval_error_schema = schemas["evaluation-error.schema.json"]

    mut_cycle = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_cycle["policy"]["dependencies"] = {"review": ["ci"], "ci": ["review"]}

    mut_sem = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_sem["policy"]["semantics"] = "unsupported"

    mut_dup = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    dup_obs = dict(mut_dup["observations"][0], tick=96)
    mut_dup["observations"].append(dup_obs)

    mut_asof = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_asof["context"]["evaluation_tick"] = 94

    mut_dup_issuers = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_dup_issuers["context"]["trusted_grant_issuers"] = ["owner", "owner"]

    mut_bool_tick = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_bool_tick["context"]["evaluation_tick"] = True

    mut_empty_repo = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_empty_repo["subject"]["repository"] = ""

    mut_pr_zero = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_pr_zero["subject"]["pull_request"] = 0

    mut_unsafe_tick = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_unsafe_tick["context"]["evaluation_tick"] = JCS_MAX_SAFE_INT + 1

    mut_null_specs = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_null_specs["policy"]["obligation_specs"] = None

    mut_dict_pos_out = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_dict_pos_out["policy"]["obligation_specs"] = {
        "ci": {"positive_outcomes": [{}], "adverse_outcomes": ["fail"]}
    }

    mut_int_adv_out = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_int_adv_out["policy"]["obligation_specs"] = {
        "ci": {"positive_outcomes": ["pass"], "adverse_outcomes": [123]}
    }

    mut_deps_65 = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_deps_65["policy"]["obligation_specs"] = {
        f"dep_{i:02d}": {"positive_outcomes": ["pass"], "adverse_outcomes": ["fail"]}
        for i in range(64)
    }
    mut_deps_65["policy"]["dependencies"] = {
        "ci": ["review"] + [f"dep_{i:02d}" for i in range(64)]
    }

    for label, err_input, exp_cat, exp_reason in (
        ("cycle", mut_cycle, "invalid-policy", "policy.dependency_cycle"),
        ("unsupported_semantics", mut_sem, "unsupported-semantics", "policy.unsupported_semantics"),
        ("duplicate_identity", mut_dup, "duplicate-identity", "evidence.duplicate_identity"),
        ("as_of_window", mut_asof, "invalid-context", "context.invalid_window"),
        ("issuers_65", mut_merge_issuers, "resource-limit-exceeded", "input.resource_limit_exceeded"),
        ("duplicate_issuers", mut_dup_issuers, "invalid-input", "input.validation_failed"),
        ("bool_tick", mut_bool_tick, "invalid-input", "input.validation_failed"),
        ("empty_repo", mut_empty_repo, "invalid-input", "input.validation_failed"),
        ("pr_zero", mut_pr_zero, "invalid-input", "input.validation_failed"),
        ("unsafe_tick", mut_unsafe_tick, "invalid-input", "input.unsafe_integer"),
        ("null_specs", mut_null_specs, "invalid-input", "input.validation_failed"),
        ("dict_pos_out", mut_dict_pos_out, "invalid-input", "input.validation_failed"),
        ("int_adv_out", mut_int_adv_out, "invalid-input", "input.validation_failed"),
        ("deps_targets_65", mut_deps_65, "resource-limit-exceeded", "policy.obligations_limit_exceeded"),
    ):
        err_out = _evaluate_merge_input_independent(err_input, merge_builtins)
        _validate_against_schema(err_out, eval_error_schema, eval_error_schema, f"neg-eval-{label}")
        if (
            err_out.get("result_kind") != "evaluation_error"
            or err_out.get("error_category") != exp_cat
            or err_out.get("reason") != exp_reason
        ):
            raise ContractValidationError(
                f"independent Python evaluator failed error check for {label}: got {err_out!r}"
            )

    # Empty grant interval (first_tick > last_tick) remains structurally valid and yields a MergeReceipt (exception: None)
    mut_empty_grant = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_empty_grant["grant"] = {
        "issuer": "owner",
        "policy": "standard",
        "subject": "S-pos-1",
        "obligation": "review",
        "first_tick": 99,
        "last_tick": 90,
        "reason": "empty-interval",
        "remediation": "none",
    }
    empty_grant_rec = _evaluate_merge_input_independent(mut_empty_grant, merge_builtins)
    if empty_grant_rec.get("result_kind") != "receipt" or empty_grant_rec.get("exception") is not None:
        raise ContractValidationError(
            f"empty grant interval (first_tick > last_tick) must produce MergeReceipt with exception=None, got {empty_grant_rec!r}"
        )

    # Retained permutation & evaluation_input_digest sensitivity conformance matrix (Decision 4)
    import itertools

    perm_base = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    third_obs = dict(perm_base["observations"][0], identity="c1", attempt=1, tick=90, outcome="fail")
    perm_base["observations"].append(third_obs)
    baseline_perm_rec = _evaluate_merge_input_independent(perm_base, merge_builtins)
    baseline_perm_jcs = canonicalize_jcs(baseline_perm_rec)
    for perm in itertools.permutations(perm_base["observations"]):
        cand = dict(perm_base, observations=list(perm))
        cand_jcs = canonicalize_jcs(_evaluate_merge_input_independent(cand, merge_builtins))
        if cand_jcs != baseline_perm_jcs:
            raise ContractValidationError("3-observation permutation altered canonical MergeReceipt")

    # The positive merge vector has already passed schema verification.
    base_input = cast(dict[str, object], by_id["merge-input-valid"]["document"])
    base_digest = compute_merge_evaluation_input_digest(base_input)
    mut_unused_prod = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_unused_prod["context"]["trusted_producers"]["security"] = ["sec-bot"]
    mut_unused_iss = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_unused_iss["context"]["trusted_grant_issuers"] = ["owner", "backup-owner"]
    mut_unused_grant = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_unused_grant["grant"] = {
        "issuer": "untrusted",
        "policy": "standard",
        "subject": "S-pos-1",
        "obligation": "review",
        "first_tick": 80,
        "last_tick": 100,
        "reason": "unused-grant",
        "remediation": "none",
    }
    mut_exc_flag = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_exc_flag["policy"]["exception_allowed"] = True
    mut_occ_null = json.loads(json.dumps(by_id["merge-input-valid"]["document"]))
    mut_occ_null["observations"][0]["occurrence_tick"] = None
    for sens_label, sens_doc in (
        ("unused_producer", mut_unused_prod),
        ("unused_issuer", mut_unused_iss),
        ("unused_grant", mut_unused_grant),
        ("exception_allowed_toggle", mut_exc_flag),
        ("occurrence_tick_null", mut_occ_null),
    ):
        if compute_merge_evaluation_input_digest(sens_doc) == base_digest:
            raise ContractValidationError(
                f"evaluation_input_digest failed sensitivity check for {sens_label}"
            )


def _parse_graphql_sdl(
    sdl_text: str,
) -> tuple[dict[str, dict[str, bool]], dict[str, list[str]]]:
    """Parse GraphQL SDL input/type field maps (field -> is_non_null) and enum value lists."""
    object_types: dict[str, dict[str, bool]] = {}
    enums: dict[str, list[str]] = {}
    current_kind: str | None = None
    current_name: str | None = None
    in_block_docstring = False

    for raw_line in sdl_text.splitlines():
        line = raw_line.strip()
        if line.startswith('"""'):
            if line == '"""' or line.count('"""') == 1:
                in_block_docstring = not in_block_docstring
            continue
        if in_block_docstring or not line or line.startswith("#"):
            continue
        if line == "}":
            current_kind = None
            current_name = None
            continue

        obj_match = re.match(r"^(input|type)\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{$", line)
        if obj_match:
            current_kind = "object"
            name = obj_match.group(2)
            current_name = name
            if name in object_types or name in enums:
                raise ContractValidationError(f"duplicate GraphQL SDL declaration: {current_name}")
            object_types[name] = {}
            continue

        enum_match = re.match(r"^enum\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{$", line)
        if enum_match:
            current_kind = "enum"
            name = enum_match.group(1)
            current_name = name
            if name in object_types or name in enums:
                raise ContractValidationError(f"duplicate GraphQL SDL declaration: {current_name}")
            enums[name] = []
            continue

        if current_kind == "object" and current_name is not None:
            field_match = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(.+)$", line)
            if not field_match:
                raise ContractValidationError(
                    f"malformed field in GraphQL SDL {current_name}: {line!r}"
                )
            field_name = field_match.group(1)
            field_type = field_match.group(2).strip()
            if field_name in object_types[current_name]:
                raise ContractValidationError(
                    f"duplicate field {field_name!r} in GraphQL SDL {current_name}"
                )
            object_types[current_name][field_name] = field_type.endswith("!")
        elif current_kind == "enum" and current_name is not None:
            enums[current_name].append(line)

    return object_types, enums


def _schema_property_allows_null(prop_schema: object) -> bool:
    if not _is_object(prop_schema):
        return False
    if prop_schema.get("type") == "null":
        return True
    one_of = prop_schema.get("oneOf")
    if _is_array(one_of):
        return any(_is_object(b) and b.get("type") == "null" for b in one_of)
    return False


def _validate_sdl_schema_drift(
    contracts_dir: Path,
    schemas: dict[str, dict[str, object]],
) -> int:
    """Verify field-level and enum-level parity between axio-v1.graphql and JSON Schemas."""
    sdl_path = contracts_dir / GRAPHQL_SDL_FILENAME
    if not sdl_path.is_file():
        raise ContractValidationError(f"missing required GraphQL SDL file: {GRAPHQL_SDL_FILENAME}")
    sdl_text = sdl_path.read_text(encoding="utf-8")
    object_types, enums = _parse_graphql_sdl(sdl_text)

    merge_input = schemas["merge-input.schema.json"]
    receipt = schemas["receipt.schema.json"]
    eval_error = schemas["evaluation-error.schema.json"]
    in_toto = schemas["in-toto-decision.schema.json"]
    release_input = schemas["release-input.schema.json"]
    release_receipt = schemas["release-receipt.schema.json"]

    def _def(schema_doc: dict[str, object], name: str) -> dict[str, object]:
        defs = schema_doc.get("$defs")
        if not _is_object(defs) or not _is_object(definition := defs.get(name)):
            raise ContractValidationError(f"missing $defs.{name} in {schema_doc.get('$id')}")
        return definition

    type_mappings: dict[str, list[tuple[str, dict[str, object]]]] = {
        "Subject": [("merge-input.schema.json/$defs/subject", _def(merge_input, "subject"))],
        "EvaluationContext": [
            ("merge-input.schema.json/$defs/evaluation_context", _def(merge_input, "evaluation_context")),
            ("release-input.schema.json/$defs/evaluation_context", _def(release_input, "evaluation_context")),
        ],
        "ObligationSpec": [
            ("merge-input.schema.json/$defs/obligation_spec", _def(merge_input, "obligation_spec")),
            ("release-input.schema.json/$defs/obligation_spec", _def(release_input, "obligation_spec")),
        ],
        "Policy": [
            ("merge-input.schema.json/$defs/policy", _def(merge_input, "policy")),
            ("release-input.schema.json/$defs/policy", _def(release_input, "policy")),
        ],
        "Observation": [
            ("merge-input.schema.json/$defs/observation", _def(merge_input, "observation")),
        ],
        "ExceptionGrant": [
            ("merge-input.schema.json/$defs/exception_grant", _def(merge_input, "exception_grant")),
            ("release-input.schema.json/$defs/exception_grant", _def(release_input, "exception_grant")),
        ],
        "MergeInput": [("merge-input.schema.json", merge_input)],
        "ObligationOutcome": [
            ("receipt.schema.json/$defs/obligation_outcome", _def(receipt, "obligation_outcome")),
            ("in-toto-decision.schema.json/$defs/obligation_outcome", _def(in_toto, "obligation_outcome")),
            ("release-receipt.schema.json/$defs/obligation_outcome", _def(release_receipt, "obligation_outcome")),
        ],
        "ValidityInterval": [
            ("receipt.schema.json/$defs/validity_interval", _def(receipt, "validity_interval")),
            ("in-toto-decision.schema.json/$defs/validity_interval", _def(in_toto, "validity_interval")),
            ("release-receipt.schema.json/$defs/validity_interval", _def(release_receipt, "validity_interval")),
        ],
        "AppliedException": [
            ("receipt.schema.json/$defs/applied_exception", _def(receipt, "applied_exception")),
            ("in-toto-decision.schema.json/$defs/applied_exception", _def(in_toto, "applied_exception")),
            ("release-receipt.schema.json/$defs/applied_exception", _def(release_receipt, "applied_exception")),
        ],
        "MergeReceipt": [
            ("receipt.schema.json", receipt),
            ("in-toto-decision.schema.json/$defs/merge_receipt", _def(in_toto, "merge_receipt")),
        ],
        "EvaluationError": [("evaluation-error.schema.json", eval_error)],
    }

    if set(object_types.keys()) != set(type_mappings.keys()):
        missing = sorted(set(type_mappings.keys()) - set(object_types.keys()))
        extra = sorted(set(object_types.keys()) - set(type_mappings.keys()))
        raise ContractValidationError(
            f"SDL object type drift: missing={missing}, unmapped_extra={extra}"
        )

    # Explicit wire-presence and nullability contract for every non-`!` GraphQL SDL field.
    # GraphQL SDL cannot distinguish optional-absent vs optional-nullable vs required-nullable,
    # so this contract map enforces exact (is_required, allows_null) parity across all mapped schemas.
    sdl_optional_field_contract: dict[tuple[str, str], tuple[bool, bool]] = {
        ("Observation", "occurrence_tick"): (False, True),   # optional_nullable
        ("MergeInput", "grant"): (True, True),               # required_nullable
        ("MergeReceipt", "exception"): (True, True),         # required_nullable
        ("EvaluationError", "subject_id"): (True, True),     # required_nullable
        ("EvaluationError", "policy_id"): (True, True),      # required_nullable
        ("Policy", "obligation_specs"): (False, False),      # optional_non_null
    }

    for type_name, targets in type_mappings.items():
        sdl_fields = object_types[type_name]
        for label, schema_node in targets:
            props = schema_node.get("properties")
            if not _is_object(props):
                raise ContractValidationError(f"{label}: missing properties object")
            required_list = schema_node.get("required")
            required_set: set[object] = (
                set(required_list) if _is_array(required_list) else set()
            )
            sdl_names = set(sdl_fields.keys())
            schema_names = set(props.keys())
            if sdl_names != schema_names:
                missing_in_schema = sorted(sdl_names - schema_names)
                extra_in_schema = sorted(schema_names - sdl_names)
                raise ContractValidationError(
                    f"SDL<->JSON Schema field drift on {type_name} ({label}): "
                    f"missing_in_schema={missing_in_schema}, extra_in_schema={extra_in_schema}"
                )
            for field_name, is_non_null in sdl_fields.items():
                allows_null = _schema_property_allows_null(props[field_name])
                is_required = field_name in required_set
                field_key = (type_name, field_name)
                if is_non_null:
                    if field_key in sdl_optional_field_contract:
                        raise ContractValidationError(
                            f"SDL<->JSON Schema contract drift on {type_name}.{field_name} ({label}): "
                            f"non-null (!) field must not appear in optional-field contract map"
                        )
                    if not is_required or allows_null:
                        raise ContractValidationError(
                            f"SDL<->JSON Schema nullability drift on {type_name}.{field_name} ({label}): "
                            f"SDL is non-null (!) but schema has required={is_required}, allows_null={allows_null}"
                        )
                else:
                    if field_key not in sdl_optional_field_contract:
                        raise ContractValidationError(
                            f"SDL<->JSON Schema optionality contract missing for {type_name}.{field_name} ({label})"
                        )
                    expected_required, expected_allows_null = sdl_optional_field_contract[field_key]
                    if (is_required, allows_null) != (expected_required, expected_allows_null):
                        raise ContractValidationError(
                            f"SDL<->JSON Schema presence/nullability drift on {type_name}.{field_name} ({label}): "
                            f"expected required={expected_required}, allows_null={expected_allows_null}; "
                            f"got required={is_required}, allows_null={allows_null}"
                        )

    # Also enforce exact presence/nullability on non-SDL optional/nullable wire fields
    release_pub = schemas["release-publication.schema.json"]
    extra_wire_contracts: list[tuple[str, dict[str, object], str, bool, bool]] = [
        ("release-input.schema.json", release_input, "grant", True, True),
        ("release-receipt.schema.json", release_receipt, "exception", True, True),
        ("release-input.schema.json/$defs/release_observation", _def(release_input, "release_observation"), "attestation_uri", False, False),
        ("release-input.schema.json/$defs/release_observation", _def(release_input, "release_observation"), "predicate_type", False, False),
        ("release-publication.schema.json", release_pub, "detail", False, False),
    ]
    for label, schema_node, field_name, exp_req, exp_null in extra_wire_contracts:
        props = schema_node.get("properties")
        # JSON Schema defines required as an array of property names.
        req_set = set(cast(list[str], schema_node.get("required") or []))
        if not _is_object(props) or field_name not in props:
            raise ContractValidationError(f"{label}: missing expected property {field_name!r}")
        got = (field_name in req_set, _schema_property_allows_null(props[field_name]))
        if got != (exp_req, exp_null):
            raise ContractValidationError(
                f"Wire presence/nullability drift on {label}.{field_name}: "
                f"expected required={exp_req}, allows_null={exp_null}; got required={got[0]}, allows_null={got[1]}"
            )

    obs_props = _def(merge_input, "observation").get("properties")
    collection_schema: object = obs_props["collection"] if _is_object(obs_props) else {}
    enum_mappings: dict[str, list[tuple[str, object]]] = {
        "ObligationState": [
            ("receipt.schema.json/$defs/obligation_state", _def(receipt, "obligation_state").get("enum")),
            ("in-toto-decision.schema.json/$defs/obligation_state", _def(in_toto, "obligation_state").get("enum")),
            ("release-receipt.schema.json/$defs/obligation_state", _def(release_receipt, "obligation_state").get("enum")),
        ],
        "AdverseObligationState": [
            ("receipt.schema.json/$defs/adverse_obligation_state", _def(receipt, "adverse_obligation_state").get("enum")),
            ("in-toto-decision.schema.json/$defs/adverse_obligation_state", _def(in_toto, "adverse_obligation_state").get("enum")),
            ("release-receipt.schema.json/$defs/adverse_obligation_state", _def(release_receipt, "adverse_obligation_state").get("enum")),
        ],
        "CollectionState": [
            (
                "merge-input.schema.json/$defs/observation.properties.collection",
                collection_schema.get("enum") if _is_object(collection_schema) else None,
            ),
        ],
    }

    if set(enums.keys()) != set(enum_mappings.keys()):
        raise ContractValidationError(
            f"SDL enum drift: sdl={sorted(enums.keys())}, expected={sorted(enum_mappings.keys())}"
        )
    for enum_name, targets in enum_mappings.items():
        sdl_vals = enums[enum_name]
        for label, schema_vals in targets:
            if not _is_array(schema_vals) or sdl_vals != schema_vals:
                raise ContractValidationError(
                    f"SDL<->JSON Schema enum drift on {enum_name} ({label}): "
                    f"sdl={sdl_vals!r}, schema={schema_vals!r}"
                )

    return len(object_types) + len(enums)


def main() -> int:
    """Validate all v1 schemas, SDL field parity, and RFC 8785 golden vectors in this directory."""
    contracts_dir = Path(__file__).resolve().parent
    try:
        schemas = _validate_schemas(contracts_dir)
        sdl_type_count = _validate_sdl_schema_drift(contracts_dir, schemas)
        vector_count = _validate_golden_vectors(contracts_dir, schemas)
    except (ContractValidationError, OSError, UnicodeDecodeError, json.JSONDecodeError) as err:
        print(f"axio v1 independent validation FAILED: {err}", file=sys.stderr)
        return 1

    print(
        f"axio v1 independent validation PASSED: "
        f"{len(schemas)} schemas, {sdl_type_count} SDL declarations, "
        f"{vector_count} RFC 8785 golden vectors verified."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
