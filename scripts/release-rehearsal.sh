#!/usr/bin/env bash
# Purpose: Reproducible M3 release acceptance rehearsal on a real compiled `axio`
#          binary. Rehearsal ONLY — never authorizes or performs publication.
# Required tools: bash (3.2+), tar, python3, git (optional for HEAD SHA),
#                 cargo (only when --bin is not supplied).
# Arguments:
#   --bin <path>            Use an existing compiled axio binary instead of building.
#   --profile <debug|release> Cargo build profile when --bin is omitted (default: release).
#   --out-dir <dir>         Directory for rehearsal artifacts and receipts (retained).
#   --version <ver>         Rehearsal version label (default: 0.1.0-rehearsal.1).
#   --help                  Show usage and exit 0.
# Environment: No required environment variables; respects TMPDIR when --out-dir is omitted.
# Outputs: Prints canonical summary lines to stdout; diagnostics to stderr.
#          Writes artifacts/, release-input.json, release-receipt.json,
#          release-receipt.intoto.json, publication-pending.json,
#          reconcile-unobserved.json, reconcile-pending.json into output dir.
# Effects: Builds axio (if --bin omitted) and writes only inside output dir or mktemp dir.
# Exit statuses: 0 on full rehearsal pass; 2 on usage/prereq error; 1 on verification failure.
# Cleanup: Removes owned mktemp directory on exit when --out-dir is not supplied.

_AXIO_REHEARSAL_OWNED_SCRATCH=""
_AXIO_REHEARSAL_STAGE_DIR=""

cleanup_rehearsal() {
  if [[ -n ${_AXIO_REHEARSAL_STAGE_DIR:-} && -d ${_AXIO_REHEARSAL_STAGE_DIR} ]]; then
    rm -rf -- "${_AXIO_REHEARSAL_STAGE_DIR}"
  fi
  if [[ -n ${_AXIO_REHEARSAL_OWNED_SCRATCH:-} && -d ${_AXIO_REHEARSAL_OWNED_SCRATCH} ]]; then
    rm -rf -- "${_AXIO_REHEARSAL_OWNED_SCRATCH}"
  fi
}

usage() {
  cat <<'EOF'
Usage: scripts/release-rehearsal.sh [options]

Rehearse M3 verifiable release acceptance against a real compiled axio binary.
Rehearsal only: never creates a publication authorization or publishes artifacts.

Options:
  --bin <path>               Path to an existing compiled axio binary
  --profile <debug|release>  Cargo profile to build if --bin is omitted (default: release)
  --out-dir <dir>            Retain rehearsal outputs in <dir> (default: temporary dir)
  --version <ver>            Rehearsal version string (default: 0.1.0-rehearsal.1)
  -h, --help                 Show this help and exit 0
EOF
}

require_tool() {
  local tool=$1
  if ! command -v "$tool" >/dev/null 2>&1; then
    printf 'error: required tool not found in PATH: %s\n' "$tool" >&2 || :
    return 2
  fi
}

normalize_os() {
  local raw
  raw=$(uname -s)
  case "$raw" in
    Darwin) printf 'darwin\n' ;;
    Linux) printf 'linux\n' ;;
    *) printf 'unknown\n' ;;
  esac
}

normalize_arch() {
  local raw
  raw=$(uname -m)
  case "$raw" in
    arm64 | aarch64) printf 'aarch64\n' ;;
    x86_64 | amd64) printf 'x86_64\n' ;;
    *) printf '%s\n' "$raw" ;;
  esac
}

resolve_source_commit() {
  local repo_root=$1
  local commit=""
  if command -v git >/dev/null 2>&1; then
    if commit=$(git -C "$repo_root" rev-parse HEAD 2>/dev/null); then
      if [[ $commit =~ ^[0-9a-f]{40}$ ]]; then
        printf '%s\n' "$commit"
        return 0
      fi
    fi
  fi
  printf '0000000000000000000000000000000000000000\n'
}

