"""Read direct import declarations without executing the verifier."""

import ast
import json
from pathlib import Path


def modules(source: str) -> list[str]:
    names: set[str] = set()
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.Import):
            names.update(alias.name for alias in node.names)
        elif isinstance(node, ast.ImportFrom):
            names.add("." * node.level + (node.module or ""))
    return sorted(names)


if __name__ == "__main__":
    print(json.dumps(modules(Path("checker.py").read_text(encoding="utf-8"))))
