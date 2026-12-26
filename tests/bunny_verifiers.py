"""Return each independent v1 encoder's text or null for a refused number."""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from contracts.v1 import validate_independent as merge
from contracts.v1 import verify_release_independent as release


def encode(token: str) -> tuple[str | None, str | None]:
    """Apply both encoders independently to the same decoded JSON number."""
    try:
        value: object = json.loads(token)
    except json.JSONDecodeError:
        return None, None
    if type(value) is not int and type(value) is not float:
        raise ValueError(f"unexpected non-number in Bunny corpus: {token!r}")
    try:
        merge_text = merge.canonicalize_jcs(value)
    except merge.ContractValidationError:
        merge_text = None
    try:
        release_text = release.canonicalize_jcs(value)
    except release.ReleaseVerificationError:
        release_text = None
    return merge_text, release_text


if __name__ == "__main__":
    json.dump([encode(token) for token in sys.argv[1:]], sys.stdout)