build_rehearsal_bundle() {
  local artifacts_dir=$1
  local input_path=$2
  local pending_pub_path=$3
  local version=$4
  local source_commit=$5

  python3 - "$artifacts_dir" "$input_path" "$pending_pub_path" "$version" "$source_commit" <<'PY'
import hashlib
import json
import sys
from pathlib import Path

artifacts_dir = Path(sys.argv[1])
input_path = Path(sys.argv[2])
pending_pub_path = Path(sys.argv[3])
version = sys.argv[4]
source_commit = sys.argv[5]


def escape_jcs_str(value: str) -> str:
    parts = ['"']
    for ch in value:
        code = ord(ch)
        if ch == '"':
            parts.append('\\"')
        elif ch == '\\':
            parts.append('\\\\')
        elif ch == '\b':
            parts.append('\\b')
        elif ch == '\t':
            parts.append('\\t')
        elif ch == '\n':
            parts.append('\\n')
        elif ch == '\f':
            parts.append('\\f')
        elif ch == '\r':
            parts.append('\\r')
        elif code < 0x20:
            parts.append(f'\\u{code:04x}')
        else:
            parts.append(ch)
    parts.append('"')
    return ''.join(parts)


def jcs(value) -> str:
    if value is None:
        return 'null'
    if isinstance(value, bool):
        return 'true' if value else 'false'
    if isinstance(value, int):
        return str(value)
    if isinstance(value, str):
        return escape_jcs_str(value)
    if isinstance(value, list):
        return '[' + ','.join(jcs(x) for x in value) + ']'
    if isinstance(value, dict):
        items = sorted(value.items(), key=lambda kv: kv[0].encode('utf-16-be'))
        return '{' + ','.join(f'{escape_jcs_str(k)}:{jcs(v)}' for k, v in items) + '}'
    raise TypeError(f'unsupported type: {type(value).__name__}')


artifacts = []
for entry in sorted(artifacts_dir.iterdir(), key=lambda p: p.name.encode('utf-16-be')):
    if not entry.is_file():
        continue
    raw = entry.read_bytes()
    artifacts.append(
        {
            'name': entry.name,
            'sha256': hashlib.sha256(raw).hexdigest(),
            'size_bytes': len(raw),
        }
    )

if not artifacts:
    raise SystemExit('no artifact files found in rehearsal artifacts directory')

manifest_digest = hashlib.sha256(jcs(artifacts).encode('utf-8')).hexdigest()
subject_id = f'rel:flyingrobots/axio:v{version}'
target_registry = 'github-releases-rehearsal'

bundle = {
    'schema': 'axio.release.input/1',
    'subject': {
        'id': subject_id,
        'repository': 'flyingrobots/axio',
        'version': version,
        'source_commit': source_commit,
        'target_registry': target_registry,
        'artifacts': artifacts,
    },
    'context': {
        'evaluation_tick': 1000,
        'window_start_tick': 900,
        'window_end_tick': 1000,
        'trusted_producers': {
            'slsa_provenance': ['rehearsal-slsa-builder'],
            'build_reproducible': ['rehearsal-repro-checker'],
            'security_scan': ['rehearsal-scanner'],
            'release_approval': ['rehearsal-approver'],
        },
        'trusted_grant_issuers': ['rehearsal-owner'],
    },
    'policy': {
        'id': 'axio-release-rehearsal',
        'semantics': 'axio.release.eval/1',
        'required': [
            'slsa_provenance',
            'build_reproducible',
            'security_scan',
            'release_approval',
        ],
        'dependencies': {
            'release_approval': ['slsa_provenance', 'security_scan'],
        },
        'exception_allowed': False,
        'nonwaivable': ['slsa_provenance', 'security_scan'],
    },
    'observations': [
        {
            'identity': 'rehearsal-obs-slsa-1',
            'obligation': 'slsa_provenance',
            'producer': 'rehearsal-slsa-builder',
            'subject_id': subject_id,
            'repository': 'flyingrobots/axio',
            'version': version,
            'source_commit': source_commit,
            'target_registry': target_registry,
            'artifact_manifest_digest': manifest_digest,
            'attempt': 1,
            'tick': 960,
            'collection': 'complete',
            'outcome': 'verified',
            'attestation_uri': 'https://github.com/flyingrobots/axio/attestations/rehearsal-1',
            'predicate_type': 'https://slsa.dev/provenance/v1',
        },
        {
            'identity': 'rehearsal-obs-repro-1',
            'obligation': 'build_reproducible',
            'producer': 'rehearsal-repro-checker',
            'subject_id': subject_id,
            'repository': 'flyingrobots/axio',
            'version': version,
            'source_commit': source_commit,
            'target_registry': target_registry,
            'artifact_manifest_digest': manifest_digest,
            'attempt': 1,
            'tick': 970,
            'collection': 'complete',
            'outcome': 'reproducible',
        },
        {
            'identity': 'rehearsal-obs-scan-1',
            'obligation': 'security_scan',
            'producer': 'rehearsal-scanner',
            'subject_id': subject_id,
            'repository': 'flyingrobots/axio',
            'version': version,
            'source_commit': source_commit,
            'target_registry': target_registry,
            'artifact_manifest_digest': manifest_digest,
            'attempt': 1,
            'tick': 975,
            'collection': 'complete',
            'outcome': 'clean',
        },
        {
            'identity': 'rehearsal-obs-approval-1',
            'obligation': 'release_approval',
            'producer': 'rehearsal-approver',
            'subject_id': subject_id,
            'repository': 'flyingrobots/axio',
            'version': version,
            'source_commit': source_commit,
            'target_registry': target_registry,
            'artifact_manifest_digest': manifest_digest,
            'attempt': 1,
            'tick': 990,
            'collection': 'complete',
            'outcome': 'approved',
        },
    ],
    'grant': None,
}

pending_pub = {
    'schema': 'axio.release.publication/1',
    'subject_id': subject_id,
    'target_registry': target_registry,
    'version': version,
    'status': 'pending',
    'observed_artifacts': [],
    'observer': 'rehearsal-dry-run-observer',
    'observed_tick': 1010,
    'detail': 'Rehearsal only: no artifacts published to any target registry.',
}

input_path.write_text(json.dumps(bundle, indent=2) + '\n', encoding='utf-8')
pending_pub_path.write_text(json.dumps(pending_pub, indent=2) + '\n', encoding='utf-8')
PY
}

