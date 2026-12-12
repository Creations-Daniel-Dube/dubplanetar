#!/usr/bin/env python3
"""Si le logiciel a changé sans bump de version, relance l'agent."""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
VERSION_RE = re.compile(r'(?m)^version\s*=\s*"([^"]+)"\s*$')
SOFTWARE_PREFIXES = ("src/", "src\\", "assets/", "assets\\")
SOFTWARE_FILES = {"build.rs", "Cargo.toml"}


def git(*args: str) -> str:
    result = subprocess.run(
        ["git", *args],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return ""
    return result.stdout


def package_version(text: str) -> str | None:
    match = VERSION_RE.search(text)
    return match.group(1) if match else None


def changed_files() -> set[str]:
    names: set[str] = set()
    for line in git("diff", "--name-only", "HEAD").splitlines():
        if line.strip():
            names.add(line.strip().replace("\\", "/"))
    for line in git("ls-files", "--others", "--exclude-standard").splitlines():
        if line.strip():
            names.add(line.strip().replace("\\", "/"))
    return names


def is_software_change(path: str) -> bool:
    normalized = path.replace("\\", "/")
    if normalized in SOFTWARE_FILES:
        return True
    return any(normalized.startswith(prefix.replace("\\", "/")) for prefix in SOFTWARE_PREFIXES)


def main() -> int:
    raw = sys.stdin.read()
    try:
        payload = json.loads(raw) if raw.strip() else {}
    except json.JSONDecodeError:
        payload = {}

    if payload.get("status") not in (None, "completed", "success"):
        print("{}")
        return 0

    files = changed_files()
    software_changed = any(is_software_change(path) for path in files)
    if not software_changed:
        print("{}")
        return 0

    current = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    head = git("show", "HEAD:Cargo.toml")
    current_version = package_version(current)
    head_version = package_version(head) if head else None

    if current_version and head_version and current_version != head_version:
        print("{}")
        return 0

    if current_version and head_version is None and "Cargo.toml" in files:
        # Dépôt sans version HEAD comparable: si Cargo.toml a changé, on laisse passer.
        print("{}")
        return 0

    print(
        json.dumps(
            {
                "followup_message": (
                    "La version de Cargo.toml n'a pas été incrémentée alors que le logiciel a été modifié. "
                    "Exécute `python scripts/bump_version.py patch|minor|major` selon la règle version-bump, "
                    "puis confirme la nouvelle version."
                )
            },
            ensure_ascii=True,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
