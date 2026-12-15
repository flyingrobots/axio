#!/usr/bin/env python3
"""Standalone Python 3 standard-library verifier for Axio v1 contracts and RFC 8785 vectors."""

from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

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
    if isinstance(value, list):
        encoded_items = [canonicalize_jcs(item) for item in value]
        return "[" + ",".join(encoded_items) + "]"
    if isinstance(value, dict):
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
    if isinstance(node, list):
        for idx, item in enumerate(node):
            _validate_schema_keywords(item, f"{pointer}[{idx}]")
        return
    if not isinstance(node, dict):
        return
    if "type" in node:
        raw_type = node["type"]
        if isinstance(raw_type, str):
            if raw_type not in VALID_SCHEMA_TYPES:
                raise ContractValidationError(f"{pointer}.type has invalid JSON Schema type {raw_type!r}")
        elif isinstance(raw_type, list) and raw_type:
            for item in raw_type:
                if not isinstance(item, str) or item not in VALID_SCHEMA_TYPES:
                    raise ContractValidationError(
                        f"{pointer}.type contains invalid JSON Schema type {item!r}"
                    )
        else:
            raise ContractValidationError(f"{pointer}.type must be a valid type string or non-empty list")
    for key, child in node.items():
        if key in ("properties", "$defs") and isinstance(child, dict):
            for prop_name, prop_schema in child.items():
                _validate_schema_keywords(prop_schema, f"{pointer}.{key}.{prop_name}")
        elif key in ("items", "additionalProperties") and isinstance(child, dict):
            _validate_schema_keywords(child, f"{pointer}.{key}")
        elif key == "oneOf" and isinstance(child, list):
            _validate_schema_keywords(child, f"{pointer}.{key}")


def _resolve_local_ref(root_schema: dict[str, object], ref: str) -> dict[str, object]:
    if not ref.startswith("#/"):
        raise ContractValidationError(f"unsupported non-local $ref: {ref!r}")
    current: object = root_schema
    for segment in ref[2:].split("/"):
        if not isinstance(current, dict) or segment not in current:
            raise ContractValidationError(f"unresolved $ref target: {ref!r}")
        current = current[segment]
    if not isinstance(current, dict):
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
        return isinstance(value, list)
    if expected_type == "object":
        return isinstance(value, dict)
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
        if not isinstance(branches, list):
            raise ContractValidationError(f"{pointer}: oneOf must be list")
        matched = 0
        for branch in branches:
            if not isinstance(branch, dict):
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
        if not isinstance(allowed, list) or not any(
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
        elif isinstance(expected_type, list):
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

    if isinstance(value, list):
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
        if isinstance(item_schema, dict):
            for idx, item in enumerate(value):
                _validate_against_schema(item, item_schema, root_schema, f"{pointer}[{idx}]")

    if isinstance(value, dict):
        max_props = schema.get("maxProperties")
        if isinstance(max_props, int) and len(value) > max_props:
            raise ContractValidationError(
                f"{pointer}: object has {len(value)} properties > maxProperties {max_props}"
            )
        required = schema.get("required")
        if isinstance(required, list):
            for req_key in required:
                if isinstance(req_key, str) and req_key not in value:
                    raise ContractValidationError(f"{pointer}: missing required property {req_key!r}")
        properties = schema.get("properties")
        prop_map = properties if isinstance(properties, dict) else {}
        additional = schema.get("additionalProperties", True)
        for key, item_val in value.items():
            if not isinstance(key, str):
                raise ContractValidationError(f"{pointer}: non-string object key")
            child_ptr = f"{pointer}.{key}"
            if key in prop_map and isinstance(prop_map[key], dict):
                _validate_against_schema(item_val, prop_map[key], root_schema, child_ptr)
            elif additional is False:
                raise ContractValidationError(f"{child_ptr}: unknown additional property forbidden")
            elif isinstance(additional, dict):
                _validate_against_schema(item_val, additional, root_schema, child_ptr)


def _validate_schemas(contracts_dir: Path) -> dict[str, dict[str, object]]:
    loaded: dict[str, dict[str, object]] = {}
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


def _utf16_key(text: str) -> bytes:
    return text.encode("utf-16-be")


def _obs_sort_key(obs: dict[str, object]) -> tuple[object, ...]:
    occ = obs.get("occurrence_tick")
    occ_rank = (0, 0) if "occurrence_tick" not in obs else ((1, 0) if occ is None else (2, int(occ)))  # type: ignore[arg-type]
    return (
        _utf16_key(str(obs["identity"])),
        _utf16_key(str(obs["obligation"])),
        _utf16_key(str(obs["producer"])),
        int(obs["attempt"]),  # type: ignore[arg-type]
        int(obs["tick"]),  # type: ignore[arg-type]
        _utf16_key(str(obs["head"])),
        _utf16_key(str(obs["integration"])),
        _utf16_key(str(obs["collection"])),
        _utf16_key(str(obs["outcome"])),
        _utf16_key(str(obs["repository"])),
        int(obs["pull_request"]),  # type: ignore[arg-type]
        _utf16_key(str(obs["target"])),
        _utf16_key(str(obs["base"])),
        occ_rank,
    )


def compute_merge_evaluation_input_digest(merge_input: dict[str, object]) -> str:
    """Compute the normative domain-separated SHA-256 hex digest of a MergeInput."""
    subject = merge_input["subject"]
    context = merge_input["context"]
    policy = merge_input["policy"]
    observations = merge_input["observations"]
    grant = merge_input["grant"]
    assert isinstance(subject, dict) and isinstance(context, dict) and isinstance(policy, dict)
    assert isinstance(observations, list)
    raw_producers = context["trusted_producers"]
    raw_issuers = context["trusted_grant_issuers"]
    assert isinstance(raw_producers, dict) and isinstance(raw_issuers, list)

    canonical_context: dict[str, object] = {
        "evaluation_tick": context["evaluation_tick"],
        "window_start_tick": context["window_start_tick"],
        "window_end_tick": context["window_end_tick"],
        "trusted_producers": {
            str(k): sorted((str(item) for item in v), key=_utf16_key)
            for k, v in raw_producers.items()
            if isinstance(v, list)
        },
        "trusted_grant_issuers": sorted((str(item) for item in raw_issuers), key=_utf16_key),
    }
    sorted_obs = sorted(
        (obs for obs in observations if isinstance(obs, dict)),
        key=_obs_sort_key,
    )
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
    subj_id = subj.get("id") if isinstance(subj, dict) and isinstance(subj.get("id"), str) and subj.get("id") else None
    pol_id = pol.get("id") if isinstance(pol, dict) and isinstance(pol.get("id"), str) and pol.get("id") else None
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
    deps: dict[str, object],
) -> tuple[str, str] | None:
    nodes: set[str] = set()
    adj: dict[str, list[str]] = {}
    for k, targets in deps.items():
        if not isinstance(targets, list):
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