run_reconcile_expect_unpublished() {
  local axio_bin=$1
  local output_file=$2
  shift 2
  local status=0
  if "$axio_bin" reconcile-release "$@" >"$output_file"; then
    printf 'error: expected rehearsal reconcile-release to report unpublished discrepancies (exit 1), got 0\n' >&2 || :
    return 1
  else
    status=$?
  fi
  if ((status != 1)); then
    printf 'error: reconcile-release failed unexpectedly with exit code %s\n' "$status" >&2 || :
    return "$status"
  fi
}

main() {
  set -euo pipefail
  if ((BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4))); then
    shopt -s inherit_errexit
  fi
  if shopt -q patsub_replacement 2>/dev/null; then
    shopt -u patsub_replacement
  fi
  unset CDPATH GLOBIGNORE

  local axio_bin=""
  local profile="release"
  local out_dir=""
  local version="0.1.0-rehearsal.1"

  while (($#)); do
    case $1 in
      --bin)
        if (($# < 2)); then
          printf 'error: --bin requires a path\n' >&2 || :
          return 2
        fi
        axio_bin=$2
        shift 2
        ;;
      --profile)
        if (($# < 2)); then
          printf 'error: --profile requires debug or release\n' >&2 || :
          return 2
        fi
        profile=$2
        shift 2
        ;;
      --out-dir)
        if (($# < 2)); then
          printf 'error: --out-dir requires a directory path\n' >&2 || :
          return 2
        fi
        out_dir=$2
        shift 2
        ;;
      --version)
        if (($# < 2)); then
          printf 'error: --version requires a value\n' >&2 || :
          return 2
        fi
        version=$2
        shift 2
        ;;
      -h | --help)
        usage
        return 0
        ;;
      --)
        shift
        if (($#)); then
          printf 'error: unexpected positional argument: %s\n' "$1" >&2 || :
          return 2
        fi
        ;;
      *)
        printf 'error: unknown option: %s\n' "$1" >&2 || :
        return 2
        ;;
    esac
  done

  if [[ $profile != "debug" && $profile != "release" ]]; then
    printf 'error: --profile must be debug or release; got %s\n' "$profile" >&2 || :
    return 2
  fi

  require_tool tar
  require_tool python3

  local script_dir repo_root
  script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
  repo_root=$(cd -- "$script_dir/.." && pwd)

  if [[ -z $axio_bin ]]; then
    require_tool cargo
    if [[ $profile == "release" ]]; then
      cargo build --manifest-path "$repo_root/Cargo.toml" --locked --release --bin axio
      axio_bin="$repo_root/target/release/axio"
    else
      cargo build --manifest-path "$repo_root/Cargo.toml" --locked --bin axio
      axio_bin="$repo_root/target/debug/axio"
    fi
  fi

  if [[ ! -f $axio_bin || ! -x $axio_bin ]]; then
    printf 'error: axio binary is not an executable file: %s\n' "$axio_bin" >&2 || :
    return 2
  fi

  trap cleanup_rehearsal EXIT

  if [[ -z $out_dir ]]; then
    local scratch_parent=${TMPDIR:-/tmp}
    _AXIO_REHEARSAL_OWNED_SCRATCH=$(mktemp -d "${scratch_parent%/}/axio-rehearsal.XXXXXXXXXX")
    out_dir=$_AXIO_REHEARSAL_OWNED_SCRATCH
  else
    mkdir -p -- "$out_dir"
  fi

  local stage_dir artifacts_dir
  _AXIO_REHEARSAL_STAGE_DIR=$(mktemp -d "${out_dir%/}/stage.XXXXXXXXXX")
  stage_dir=$_AXIO_REHEARSAL_STAGE_DIR

  artifacts_dir="$out_dir/artifacts"
  mkdir -p -- "$artifacts_dir"

  local os_name arch_name source_commit archive_name
  os_name=$(normalize_os)
  arch_name=$(normalize_arch)
  source_commit=$(resolve_source_commit "$repo_root")
  archive_name="axio-${version}-${os_name}-${arch_name}.tar.gz"

  cp -- "$axio_bin" "$stage_dir/axio"
  chmod 0755 "$stage_dir/axio"
  tar -czf "$artifacts_dir/$archive_name" -C "$stage_dir" axio

  python3 - "$artifacts_dir/sbom.cdx.json" "$version" "$source_commit" "$os_name" "$arch_name" "$archive_name" <<'PY'
import json
import sys
from pathlib import Path

sbom_path = Path(sys.argv[1])
version, source_commit, os_name, arch_name, archive_name = sys.argv[2:7]
doc = {
    "bomFormat": "CycloneDX",
    "specVersion": "1.5",
    "version": 1,
    "metadata": {
        "component": {
            "type": "application",
            "name": "axio",
            "version": version,
            "properties": [
                {"name": "axio:rehearsal", "value": "true"},
                {"name": "axio:source_commit", "value": source_commit},
                {"name": "axio:target_os", "value": os_name},
                {"name": "axio:target_arch", "value": arch_name},
                {"name": "axio:archive", "value": archive_name},
            ],
        }
    },
    "components": [],
}
sbom_path.write_text(json.dumps(doc, indent=2, sort_keys=True) + "\n", encoding="utf-8")
PY

  local input_path="$out_dir/release-input.json"
  local receipt_path="$out_dir/release-receipt.json"
  local intoto_path="$out_dir/release-receipt.intoto.json"
  local pending_pub_path="$out_dir/publication-pending.json"
  local rec_unobserved_path="$out_dir/reconcile-unobserved.json"
  local rec_pending_path="$out_dir/reconcile-pending.json"

  build_rehearsal_bundle "$artifacts_dir" "$input_path" "$pending_pub_path" "$version" "$source_commit"

  "$axio_bin" evaluate-release \
    --bundle "$input_path" \
    --out "$receipt_path" \
    --in-toto "$intoto_path" >/dev/null

  "$axio_bin" verify-release \
    --bundle "$input_path" \
    --receipt "$receipt_path" \
    --artifacts-dir "$artifacts_dir" >/dev/null

  local py_verifier="$repo_root/contracts/v1/verify_release_independent.py"
  python3 "$py_verifier" --bundle "$input_path" --receipt "$receipt_path" --artifacts-dir "$artifacts_dir" >/dev/null
  python3 "$py_verifier" --bundle "$input_path" --receipt "$intoto_path" --artifacts-dir "$artifacts_dir" >/dev/null

  run_reconcile_expect_unpublished "$axio_bin" "$rec_unobserved_path" \
    --receipt "$receipt_path"

  run_reconcile_expect_unpublished "$axio_bin" "$rec_pending_path" \
    --receipt "$receipt_path" \
    --publication "$pending_pub_path"

  local receipt_sha256
  receipt_sha256=$(python3 -c 'import hashlib, pathlib, sys; print(hashlib.sha256(pathlib.Path(sys.argv[1]).read_bytes()).hexdigest())' "$receipt_path")

  printf 'axio M3 release rehearsal PASSED (no publication performed)\n'
  printf 'archive=%s\n' "$archive_name"
  printf 'receipt_sha256=%s\n' "$receipt_sha256"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  main "$@"
fi
