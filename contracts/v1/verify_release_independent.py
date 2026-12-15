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


def _is_valid_sha256(val: object) -> bool:
    return (
        isinstance(val, str)
        and len(val) == 64
        and "\n" not in val
        and SHA256_RE.fullmatch(val) is not None
    )


class ReleaseVerificationError(ValueError):
    """Raised when a release receipt or artifact fails independent verification."""


def _reject_duplicate_keys(pairs: list[tuple[str, object]]) -> dict[str, object]:
    mapping: dict[str, object] = {}
    for key, value in pairs:
        if key in mapping:
            raise ReleaseVerificationError(f"duplicate JSON object key: {key!r}")
        mapping[key] = value
    return mapping


def _reject_non_finite_constant(token: str) -> object:
    raise ReleaseVerificationError(
        f"non-finite JSON numeric constant forbidden: {token!r}"
    )


def _load_strict_json(path: Path) -> object:
    with path.open("rb") as handle:
        raw_bytes = handle.read(MAX_INPUT_BYTES + 1)
    if len(raw_bytes) > MAX_INPUT_BYTES:
        raise ReleaseVerificationError(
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
    if isinstance(value, dict):
        entries: list[tuple[str, object]] = []
        for raw_key, item_val in value.items():
            if not isinstance(raw_key, str):
                raise ReleaseVerificationError(
                    f"object key must be str, got {type(raw_key).__name__}"
                )
            entries.append((raw_key, item_val))
        entries.sort(key=lambda pair: pair[0].encode("utf-16-be"))
        encoded_pairs = [
            f"{_escape_jcs_string(k)}:{canonicalize_jcs(v)}" for k, v in entries
        ]
        return "{" + ",".join(encoded_pairs) + "}"
    raise ReleaseVerificationError(f"unsupported JSON type: {type(value).__name__}")


def _sha256_jcs(value: object) -> str:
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


def _extract_receipt(doc: object) -> tuple[dict[str, object], str]:
    if not isinstance(doc, dict):
        raise ReleaseVerificationError("receipt document must be a JSON object")

    if doc.get("_type") == IN_TOTO_STATEMENT_TYPE:
        if doc.get("predicateType") != IN_TOTO_RELEASE_PREDICATE_TYPE:
            raise ReleaseVerificationError(
                f"unsupported in-toto predicateType: {doc.get('predicateType')!r}"
            )
        predicate = doc.get("predicate")
        if not isinstance(predicate, dict):
            raise ReleaseVerificationError("in-toto predicate must be an object")
        receipt = predicate.get("receipt")
        receipt_digest_obj = predicate.get("receipt_digest")
        if not isinstance(receipt, dict) or not isinstance(receipt_digest_obj, dict):
            raise ReleaseVerificationError(
                "in-toto predicate must contain receipt and receipt_digest"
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


def _require_non_empty_str(obj: dict[str, object], key: str) -> str:
    val = obj.get(key)
    if not isinstance(val, str) or not val.strip():
        raise ReleaseVerificationError(f"receipt.{key} must be a non-empty string")
    return val


def _require_sha256_str(obj: dict[str, object], key: str) -> str:
    val = obj.get(key)
    if not _is_valid_sha256(val):
        raise ReleaseVerificationError(
            f"receipt.{key} must be 64 lowercase hex characters"
        )
    assert isinstance(val, str)
    return val


def _validate_receipt_structure(receipt: dict[str, object]) -> list[dict[str, object]]:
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
        if not isinstance(ob, dict) or set(ob.keys()) != OBLIGATION_REQUIRED_KEYS:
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
        if not isinstance(exc, dict) or set(exc.keys()) != EXCEPTION_REQUIRED_KEYS:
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

    validated: list[dict[str, object]] = []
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


def _release_obs_sort_key(obs: dict[str, object]) -> tuple[object, ...]:
    att_uri = obs.get("attestation_uri")
    pred_type = obs.get("predicate_type")
    att_rank = (0, b"") if att_uri is None else (1, _utf16_key(str(att_uri)))
    pred_rank = (0, b"") if pred_type is None else (1, _utf16_key(str(pred_type)))
    return (
        _utf16_key(str(obs["identity"])),
        _utf16_key(str(obs["obligation"])),
        _utf16_key(str(obs["producer"])),
        int(obs["attempt"]),  # type: ignore[arg-type]
        int(obs["tick"]),  # type: ignore[arg-type]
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


def compute_release_evaluation_input_digest(bundle: dict[str, object]) -> str:
    """Compute the normative domain-separated SHA-256 hex digest of a ReleaseInput bundle."""
    if bundle.get("schema") != "axio.release.input/1":
        raise ReleaseVerificationError(
            f"unsupported release input schema: {bundle.get('schema')!r}"
        )
    subject = bundle.get("subject")
    context = bundle.get("context")
    policy = bundle.get("policy")
    observations = bundle.get("observations")
    if (
        not isinstance(subject, dict)
        or not isinstance(context, dict)
        or not isinstance(policy, dict)
        or not isinstance(observations, list)
    ):
        raise ReleaseVerificationError("release input bundle has invalid structure")
    if "grant" not in bundle:
        raise ReleaseVerificationError("release input bundle missing required grant key")
    grant = bundle["grant"]

    eval_tick = context.get("evaluation_tick")
    win_start = context.get("window_start_tick")
    win_end = context.get("window_end_tick")
    if (
        not isinstance(eval_tick, int)
        or isinstance(eval_tick, bool)
        or not isinstance(win_start, int)
        or isinstance(win_start, bool)
        or not isinstance(win_end, int)
        or isinstance(win_end, bool)
        or not (win_start <= win_end <= eval_tick)
    ):
        raise ReleaseVerificationError(
            "release input context violates as-of ordering window_start_tick <= window_end_tick <= evaluation_tick"
        )

    raw_producers = context.get("trusted_producers")
    raw_issuers = context.get("trusted_grant_issuers")
    if not isinstance(raw_producers, dict) or not isinstance(raw_issuers, list):
        raise ReleaseVerificationError("release input context missing trust rosters")
    if len(raw_producers) > 64 or len(raw_issuers) > 64:
        raise ReleaseVerificationError("release input context exceeds 64-entry roster cap")

    raw_artifacts = subject.get("artifacts")
    if not isinstance(raw_artifacts, list) or not raw_artifacts:
        raise ReleaseVerificationError("release input subject.artifacts must be non-empty")
    sorted_artifacts = sorted(
        (a for a in raw_artifacts if isinstance(a, dict)),
        key=lambda a: _utf16_key(str(a["name"])),
    )
    sorted_obs = sorted(
        (o for o in observations if isinstance(o, dict)),
        key=_release_obs_sort_key,
    )
    preimage: dict[str, object] = {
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
            "evaluation_tick": eval_tick,
            "window_start_tick": win_start,
            "window_end_tick": win_end,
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


def _verify_bundle_commitment(receipt: dict[str, object], bundle_path: Path) -> None:
    bundle = _load_strict_json(bundle_path)
    if not isinstance(bundle, dict):
        raise ReleaseVerificationError("release input bundle must decode to a JSON object")
    expected_input_digest = compute_release_evaluation_input_digest(bundle)
    if receipt.get("evaluation_input_digest") != expected_input_digest:
        raise ReleaseVerificationError(
            f"evaluation_input_digest mismatch: receipt declared {receipt.get('evaluation_input_digest')!r}, "
            f"bundle computed {expected_input_digest!r}"
        )
    expected_policy_digest = _sha256_jcs(bundle["policy"])
    if receipt.get("policy_digest") != expected_policy_digest:
        raise ReleaseVerificationError(
            f"policy_digest mismatch: receipt declared {receipt.get('policy_digest')!r}, "
            f"bundle computed {expected_policy_digest!r}"
        )
    obs = bundle.get("observations")
    assert isinstance(obs, list)
    sorted_obs = sorted((o for o in obs if isinstance(o, dict)), key=_release_obs_sort_key)
    expected_manifest_digest = _sha256_jcs({"observations": sorted_obs})
    if receipt.get("evidence_manifest_digest") != expected_manifest_digest:
        raise ReleaseVerificationError(
            f"evidence_manifest_digest mismatch: receipt declared {receipt.get('evidence_manifest_digest')!r}, "
            f"bundle computed {expected_manifest_digest!r}"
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
) -> dict[str, object]:
    """Verify a release receipt (or in-toto Statement v1) against artifact files on disk."""
    if not artifacts_dir.is_dir():
        raise ReleaseVerificationError(
            f"artifacts directory does not exist: {artifacts_dir}"
        )

    doc = _load_strict_json(receipt_path)
    receipt, envelope_kind = _extract_receipt(doc)
    artifacts = _validate_receipt_structure(receipt)
    if bundle_path is not None:
        _verify_bundle_commitment(receipt, bundle_path)

    effective_eligibility = receipt.get("effective_eligibility")
    if not isinstance(effective_eligibility, bool):
        raise ReleaseVerificationError("receipt.effective_eligibility must be boolean")
    if not effective_eligibility and not allow_ineligible:
        raise ReleaseVerificationError(
            "release receipt is not eligible (effective_eligibility=false)"
        )

    root_resolved = artifacts_dir.resolve()
    verified_artifacts: list[str] = []
    for art in artifacts:
        name = str(art["name"])
        expected_sha = str(art["sha256"])
        expected_size = int(art["size_bytes"])  # type: ignore[arg-type]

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
    except (ReleaseVerificationError, OSError, UnicodeDecodeError, json.JSONDecodeError) as err:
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
        print(
            f"axio release independent verification PASSED ({result['envelope_kind']}): "
            f"{len(result['verified_artifacts'])} artifact(s) verified for "
            f"{result['subject_id']} ({result['version']})"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