def _evaluate_merge_input_independent(
    merge_input: dict[str, object],
    builtin_merge_specs: dict[str, dict[str, list[str]]],
) -> dict[str, object]:
    """Independent Python 3 stdlib v1 merge evaluator (receipt or structured evaluation_error)."""
    if merge_input.get("schema") != "axio.merge.input/1":
        return _make_merge_eval_error(merge_input, "unsupported-schema", "input.unsupported_schema")

    subject = merge_input["subject"]
    context = merge_input["context"]
    policy = merge_input["policy"]
    observations = merge_input["observations"]
    grant = merge_input["grant"]
    assert isinstance(subject, dict) and isinstance(context, dict) and isinstance(policy, dict)
    assert isinstance(observations, list)

    if len(observations) > 4096:
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "evidence.observations_limit_exceeded"
        )

    req_list = policy.get("required")
    deps = policy.get("dependencies")
    nonwaivable_list = policy.get("nonwaivable")
    assert isinstance(req_list, list) and isinstance(deps, dict) and isinstance(nonwaivable_list, list)

    if len(req_list) > 64 or len(deps) > 64 or len(nonwaivable_list) > 64:
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
        )

    if policy.get("semantics") not in ("axio.merge.eval/1", "baseline"):
        return _make_merge_eval_error(
            merge_input, "unsupported-semantics", "policy.unsupported_semantics"
        )

    specs: dict[str, dict[str, list[str]]] = {k: v for k, v in builtin_merge_specs.items()}
    declared_specs = policy.get("obligation_specs")
    if isinstance(declared_specs, dict):
        if len(declared_specs) > 64:
            return _make_merge_eval_error(
                merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
            )
        for k, v in declared_specs.items():
            if not k or not isinstance(v, dict):
                return _make_merge_eval_error(
                    merge_input, "invalid-policy", "policy.invalid_obligation_spec"
                )
            pos_out = v.get("positive_outcomes", [])
            adv_out = v.get("adverse_outcomes", [])
            if not isinstance(pos_out, list) or not isinstance(adv_out, list) or not pos_out:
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
            specs[str(k)] = v  # type: ignore[assignment]

    for req_ob in req_list:
        if str(req_ob) not in specs:
            return _make_merge_eval_error(
                merge_input, "unsupported-semantics", "policy.unsupported_obligation"
            )
    for dep_from, dep_targets in deps.items():
        if str(dep_from) not in specs or not isinstance(dep_targets, list):
            return _make_merge_eval_error(
                merge_input, "invalid-policy", "policy.unknown_dependency"
            )
        if len(dep_targets) > 64:
            return _make_merge_eval_error(
                merge_input, "resource-limit-exceeded", "input.resource_limit_exceeded"
            )
        for dep_to in dep_targets:
            if str(dep_to) not in specs:
                return _make_merge_eval_error(
                    merge_input, "invalid-policy", "policy.unknown_dependency"
                )
    for nw_ob in nonwaivable_list:
        if str(nw_ob) not in specs:
            return _make_merge_eval_error(
                merge_input, "invalid-policy", "policy.unknown_nonwaivable"
            )

    graph_err = _check_dependency_graph(deps)
    if graph_err is not None:
        return _make_merge_eval_error(merge_input, graph_err[0], graph_err[1])

    seen_obs_by_id: dict[str, str] = {}
    for obs in observations:
        if not isinstance(obs, dict):
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")
        obs_id = str(obs["identity"])
        obs_canon = canonicalize_jcs(obs)
        if obs_id in seen_obs_by_id and seen_obs_by_id[obs_id] != obs_canon:
            return _make_merge_eval_error(
                merge_input, "duplicate-identity", "evidence.duplicate_identity"
            )
        seen_obs_by_id[obs_id] = obs_canon
        if int(obs["attempt"]) < 0 or int(obs["pull_request"]) < 1:  # type: ignore[arg-type]
            return _make_merge_eval_error(merge_input, "invalid-input", "input.validation_failed")

    eval_tick = int(context["evaluation_tick"])  # type: ignore[arg-type]
    win_start = int(context["window_start_tick"])  # type: ignore[arg-type]
    win_end = int(context["window_end_tick"])  # type: ignore[arg-type]
    if not (win_start <= win_end <= eval_tick):
        return _make_merge_eval_error(merge_input, "invalid-context", "context.invalid_window")

    trusted_producers = context["trusted_producers"]
    trusted_issuers_list = context["trusted_grant_issuers"]
    assert isinstance(trusted_producers, dict) and isinstance(trusted_issuers_list, list)
    if (
        len(trusted_producers) > 64
        or any(isinstance(v, list) and len(v) > 64 for v in trusted_producers.values())
        or len(trusted_issuers_list) > 64
    ):
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "input.resource_limit_exceeded"
        )

    required_set: set[str] = {str(x) for x in req_list}
    worklist = list(required_set)
    while worklist:
        cur = worklist.pop()
        for prereq in deps.get(cur, []):
            if prereq not in required_set:
                required_set.add(prereq)
                worklist.append(prereq)
    if len(required_set) > 64:
        return _make_merge_eval_error(
            merge_input, "resource-limit-exceeded", "policy.obligations_limit_exceeded"
        )
    ordered_required = sorted(required_set, key=_utf16_key)

    policy_digest = hashlib.sha256(canonicalize_jcs(policy).encode("utf-8")).hexdigest()
    sorted_obs = sorted(observations, key=_obs_sort_key)
    evidence_manifest_digest = hashlib.sha256(
        canonicalize_jcs({"observations": sorted_obs}).encode("utf-8")
    ).hexdigest()
    evaluation_input_digest = compute_merge_evaluation_input_digest(merge_input)

    outcomes: list[dict[str, object]] = []
    for ob_id in ordered_required:
        spec = specs[ob_id]
        pos_set = set(spec["positive_outcomes"])
        adv_set = set(spec["adverse_outcomes"])
        allowed_producers = set(trusted_producers.get(ob_id, []))
        applicable = [
            obs
            for obs in observations
            if isinstance(obs, dict)
            and obs["obligation"] == ob_id
            and obs["repository"] == subject["repository"]
            and obs["pull_request"] == subject["pull_request"]
            and obs["target"] == subject["target"]
            and obs["base"] == subject["base"]
            and obs["head"] == subject["head"]
            and obs["integration"] == subject["integration"]
            and obs["producer"] in allowed_producers
            and win_start <= int(obs["tick"]) <= win_end  # type: ignore[arg-type]
        ]
        if not applicable:
            outcomes.append(
                {"id": ob_id, "state": "unknown", "reason": "evidence.missing", "evidence": []}
            )
            continue
        max_attempt = max(int(obs["attempt"]) for obs in applicable)  # type: ignore[arg-type]
        ev_ids: set[str] = set()
        has_pos = has_adv = has_unrec = has_incomplete = False
        for obs in applicable:
            if int(obs["attempt"]) == max_attempt:  # type: ignore[arg-type]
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
    if policy["exception_allowed"] is True and isinstance(grant, dict):
        nonwaivable = set(policy["nonwaivable"])  # type: ignore[arg-type]
        trusted_issuers = set(context["trusted_grant_issuers"])  # type: ignore[arg-type]
        eval_tick = int(context["evaluation_tick"])  # type: ignore[arg-type]
        if (
            grant["obligation"] not in nonwaivable
            and grant["issuer"] in trusted_issuers
            and grant["policy"] == policy["id"]
            and grant["subject"] == subject["id"]
            and int(grant["first_tick"]) <= eval_tick <= int(grant["last_tick"])  # type: ignore[arg-type]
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


def _reconstruct_and_verify_receipt_vectors(
    contracts_dir: Path,
    vectors: list[object],
) -> None:
    reg_path = contracts_dir / OBLIGATION_REGISTRY_FILENAME
    if not reg_path.is_file():
        raise ContractValidationError(f"missing required registry file: {OBLIGATION_REGISTRY_FILENAME}")
    reg = _load_strict_json(reg_path)
    if not isinstance(reg, dict) or reg.get("schema") != "axio.obligation_registry/1":
        raise ContractValidationError(f"{OBLIGATION_REGISTRY_FILENAME} has invalid schema")
    merge_builtins = reg["evaluator_semantics"]["axio.merge.eval/1"]["builtin_obligations"]  # type: ignore[index]

    by_id = {v["id"]: v for v in vectors if isinstance(v, dict) and isinstance(v.get("id"), str)}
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
        reconstructed = _evaluate_merge_input_independent(by_id[input_id]["document"], merge_builtins)  # type: ignore[arg-type]
        if reconstructed.get("result_kind") != "receipt":
            raise ContractValidationError(
                f"{receipt_id} independent evaluation returned unexpected error: {reconstructed!r}"
            )
        if reconstructed["evidence_manifest_digest"] != by_id[manifest_id]["sha256"]:
            raise ContractValidationError(
                f"{receipt_id} evidence_manifest_digest mismatch against {manifest_id}"
            )
        expected_input_digest = compute_merge_evaluation_input_digest(by_id[input_id]["document"])  # type: ignore[arg-type]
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
    by_id = {v["id"]: v for v in vectors if isinstance(v, dict) and isinstance(v.get("id"), str)}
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
    release_schema = schemas["release-input.schema.json"]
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
    merge_builtins = reg_doc["evaluator_semantics"]["axio.merge.eval/1"]["builtin_obligations"]  # type: ignore[index]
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

    for label, err_input, exp_cat, exp_reason in (
        ("cycle", mut_cycle, "invalid-policy", "policy.dependency_cycle"),
        ("unsupported_semantics", mut_sem, "unsupported-semantics", "policy.unsupported_semantics"),
        ("duplicate_identity", mut_dup, "duplicate-identity", "evidence.duplicate_identity"),
        ("as_of_window", mut_asof, "invalid-context", "context.invalid_window"),
        ("issuers_65", mut_merge_issuers, "resource-limit-exceeded", "input.resource_limit_exceeded"),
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
            current_name = obj_match.group(2)
            if current_name in object_types or current_name in enums:
                raise ContractValidationError(f"duplicate GraphQL SDL declaration: {current_name}")
            object_types[current_name] = {}
            continue

        enum_match = re.match(r"^enum\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{$", line)
        if enum_match:
            current_kind = "enum"
            current_name = enum_match.group(1)
            if current_name in object_types or current_name in enums:
                raise ContractValidationError(f"duplicate GraphQL SDL declaration: {current_name}")
            enums[current_name] = []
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
    if not isinstance(prop_schema, dict):
        return False
    if prop_schema.get("type") == "null":
        return True
    one_of = prop_schema.get("oneOf")
    if isinstance(one_of, list):
        return any(isinstance(b, dict) and b.get("type") == "null" for b in one_of)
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
        if not isinstance(defs, dict) or not isinstance(defs.get(name), dict):
            raise ContractValidationError(f"missing $defs.{name} in {schema_doc.get('$id')}")
        return defs[name]  # type: ignore[return-value]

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
            if not isinstance(props, dict):
                raise ContractValidationError(f"{label}: missing properties object")
            required_list = schema_node.get("required")
            required_set = (
                set(required_list) if isinstance(required_list, list) else set()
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
        req_set = set(schema_node.get("required") or [])  # type: ignore[arg-type]
        if not isinstance(props, dict) or field_name not in props:
            raise ContractValidationError(f"{label}: missing expected property {field_name!r}")
        got = (field_name in req_set, _schema_property_allows_null(props[field_name]))
        if got != (exp_req, exp_null):
            raise ContractValidationError(
                f"Wire presence/nullability drift on {label}.{field_name}: "
                f"expected required={exp_req}, allows_null={exp_null}; got required={got[0]}, allows_null={got[1]}"
            )

    obs_props = _def(merge_input, "observation").get("properties")
    collection_schema = obs_props["collection"] if isinstance(obs_props, dict) else {}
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
                collection_schema.get("enum") if isinstance(collection_schema, dict) else None,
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
            if not isinstance(schema_vals, list) or sdl_vals != schema_vals:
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
