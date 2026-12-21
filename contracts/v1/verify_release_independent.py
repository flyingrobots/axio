#!/usr/bin/env python3
"""Standalone Python 3 stdlib downstream verifier for Axio v1 release receipts and in-toto envelopes.

Verifies exact artifact bytes on disk against either:
  - a canonical Axio release receipt (`axio.release.receipt/1`), or
  - an in-toto Statement v1 envelope (`predicateType: https://axio.dev/release-receipt/v1`)

Requires zero Axio, Rust, or third-party dependencies.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

# Postponed annotations let the verifier run on Python 3.9, before union types.
if sys.version_info >= (3, 10):
    # Include the homogeneous lists produced by sorting a roster or a manifest.
    Json = (
        bool | None | int | float | str | list["Json"] | dict[str, "Json"]
        | list[str] | list[dict[str, "Json"]]
    )


MAX_INPUT_BYTES = 16_777_216
MAX_ARTIFACTS = 256
JCS_MIN_SAFE_INT = -9_007_199_254_740_991
JCS_MAX_SAFE_INT = 9_007_199_254_740_991

RELEASE_RECEIPT_SCHEMA = "axio.release.receipt/1"
RELEASE_PROFILE = "release/1"
RELEASE_EVALUATOR_SEMANTICS = "axio.release.eval/1"
RESULT_KIND_RECEIPT = "receipt"
IN_TOTO_STATEMENT_TYPE = "https://in-toto.io/Statement/v1"
IN_TOTO_RELEASE_PREDICATE_TYPE = "https://axio.dev/release-receipt/v1"

SHA256_RE = re.compile(r"\A[0-9a-f]{64}\Z")
RECEIPT_CYCLE_NAMES = frozenset(
    {"acceptance.axio.json", "release-receipt.json", "receipt.json"}
)


def _is_valid_sha256(val: Json) -> bool:
    return (
        isinstance(val, str)
        and len(val) == 64
        and "\n" not in val
        and SHA256_RE.fullmatch(val) is not None
    )


class ReleaseVerificationError(ValueError):
    """Raised when a release receipt or artifact fails independent verification."""


def _reject_duplicate_keys(pairs: list[tuple[str, Json]]) -> dict[str, Json]:
    mapping: dict[str, Json] = {}
    for key, value in pairs:
        if key in mapping:
            raise ReleaseVerificationError(f"duplicate JSON object key: {key!r}")
        mapping[key] = value
    return mapping


def _reject_non_finite_constant(token: str) -> object:
    raise ReleaseVerificationError(
        f"non-finite JSON numeric constant forbidden: {token!r}"
    )


def _reject_float_token(token: str) -> object:
    raise ReleaseVerificationError(
        f"floating-point number forbidden in v1 JSON: {token!r}"
    )


def _parse_safe_int_token(token: str) -> int:
    digits = token[1:] if token.startswith("-") else token
    if len(digits) > 20:
        raise ReleaseVerificationError("integer token outside IEEE-754 safe bounds")
    val = int(token)
    if val < JCS_MIN_SAFE_INT or val > JCS_MAX_SAFE_INT:
        raise ReleaseVerificationError(
            f"integer {val} outside IEEE-754 safe bounds"
        )
    return val


def _load_strict_json_with_bytes(path: Path) -> tuple[Json, bytes]:
    with path.open("rb") as handle:
        raw_bytes = handle.read(MAX_INPUT_BYTES + 1)
    if len(raw_bytes) > MAX_INPUT_BYTES:
        raise ReleaseVerificationError(
            f"{path.name} exceeds MAX_INPUT_BYTES (>{MAX_INPUT_BYTES} bytes)"
        )
    text = raw_bytes.decode("utf-8")
    parsed: Json = json.loads(
        text,
        object_pairs_hook=_reject_duplicate_keys,
        parse_constant=_reject_non_finite_constant,
        parse_float=_reject_float_token,
        parse_int=_parse_safe_int_token,
    )
    return parsed, raw_bytes


def _load_strict_json(path: Path) -> Json:
    parsed, _ = _load_strict_json_with_bytes(path)
    return parsed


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


def _require_key(key: object) -> str:
    if not isinstance(key, str):
        raise ReleaseVerificationError(f"object key must be str, got {type(key).__name__}")
    return key


def _nonempty_key(key: object) -> bool:
    return isinstance(key, str) and bool(key)


def canonicalize_jcs(value: Json) -> str:
    """Serialize a decoded JSON value into canonical RFC 8785 (JCS) text."""
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        if value < JCS_MIN_SAFE_INT or value > JCS_MAX_SAFE_INT:
            raise ReleaseVerificationError(
                f"integer {value} outside IEEE-754 safe bounds"
            )
        return str(value)
    if isinstance(value, float):
        raise ReleaseVerificationError(
            f"floating-point number forbidden in canonical JSON: {value!r}"
        )
    if isinstance(value, str):
        return _escape_jcs_string(value)
    if isinstance(value, list):
        return "[" + ",".join(canonicalize_jcs(item) for item in value) + "]"
    return _canonicalize_object(value)


def _canonicalize_object(value: Json) -> str:
    if not isinstance(value, dict):
        raise ReleaseVerificationError(f"unsupported JSON type: {type(value).__name__}")
    entries = [(_require_key(key), item) for key, item in value.items()]
    entries.sort(key=lambda pair: pair[0].encode("utf-16-be"))
    encoded_pairs = [
        f"{_escape_jcs_string(k)}:{canonicalize_jcs(v)}" for k, v in entries
    ]
    return "{" + ",".join(encoded_pairs) + "}"


def _sha256_jcs(value: Json) -> str:
    return hashlib.sha256(canonicalize_jcs(value).encode("utf-8")).hexdigest()


def _validate_artifact_name(name: object) -> str:
    if not isinstance(name, str) or not name:
        raise ReleaseVerificationError("artifact.name must be a non-empty string")
    if name.startswith("/") or "\\" in name or "\x00" in name:
        raise ReleaseVerificationError(
            f"artifact.name {name!r} must be a safe relative POSIX path"
        )
    segments = name.split("/")
    for seg in segments:
        if seg in ("", ".", ".."):
            raise ReleaseVerificationError(
                f"artifact.name {name!r} contains forbidden path segment"
            )
    basename = segments[-1].lower()
    if (
        basename in RECEIPT_CYCLE_NAMES
        or basename.endswith(".axio.json")
        or basename.endswith(".intoto.json")
        or basename.endswith(".intoto.jsonl")
        or "release-receipt" in basename
        or "release_receipt" in basename
    ):
        raise ReleaseVerificationError(
            f"artifact.name {name!r} references a receipt and would create a digest cycle"
        )
    return name


def _extract_receipt(doc: Json) -> tuple[dict[str, Json], str]:
    if not isinstance(doc, dict):
        raise ReleaseVerificationError("receipt document must be a JSON object")

    if doc.get("_type") == IN_TOTO_STATEMENT_TYPE:
        if set(doc.keys()) != {"_type", "subject", "predicateType", "predicate"}:
            raise ReleaseVerificationError(
                "in-toto Statement v1 must contain exact keys _type, subject, predicateType, predicate"
            )
        if doc.get("predicateType") != IN_TOTO_RELEASE_PREDICATE_TYPE:
            raise ReleaseVerificationError(
                f"unsupported in-toto predicateType: {doc.get('predicateType')!r}"
            )
        predicate = doc.get("predicate")
        if not isinstance(predicate, dict) or set(predicate.keys()) != {"receipt", "receipt_digest"}:
            raise ReleaseVerificationError(
                "in-toto predicate must be an object with exact keys receipt, receipt_digest"
            )
        receipt = predicate.get("receipt")
        receipt_digest_obj = predicate.get("receipt_digest")
        if (
            not isinstance(receipt, dict)
            or not isinstance(receipt_digest_obj, dict)
            or set(receipt_digest_obj.keys()) != {"sha256"}
        ):
            raise ReleaseVerificationError(
                "in-toto predicate must contain receipt and receipt_digest.sha256"
            )
        declared_digest = receipt_digest_obj.get("sha256")
        if not _is_valid_sha256(declared_digest):
            raise ReleaseVerificationError(
                "in-toto predicate.receipt_digest.sha256 is invalid"
            )
        computed_digest = _sha256_jcs(receipt)
        if computed_digest != declared_digest:
            raise ReleaseVerificationError(
                f"in-toto receipt_digest mismatch: expected {declared_digest}, got {computed_digest}"
            )

        subjects = doc.get("subject")
        receipt_artifacts = receipt.get("artifacts")
        if not isinstance(subjects, list) or not isinstance(receipt_artifacts, list):
            raise ReleaseVerificationError(
                "in-toto subject and receipt.artifacts must be lists"
            )
        expected_subjects = [
            {"name": art.get("name"), "digest": {"sha256": art.get("sha256")}}
            for art in receipt_artifacts
            if isinstance(art, dict)
        ]
        if subjects != expected_subjects:
            raise ReleaseVerificationError(
                "in-toto subject entries do not match receipt.artifacts"
            )
        return receipt, "in-toto-v1"

    return doc, "release-receipt-v1"


RECEIPT_REQUIRED_KEYS = frozenset(
    {
        "schema",
        "profile",
        "evaluator_semantics",
        "result_kind",
        "subject_id",
        "version",
        "target_registry",
        "source_commit",
        "artifacts",
        "artifact_manifest_digest",
        "policy_id",
        "policy_digest",
        "evidence_manifest_digest",
        "evaluation_input_digest",
        "ordinary_eligibility",
        "effective_eligibility",
        "obligations",
        "exception",
    }
)
OBLIGATION_REQUIRED_KEYS = frozenset({"id", "state", "reason", "evidence"})
OBLIGATION_STATES = frozenset({"met", "failed", "unknown", "na"})
ADVERSE_OBLIGATION_STATES = frozenset({"failed", "unknown"})
EXCEPTION_REQUIRED_KEYS = frozenset(
    {
        "grant_issuer",
        "obligation",
        "original_state",
        "reason",
        "remediation",
        "validity_interval",
    }
)


def _require_non_empty_str(obj: dict[str, Json], key: str) -> str:
    val = obj.get(key)
    if not isinstance(val, str) or not val:
        raise ReleaseVerificationError(f"receipt.{key} must be a non-empty string")
    return val


def _require_sha256_str(obj: dict[str, Json], key: str) -> str:
    val = obj.get(key)
    if not isinstance(val, str) or not _is_valid_sha256(val):
        raise ReleaseVerificationError(
            f"receipt.{key} must be 64 lowercase hex characters"
        )
    return val


def _validate_receipt_structure(receipt: dict[str, Json]) -> list[dict[str, Json]]:
    keys = set(receipt.keys())
    missing = sorted(RECEIPT_REQUIRED_KEYS - keys)
    if missing:
        raise ReleaseVerificationError(
            f"receipt missing required field(s): {', '.join(missing)}"
        )
    extra = sorted(keys - RECEIPT_REQUIRED_KEYS)
    if extra:
        raise ReleaseVerificationError(
            f"receipt contains unknown field(s): {', '.join(extra)}"
        )

    if receipt.get("schema") != RELEASE_RECEIPT_SCHEMA:
        raise ReleaseVerificationError(
            f"unsupported release receipt schema: {receipt.get('schema')!r}"
        )
    if receipt.get("profile") != RELEASE_PROFILE:
        raise ReleaseVerificationError(
            f"unsupported release receipt profile: {receipt.get('profile')!r}"
        )
    if receipt.get("evaluator_semantics") != RELEASE_EVALUATOR_SEMANTICS:
        raise ReleaseVerificationError(
            f"unsupported evaluator_semantics: {receipt.get('evaluator_semantics')!r}"
        )
    if receipt.get("result_kind") != RESULT_KIND_RECEIPT:
        raise ReleaseVerificationError(
            f"invalid result_kind: {receipt.get('result_kind')!r}"
        )

    for str_key in ("subject_id", "version", "target_registry", "source_commit", "policy_id"):
        _require_non_empty_str(receipt, str_key)
    for digest_key in (
        "policy_digest",
        "evidence_manifest_digest",
        "artifact_manifest_digest",
        "evaluation_input_digest",
    ):
        _require_sha256_str(receipt, digest_key)
    for bool_key in ("ordinary_eligibility", "effective_eligibility"):
        if not isinstance(receipt.get(bool_key), bool):
            raise ReleaseVerificationError(f"receipt.{bool_key} must be boolean")

    raw_obligations = receipt.get("obligations")
    if not isinstance(raw_obligations, list) or len(raw_obligations) > 64:
        raise ReleaseVerificationError("receipt.obligations must be a bounded list")
    for ob in raw_obligations:
        if not isinstance(ob, dict) or frozenset(ob.keys()) != OBLIGATION_REQUIRED_KEYS:
            raise ReleaseVerificationError("invalid obligation entry in receipt.obligations")
        _require_non_empty_str(ob, "id")
        _require_non_empty_str(ob, "reason")
        if ob.get("state") not in OBLIGATION_STATES:
            raise ReleaseVerificationError(f"invalid obligation state: {ob.get('state')!r}")
        ev = ob.get("evidence")
        if not isinstance(ev, list) or not all(isinstance(x, str) and x for x in ev):
            raise ReleaseVerificationError("obligation.evidence must be a list of non-empty strings")

    exc = receipt.get("exception")
    if exc is not None:
        if not isinstance(exc, dict) or frozenset(exc.keys()) != EXCEPTION_REQUIRED_KEYS:
            raise ReleaseVerificationError("invalid receipt.exception object")
        for ek in ("grant_issuer", "obligation", "reason", "remediation"):
            _require_non_empty_str(exc, ek)
        orig_state = exc.get("original_state")
        if orig_state not in ADVERSE_OBLIGATION_STATES:
            raise ReleaseVerificationError(
                f"invalid receipt.exception.original_state: {orig_state!r} (must be failed or unknown)"
            )
        target_ob = exc.get("obligation")
        matching_ob = next(
            (ob for ob in raw_obligations if isinstance(ob, dict) and ob.get("id") == target_ob),
            None,
        )
        if matching_ob is None:
            raise ReleaseVerificationError(
                f"receipt.exception targets obligation {target_ob!r} not present in receipt.obligations"
            )
        if matching_ob.get("state") != orig_state:
            raise ReleaseVerificationError(
                f"receipt.exception.original_state ({orig_state!r}) does not match preserved "
                f"obligation {target_ob!r} state ({matching_ob.get('state')!r})"
            )
        interval = exc.get("validity_interval")
        if (
            not isinstance(interval, dict)
            or set(interval.keys()) != {"first_tick", "last_tick"}
            or not isinstance(interval.get("first_tick"), int)
            or isinstance(interval.get("first_tick"), bool)
            or not isinstance(interval.get("last_tick"), int)
            or isinstance(interval.get("last_tick"), bool)
        ):
            raise ReleaseVerificationError("invalid receipt.exception.validity_interval")

    raw_artifacts = receipt.get("artifacts")
    if not isinstance(raw_artifacts, list) or not raw_artifacts:
        raise ReleaseVerificationError("receipt.artifacts must be a non-empty list")
    if len(raw_artifacts) > MAX_ARTIFACTS:
        raise ReleaseVerificationError(
            f"receipt.artifacts length {len(raw_artifacts)} exceeds MAX_ARTIFACTS ({MAX_ARTIFACTS})"
        )

    validated: list[dict[str, Json]] = []
    seen_names: set[str] = set()
    for entry in raw_artifacts:
        if not isinstance(entry, dict) or set(entry.keys()) != {"name", "sha256", "size_bytes"}:
            raise ReleaseVerificationError("artifact entry must have exact keys name, sha256, size_bytes")
        name = _validate_artifact_name(entry.get("name"))
        if name in seen_names:
            raise ReleaseVerificationError(f"duplicate artifact filename: {name!r}")
        seen_names.add(name)
        sha = entry.get("sha256")
        if not _is_valid_sha256(sha):
            raise ReleaseVerificationError(f"invalid sha256 digest for {name!r}")
        size_bytes = entry.get("size_bytes")
        if (
            not isinstance(size_bytes, int)
            or isinstance(size_bytes, bool)
            or size_bytes < 0
            or size_bytes > JCS_MAX_SAFE_INT
        ):
            raise ReleaseVerificationError(f"invalid size_bytes for {name!r}")
        validated.append({"name": name, "sha256": sha, "size_bytes": size_bytes})

    sorted_artifacts = sorted(validated, key=lambda a: str(a["name"]).encode("utf-16-be"))
    expected_manifest_digest = _sha256_jcs(sorted_artifacts)
    declared_manifest_digest = receipt.get("artifact_manifest_digest")
    if declared_manifest_digest != expected_manifest_digest:
        raise ReleaseVerificationError(
            f"artifact_manifest_digest mismatch: declared {declared_manifest_digest!r}, "
            f"computed {expected_manifest_digest!r}"
        )

    return sorted_artifacts


def _utf16_key(text: str) -> bytes:
    return text.encode("utf-16-be")


def _sort_number(value: Json) -> int:
    # The digest helper can also be called directly on a decoded document.
    # Preserve int conversion for numeric strings before structural validation.
    if isinstance(value, (int, float, str)):
        return int(value)
    raise TypeError(f"invalid numeric observation field: {type(value).__name__}")


def _release_obs_sort_key(obs: dict[str, Json]) -> tuple[object, ...]:
    att_uri = obs.get("attestation_uri")
    pred_type = obs.get("predicate_type")
    att_rank = (0, b"") if att_uri is None else (1, _utf16_key(str(att_uri)))
    pred_rank = (0, b"") if pred_type is None else (1, _utf16_key(str(pred_type)))
    return (
        _utf16_key(str(obs["identity"])),
        _utf16_key(str(obs["obligation"])),
        _utf16_key(str(obs["producer"])),
        _sort_number(obs["attempt"]),
        _sort_number(obs["tick"]),
        _utf16_key(str(obs["subject_id"])),
        _utf16_key(str(obs["repository"])),
        _utf16_key(str(obs["version"])),
        _utf16_key(str(obs["source_commit"])),
        _utf16_key(str(obs["target_registry"])),
        _utf16_key(str(obs["artifact_manifest_digest"])),
        _utf16_key(str(obs["collection"])),
        _utf16_key(str(obs["outcome"])),
        att_rank,
        pred_rank,
    )


RELEASE_INPUT_REQUIRED_KEYS = frozenset(
    {"schema", "subject", "context", "policy", "observations", "grant"}
)
RELEASE_SUBJECT_REQUIRED_KEYS = frozenset(
    {"id", "repository", "version", "source_commit", "target_registry", "artifacts"}
)
RELEASE_CONTEXT_REQUIRED_KEYS = frozenset(
    {
        "evaluation_tick",
        "window_start_tick",
        "window_end_tick",
        "trusted_producers",
        "trusted_grant_issuers",
    }
)
RELEASE_POLICY_REQUIRED_KEYS = frozenset(
    {"id", "semantics", "required", "dependencies", "exception_allowed", "nonwaivable"}
)
RELEASE_POLICY_ALLOWED_KEYS = RELEASE_POLICY_REQUIRED_KEYS | frozenset({"obligation_specs"})
RELEASE_OBS_REQUIRED_KEYS = frozenset(
    {
        "identity",
        "obligation",
        "producer",
        "subject_id",
        "repository",
        "version",
        "source_commit",
        "target_registry",
        "artifact_manifest_digest",
        "attempt",
        "tick",
        "collection",
        "outcome",
    }
)
RELEASE_OBS_ALLOWED_KEYS = RELEASE_OBS_REQUIRED_KEYS | frozenset(
    {"attestation_uri", "predicate_type"}
)
GRANT_REQUIRED_KEYS = frozenset(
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


def _require_safe_int_field(obj: dict[str, Json], key: str, label: str) -> int:
    val = obj.get(key)
    if (
        not isinstance(val, int)
        or isinstance(val, bool)
        or val < JCS_MIN_SAFE_INT
        or val > JCS_MAX_SAFE_INT
    ):
        raise ReleaseVerificationError(f"{label}.{key} must be an IEEE-754 safe integer")
    return val


def _require_field_non_empty_str(obj: dict[str, Json], key: str, label: str) -> str:
    val = obj.get(key)
    if not isinstance(val, str) or not val:
        raise ReleaseVerificationError(f"{label}.{key} must be a non-empty string")
    return val


def _require_unique_str_list(val: Json, label: str, max_len: int = 64) -> list[str]:
    if not isinstance(val, list):
        raise ReleaseVerificationError(f"{label} must be a list")
    if len(val) > max_len:
        raise ReleaseVerificationError(f"{label} exceeds maximum length {max_len}")
    out: list[str] = []
    seen: set[str] = set()
    for item in val:
        if not isinstance(item, str) or not item:
            raise ReleaseVerificationError(f"{label} entries must be non-empty strings")
        if item in seen:
            raise ReleaseVerificationError(f"{label} contains duplicate entry {item!r}")
        seen.add(item)
        out.append(item)
    return out


def _validate_release_bundle_structure(bundle: dict[str, Json]) -> None:
    if frozenset(bundle.keys()) != RELEASE_INPUT_REQUIRED_KEYS:
        raise ReleaseVerificationError(
            "release input bundle must contain exact keys schema, subject, context, policy, observations, grant"
        )
    if bundle.get("schema") != "axio.release.input/1":
        raise ReleaseVerificationError(
            f"unsupported release input schema: {bundle.get('schema')!r}"
        )

    subject = bundle.get("subject")
    if not isinstance(subject, dict) or frozenset(subject.keys()) != RELEASE_SUBJECT_REQUIRED_KEYS:
        raise ReleaseVerificationError("release input subject has invalid keys")
    for sk in ("id", "repository", "version", "source_commit", "target_registry"):
        _require_field_non_empty_str(subject, sk, "subject")

    raw_artifacts = subject.get("artifacts")
    if not isinstance(raw_artifacts, list) or not raw_artifacts or len(raw_artifacts) > MAX_ARTIFACTS:
        raise ReleaseVerificationError("subject.artifacts must be a non-empty bounded list")
    seen_art_names: set[str] = set()
    for idx, art in enumerate(raw_artifacts):
        if not isinstance(art, dict) or set(art.keys()) != {"name", "sha256", "size_bytes"}:
            raise ReleaseVerificationError(f"subject.artifacts[{idx}] must be a valid artifact object")
        name = _validate_artifact_name(art.get("name"))
        if name in seen_art_names:
            raise ReleaseVerificationError(f"duplicate subject.artifacts name: {name!r}")
        seen_art_names.add(name)
        if not _is_valid_sha256(art.get("sha256")):
            raise ReleaseVerificationError(f"subject.artifacts[{idx}].sha256 is invalid")
        sz = _require_safe_int_field(art, "size_bytes", f"subject.artifacts[{idx}]")
        if sz < 0:
            raise ReleaseVerificationError("subject.artifacts.size_bytes must be >= 0")

    context = bundle.get("context")
    if not isinstance(context, dict) or frozenset(context.keys()) != RELEASE_CONTEXT_REQUIRED_KEYS:
        raise ReleaseVerificationError("release input context has invalid keys")
    eval_tick = _require_safe_int_field(context, "evaluation_tick", "context")
    win_start = _require_safe_int_field(context, "window_start_tick", "context")
    win_end = _require_safe_int_field(context, "window_end_tick", "context")
    if not (win_start <= win_end <= eval_tick):
        raise ReleaseVerificationError(
            "release input context violates as-of ordering window_start_tick <= window_end_tick <= evaluation_tick"
        )
    raw_producers = context.get("trusted_producers")
    if not isinstance(raw_producers, dict) or len(raw_producers) > 64:
        raise ReleaseVerificationError("context.trusted_producers must be a bounded object")
    for ob_key, prod_list in raw_producers.items():
        if not _nonempty_key(ob_key):
            raise ReleaseVerificationError("context.trusted_producers keys must be non-empty")
        _require_unique_str_list(prod_list, f"context.trusted_producers[{ob_key!r}]", 64)
    _require_unique_str_list(context.get("trusted_grant_issuers"), "context.trusted_grant_issuers", 64)

    policy = bundle.get("policy")
    if not isinstance(policy, dict):
        raise ReleaseVerificationError("release input policy must be an object")
    pol_keys = set(policy.keys())
    if not RELEASE_POLICY_REQUIRED_KEYS.issubset(pol_keys) or not pol_keys.issubset(
        RELEASE_POLICY_ALLOWED_KEYS
    ):
        raise ReleaseVerificationError("release input policy has invalid keys")
    _require_field_non_empty_str(policy, "id", "policy")
    _require_field_non_empty_str(policy, "semantics", "policy")
    if not isinstance(policy.get("exception_allowed"), bool):
        raise ReleaseVerificationError("policy.exception_allowed must be boolean")
    _require_unique_str_list(policy.get("required"), "policy.required", 64)
    _require_unique_str_list(policy.get("nonwaivable"), "policy.nonwaivable", 64)
    deps = policy.get("dependencies")
    if not isinstance(deps, dict) or len(deps) > 64:
        raise ReleaseVerificationError("policy.dependencies must be a bounded object")
    for dk, dv in deps.items():
        if not _nonempty_key(dk):
            raise ReleaseVerificationError("policy.dependencies keys must be non-empty")
        _require_unique_str_list(dv, f"policy.dependencies[{dk!r}]", 64)

    if "obligation_specs" in policy and policy["obligation_specs"] is not None:
        ob_specs = policy["obligation_specs"]
        if not isinstance(ob_specs, dict) or len(ob_specs) > 64:
            raise ReleaseVerificationError("policy.obligation_specs must be a bounded object")
        for sk, sv in ob_specs.items():
            if (
                not _nonempty_key(sk)
                or not isinstance(sv, dict)
                or set(sv.keys()) != {"positive_outcomes", "adverse_outcomes"}
            ):
                raise ReleaseVerificationError("invalid policy.obligation_specs entry")
            pos_list = _require_unique_str_list(sv.get("positive_outcomes"), f"obligation_specs[{sk!r}].positive_outcomes", 64)
            adv_list = _require_unique_str_list(sv.get("adverse_outcomes"), f"obligation_specs[{sk!r}].adverse_outcomes", 64)
            if not pos_list or (set(pos_list) & set(adv_list)):
                raise ReleaseVerificationError(f"invalid outcomes in obligation_specs[{sk!r}]")
    elif "obligation_specs" in policy and policy["obligation_specs"] is None:
        raise ReleaseVerificationError("policy.obligation_specs cannot be explicit null")

    observations = bundle.get("observations")
    if not isinstance(observations, list) or len(observations) > 4096:
        raise ReleaseVerificationError("observations must be a list of at most 4096 entries")
    seen_obs: dict[str, str] = {}
    for idx, obs in enumerate(observations):
        if not isinstance(obs, dict):
            raise ReleaseVerificationError(f"observations[{idx}] must be an object")
        obs_keys = set(obs.keys())
        if not RELEASE_OBS_REQUIRED_KEYS.issubset(obs_keys) or not obs_keys.issubset(
            RELEASE_OBS_ALLOWED_KEYS
        ):
            raise ReleaseVerificationError(f"observations[{idx}] has invalid keys")
        for ok in (
            "identity",
            "obligation",
            "producer",
            "subject_id",
            "repository",
            "version",
            "source_commit",
            "target_registry",
            "outcome",
        ):
            _require_field_non_empty_str(obs, ok, f"observations[{idx}]")
        if not _is_valid_sha256(obs.get("artifact_manifest_digest")):
            raise ReleaseVerificationError(
                f"observations[{idx}].artifact_manifest_digest must be 64 lowercase hex characters"
            )
        if obs.get("collection") not in ("complete", "incomplete"):
            raise ReleaseVerificationError(f"observations[{idx}].collection is invalid")
        att = _require_safe_int_field(obs, "attempt", f"observations[{idx}]")
        if att < 0:
            raise ReleaseVerificationError(f"observations[{idx}].attempt must be >= 0")
        _require_safe_int_field(obs, "tick", f"observations[{idx}]")
        for opt_k in ("attestation_uri", "predicate_type"):
            if opt_k in obs:
                if not isinstance(obs[opt_k], str) or not obs[opt_k]:
                    raise ReleaseVerificationError(
                        f"observations[{idx}].{opt_k} must be a non-empty string when present"
                    )
        obs_id = str(obs["identity"])
        obs_canon = canonicalize_jcs(obs)
        if obs_id in seen_obs and seen_obs[obs_id] != obs_canon:
            raise ReleaseVerificationError(
                f"duplicate conflicting observation identity: {obs_id!r}"
            )
        seen_obs[obs_id] = obs_canon

    grant = bundle["grant"]
    if grant is not None:
        if not isinstance(grant, dict) or frozenset(grant.keys()) != GRANT_REQUIRED_KEYS:
            raise ReleaseVerificationError("release input grant has invalid keys")
        for gk in ("issuer", "policy", "subject", "obligation", "reason", "remediation"):
            _require_field_non_empty_str(grant, gk, "grant")
        _require_safe_int_field(grant, "first_tick", "grant")
        _require_safe_int_field(grant, "last_tick", "grant")


def compute_release_evaluation_input_digest(bundle: dict[str, Json]) -> str:
    """Compute the normative domain-separated SHA-256 hex digest of a ReleaseInput bundle."""
    _validate_release_bundle_structure(bundle)
    subject = bundle["subject"]
    context = bundle["context"]
    policy = bundle["policy"]
    observations = bundle["observations"]
    grant = bundle["grant"]
    if (
        not isinstance(subject, dict)
        or not isinstance(context, dict)
        or not isinstance(policy, dict)
        or not isinstance(observations, list)
    ):
        raise ReleaseVerificationError("release input bundle has invalid structure")

    raw_producers = context["trusted_producers"]
    raw_issuers = context["trusted_grant_issuers"]
    raw_artifacts = subject["artifacts"]
    if (
        not isinstance(raw_producers, dict)
        or not isinstance(raw_issuers, list)
        or not isinstance(raw_artifacts, list)
    ):
        raise ReleaseVerificationError("release input bundle has invalid collections")

    sorted_artifacts = sorted(
        (a for a in raw_artifacts if isinstance(a, dict)),
        key=lambda a: _utf16_key(str(a["name"])),
    )
    sorted_obs = sorted(
        (o for o in observations if isinstance(o, dict)),
        key=_release_obs_sort_key,
    )
    preimage: dict[str, Json] = {
        "domain": "axio.release.evaluation_input/1",
        "schema": bundle["schema"],
        "subject": {
            "id": subject["id"],
            "repository": subject["repository"],
            "version": subject["version"],
            "source_commit": subject["source_commit"],
            "target_registry": subject["target_registry"],
            "artifacts": sorted_artifacts,
        },
        "context": {
            "evaluation_tick": context["evaluation_tick"],
            "window_start_tick": context["window_start_tick"],
            "window_end_tick": context["window_end_tick"],
            "trusted_producers": {
                str(k): sorted((str(item) for item in v), key=_utf16_key)
                for k, v in raw_producers.items()
                if isinstance(v, list)
            },
            "trusted_grant_issuers": sorted(
                (str(item) for item in raw_issuers), key=_utf16_key
            ),
        },
        "policy": policy,
        "observations": sorted_obs,
        "grant": grant,
    }
    return _sha256_jcs(preimage)


def _load_release_builtin_specs() -> dict[str, Json]:
    reg_path = Path(__file__).resolve().parent / "obligation-registry.json"
    if not reg_path.is_file():
        raise ReleaseVerificationError("missing contracts/v1/obligation-registry.json")
    reg_doc = _load_strict_json(reg_path)
    if not isinstance(reg_doc, dict) or reg_doc.get("schema") != "axio.obligation_registry/1":
        raise ReleaseVerificationError("obligation-registry.json has invalid schema")
    sem_map = reg_doc.get("evaluator_semantics")
    if not isinstance(sem_map, dict):
        raise ReleaseVerificationError("obligation-registry.json missing evaluator_semantics")
    rel_sem = sem_map.get(RELEASE_EVALUATOR_SEMANTICS)
    if not isinstance(rel_sem, dict) or not isinstance(builtins := rel_sem.get("builtin_obligations"), dict):
        raise ReleaseVerificationError(
            f"obligation-registry.json missing {RELEASE_EVALUATOR_SEMANTICS}"
        )
    return builtins


def _check_release_dependency_graph(deps: dict[str, Json]) -> dict[str, list[str]]:
    nodes: set[str] = set()
    adj: dict[str, list[str]] = {}
    for k, targets in deps.items():
        if not isinstance(targets, list):
            raise ReleaseVerificationError("policy.dependencies target must be a list")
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
            raise ReleaseVerificationError("policy.dependencies contains a cycle")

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
            raise ReleaseVerificationError("policy.dependencies exceeds maximum depth 32")
    return adj


def _roster(values: Json) -> set[Json]:
    if not isinstance(values, list):
        raise ReleaseVerificationError("expected a list of outcomes or producers")
    return set(values)


def _evaluate_release_input_independent(bundle: dict[str, Json]) -> dict[str, Json]:
    """Deterministically replay axio.release.eval/1 in pure Python 3 stdlib."""
    _validate_release_bundle_structure(bundle)
    subject = bundle["subject"]
    context = bundle["context"]
    policy = bundle["policy"]
    observations = bundle["observations"]
    grant = bundle["grant"]
    if (
        not isinstance(subject, dict)
        or not isinstance(context, dict)
        or not isinstance(policy, dict)
        or not isinstance(observations, list)
    ):
        raise ReleaseVerificationError("invalid release input structure")

    if policy.get("semantics") not in (RELEASE_EVALUATOR_SEMANTICS, "baseline"):
        raise ReleaseVerificationError(
            f"unsupported release policy semantics: {policy.get('semantics')!r}"
        )

    specs = dict(_load_release_builtin_specs())
    declared_specs = policy.get("obligation_specs")
    if isinstance(declared_specs, dict):
        for k, v in declared_specs.items():
            specs[str(k)] = v

    req_list = policy["required"]
    deps = policy["dependencies"]
    nonwaivable_list = policy["nonwaivable"]
    if (
        not isinstance(req_list, list)
        or not isinstance(deps, dict)
        or not isinstance(nonwaivable_list, list)
    ):
        raise ReleaseVerificationError("invalid release policy obligation collections")

    for req_ob in req_list:
        if str(req_ob) not in specs:
            raise ReleaseVerificationError(f"unsupported required obligation: {req_ob!r}")
    for dep_from, dep_targets in deps.items():
        if str(dep_from) not in specs or not isinstance(dep_targets, list):
            raise ReleaseVerificationError(f"unknown dependency source: {dep_from!r}")
        for dep_to in dep_targets:
            if str(dep_to) not in specs:
                raise ReleaseVerificationError(f"unknown dependency target: {dep_to!r}")
    for nw_ob in nonwaivable_list:
        if str(nw_ob) not in specs:
            raise ReleaseVerificationError(f"unknown nonwaivable obligation: {nw_ob!r}")

    dependencies = _check_release_dependency_graph(deps)

    required_set: set[str] = {str(x) for x in req_list}
    worklist = list(required_set)
    while worklist:
        cur = worklist.pop()
        for prereq in dependencies.get(cur, []):
            if prereq not in required_set:
                required_set.add(prereq)
                worklist.append(prereq)
    if len(required_set) > 64:
        raise ReleaseVerificationError("transitive required obligations exceed MAX_OBLIGATIONS (64)")
    ordered_required = sorted(required_set, key=_utf16_key)

    raw_artifacts = subject["artifacts"]
    if not isinstance(raw_artifacts, list):
        raise ReleaseVerificationError("subject.artifacts must be a list")
    sorted_artifacts = sorted(
        (
            {"name": a["name"], "sha256": a["sha256"], "size_bytes": a["size_bytes"]}
            for a in raw_artifacts
            if isinstance(a, dict)
        ),
        key=lambda a: _utf16_key(str(a["name"])),
    )
    artifact_manifest_digest = _sha256_jcs(sorted_artifacts)
    policy_digest = _sha256_jcs(policy)
    sorted_obs = sorted((o for o in observations if isinstance(o, dict)), key=_release_obs_sort_key)
    evidence_manifest_digest = _sha256_jcs({"observations": sorted_obs})
    evaluation_input_digest = compute_release_evaluation_input_digest(bundle)

    trusted_producers = context["trusted_producers"]
    trusted_issuers_list = context["trusted_grant_issuers"]
    if not isinstance(trusted_producers, dict) or not isinstance(trusted_issuers_list, list):
        raise ReleaseVerificationError("invalid context trust rosters")
    win_start = _require_safe_int_field(context, "window_start_tick", "context")
    win_end = _require_safe_int_field(context, "window_end_tick", "context")
    eval_tick = _require_safe_int_field(context, "evaluation_tick", "context")

    outcomes: list[dict[str, Json]] = []
    for ob_id in ordered_required:
        spec = specs[ob_id]
        if not isinstance(spec, dict):
            raise ReleaseVerificationError(f"invalid obligation spec: {ob_id!r}")
        pos_set = _roster(spec["positive_outcomes"])
        adv_set = _roster(spec["adverse_outcomes"])
        allowed_producers = _roster(trusted_producers.get(ob_id, []))
        applicable = [
            obs
            for obs in observations
            if isinstance(obs, dict)
            and obs["obligation"] == ob_id
            and obs["subject_id"] == subject["id"]
            and obs["repository"] == subject["repository"]
            and obs["version"] == subject["version"]
            and obs["source_commit"] == subject["source_commit"]
            and obs["target_registry"] == subject["target_registry"]
            and obs["artifact_manifest_digest"] == artifact_manifest_digest
            and obs["producer"] in allowed_producers
            and win_start <= _require_safe_int_field(obs, "tick", "obs") <= win_end
        ]
        if not applicable:
            outcomes.append(
                {"id": ob_id, "state": "unknown", "reason": "evidence.missing", "evidence": []}
            )
            continue
        max_attempt = max(_require_safe_int_field(obs, "attempt", "obs") for obs in applicable)
        ev_ids: set[str] = set()
        has_pos = has_adv = has_unrec = has_incomplete = False
        for obs in applicable:
            if _require_safe_int_field(obs, "attempt", "obs") == max_attempt:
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
    applied_exc: dict[str, Json] | None = None
    if policy["exception_allowed"] is True and isinstance(grant, dict):
        nonwaivable = set(nonwaivable_list)
        trusted_issuers = set(trusted_issuers_list)
        if (
            grant["obligation"] not in nonwaivable
            and grant["issuer"] in trusted_issuers
            and grant["policy"] == policy["id"]
            and grant["subject"] == subject["id"]
            and _require_safe_int_field(grant, "first_tick", "grant")
            <= eval_tick
            <= _require_safe_int_field(grant, "last_tick", "grant")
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
        "schema": RELEASE_RECEIPT_SCHEMA,
        "profile": RELEASE_PROFILE,
        "evaluator_semantics": RELEASE_EVALUATOR_SEMANTICS,
        "result_kind": RESULT_KIND_RECEIPT,
        "subject_id": subject["id"],
        "version": subject["version"],
        "target_registry": subject["target_registry"],
        "source_commit": subject["source_commit"],
        "artifacts": sorted_artifacts,
        "artifact_manifest_digest": artifact_manifest_digest,
        "policy_id": policy["id"],
        "policy_digest": policy_digest,
        "evidence_manifest_digest": evidence_manifest_digest,
        "evaluation_input_digest": evaluation_input_digest,
        "ordinary_eligibility": ordinary,
        "effective_eligibility": effective,
        "obligations": outcomes,
        "exception": applied_exc,
    }


def _verify_bundle_commitment(
    receipt: dict[str, Json],
    bundle_path: Path,
    envelope_kind: str = "release-receipt-v1",
    raw_receipt_bytes: bytes | None = None,
) -> None:
    bundle = _load_strict_json(bundle_path)
    if not isinstance(bundle, dict):
        raise ReleaseVerificationError("release input bundle must decode to a JSON object")
    expected_receipt = _evaluate_release_input_independent(bundle)
    expected_jcs = canonicalize_jcs(expected_receipt)
    if canonicalize_jcs(receipt) != expected_jcs:
        raise ReleaseVerificationError(
            "release receipt does not reproduce byte-for-byte from supplied --bundle under axio.release.eval/1"
        )
    if (
        envelope_kind == "release-receipt-v1"
        and raw_receipt_bytes is not None
        and raw_receipt_bytes != expected_jcs.encode("utf-8")
    ):
        raise ReleaseVerificationError(
            "standalone release receipt file is not encoded in canonical RFC 8785 JCS bytes"
        )


def _hash_file_exact(path: Path) -> tuple[str, int]:
    digest = hashlib.sha256()
    total = 0
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(65_536)
            if not chunk:
                break
            digest.update(chunk)
            total += len(chunk)
    return digest.hexdigest(), total


def verify_release(
    receipt_path: Path,
    artifacts_dir: Path,
    allow_ineligible: bool = False,
    bundle_path: Path | None = None,
) -> dict[str, Json]:
    """Verify a release receipt (or in-toto Statement v1) against artifact files on disk."""
    if not artifacts_dir.is_dir():
        raise ReleaseVerificationError(
            f"artifacts directory does not exist: {artifacts_dir}"
        )

    doc, raw_receipt_bytes = _load_strict_json_with_bytes(receipt_path)
    receipt, envelope_kind = _extract_receipt(doc)
    artifacts = _validate_receipt_structure(receipt)
    if bundle_path is not None:
        _verify_bundle_commitment(
            receipt,
            bundle_path,
            envelope_kind=envelope_kind,
            raw_receipt_bytes=raw_receipt_bytes,
        )

    effective_eligibility = receipt.get("effective_eligibility")
    if not isinstance(effective_eligibility, bool):
        raise ReleaseVerificationError("receipt.effective_eligibility must be boolean")
    if not effective_eligibility and not allow_ineligible:
        raise ReleaseVerificationError(
            "release receipt is not eligible (effective_eligibility=false)"
        )

    root_resolved = artifacts_dir.resolve()
    declared_names = {str(art["name"]) for art in artifacts}

    def _walk_regular_files(directory: Path) -> set[str]:
        found: set[str] = set()
        for entry in sorted(directory.iterdir()):
            if entry.is_symlink():
                raise ReleaseVerificationError(
                    f"symlink forbidden inside artifacts directory: {entry.relative_to(artifacts_dir).as_posix()!r}"
                )
            if entry.is_dir():
                found.update(_walk_regular_files(entry))
            elif entry.is_file():
                found.add(entry.relative_to(artifacts_dir).as_posix())
            else:
                raise ReleaseVerificationError(
                    f"non-regular entry forbidden inside artifacts directory: {entry.relative_to(artifacts_dir).as_posix()!r}"
                )
        return found

    discovered_files = _walk_regular_files(artifacts_dir)
    undeclared_extra = sorted(discovered_files - declared_names)
    if undeclared_extra:
        raise ReleaseVerificationError(
            f"undeclared extra artifact file(s) in artifacts directory: {', '.join(undeclared_extra)}"
        )

    verified_artifacts: list[str] = []
    for art in artifacts:
        name = str(art["name"])
        expected_sha = str(art["sha256"])
        expected_size = _require_safe_int_field(art, "size_bytes", "art")

        candidate = artifacts_dir / name
        if not candidate.is_file():
            raise ReleaseVerificationError(f"missing artifact file: {name}")
        resolved = candidate.resolve()
        if not resolved.is_relative_to(root_resolved):
            raise ReleaseVerificationError(
                f"artifact {name!r} resolves outside artifacts directory"
            )

        actual_sha, actual_size = _hash_file_exact(resolved)
        if actual_sha != expected_sha:
            raise ReleaseVerificationError(
                f"artifact {name!r} sha256 mismatch: expected {expected_sha}, got {actual_sha}"
            )
        if actual_size != expected_size:
            raise ReleaseVerificationError(
                f"artifact {name!r} size mismatch: expected {expected_size}, got {actual_size}"
            )
        verified_artifacts.append(name)

    return {
        "verified": True,
        "envelope_kind": envelope_kind,
        "subject_id": receipt.get("subject_id"),
        "version": receipt.get("version"),
        "target_registry": receipt.get("target_registry"),
        "effective_eligibility": effective_eligibility,
        "receipt_sha256": _sha256_jcs(receipt),
        "verified_artifacts": verified_artifacts,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Independently verify exact artifact bytes against an Axio v1 release receipt or in-toto Statement v1."
    )
    parser.add_argument(
        "--receipt",
        required=True,
        type=Path,
        help="Path to release-receipt.json or in-toto Statement v1 JSON",
    )
    parser.add_argument(
        "--artifacts-dir",
        required=True,
        type=Path,
        help="Directory containing the release artifact files",
    )
    parser.add_argument(
        "--bundle",
        required=False,
        type=Path,
        default=None,
        help="Optional release-input.json bundle to verify evaluation_input_digest, policy_digest, and evidence_manifest_digest",
    )
    parser.add_argument(
        "--allow-ineligible",
        action="store_true",
        help="Verify exact bytes even when effective_eligibility is false",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        dest="emit_json",
        help="Emit machine-readable canonical JSON output",
    )
    args = parser.parse_args(argv)

    try:
        result = verify_release(
            args.receipt,
            args.artifacts_dir,
            allow_ineligible=args.allow_ineligible,
            bundle_path=args.bundle,
        )
    except (
        ReleaseVerificationError,
        OSError,
        UnicodeDecodeError,
        json.JSONDecodeError,
        ValueError,
        RecursionError,
    ) as err:
        if args.emit_json:
            print(
                json.dumps({"verified": False, "error": str(err)}, sort_keys=True),
                file=sys.stderr,
            )
        else:
            print(f"axio release independent verification FAILED: {err}", file=sys.stderr)
        return 1

    if args.emit_json:
        print(canonicalize_jcs(result))
    else:
        verified = result["verified_artifacts"]
        if not isinstance(verified, list):
            raise ReleaseVerificationError("invalid verified artifact list")
        print(
            f"axio release independent verification PASSED ({result['envelope_kind']}): "
            f"{len(verified)} artifact(s) verified for "
            f"{result['subject_id']} ({result['version']})"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
