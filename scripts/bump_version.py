#!/usr/bin/env python3
"""Incrémente la version X.Y.ZZZ du paquet dans Cargo.toml (et Cargo.lock)."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CARGO_TOML = ROOT / "Cargo.toml"
CARGO_LOCK = ROOT / "Cargo.lock"
VERSION_RE = re.compile(r'(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"\s*$')
LOCK_PKG_RE = re.compile(
    r'(name\s*=\s*"dubPlanetar"\s*\nversion\s*=\s*")([^"]+)(")',
    re.MULTILINE,
)


def parse_version(text: str) -> tuple[int, int, int, str]:
    match = VERSION_RE.search(text)
    if not match:
        raise SystemExit('Cargo.toml: version "X.Y.ZZZ" introuvable dans [package].')
    major, minor, patch = (int(match.group(i)) for i in range(1, 4))
    return major, minor, patch, match.group(0)


def format_version(major: int, minor: int, patch: int) -> str:
    # Cargo refuse les zéros en tête : 2.0.3, pas 2.0.003.
    return f"{major}.{minor}.{patch}"


def lock_version(major: int, minor: int, patch: int) -> str:
    return f"{major}.{minor}.{patch}"


def bump(level: str, major: int, minor: int, patch: int) -> tuple[int, int, int]:
    if level == "patch":
        return major, minor, patch + 1
    if level == "minor":
        return major, minor + 1, 1
    if level == "major":
        return major + 1, 0, 1
    raise SystemExit(f"Niveau inconnu: {level}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "level",
        nargs="?",
        choices=("patch", "minor", "major"),
        help="patch = Z+1, minor = Y+1, major = X+1",
    )
    parser.add_argument(
        "--set",
        dest="set_version",
        help="écrit exactement la version X.Y.Z demandée",
    )
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    if bool(args.level) == bool(args.set_version):
        raise SystemExit("Indiquer un niveau (patch, minor, major) ou --set X.Y.Z.")

    toml_text = CARGO_TOML.read_text(encoding="utf-8")
    major, minor, patch, old_line = parse_version(toml_text)
    if args.set_version:
        set_match = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", args.set_version)
        if not set_match:
            raise SystemExit('Version attendue : X.Y.Z, sans zéro en tête.')
        new_major, new_minor, new_patch = (int(set_match.group(i)) for i in range(1, 4))
        if format_version(new_major, new_minor, new_patch) != args.set_version:
            raise SystemExit('Version attendue : X.Y.Z, sans zéro en tête.')
    else:
        new_major, new_minor, new_patch = bump(args.level, major, minor, patch)
    new_display = format_version(new_major, new_minor, new_patch)
    new_line = f'version = "{new_display}"'

    how = args.set_version if args.set_version else args.level
    print(f"{format_version(major, minor, patch)} -> {new_display} ({how})")
    if args.dry_run:
        return 0

    CARGO_TOML.write_text(toml_text.replace(old_line, new_line, 1), encoding="utf-8")

    if CARGO_LOCK.exists():
        lock_text = CARGO_LOCK.read_text(encoding="utf-8")
        updated, count = LOCK_PKG_RE.subn(
            rf"\g<1>{lock_version(new_major, new_minor, new_patch)}\g<3>",
            lock_text,
            count=1,
        )
        if count:
            CARGO_LOCK.write_text(updated, encoding="utf-8")

    return 0


if __name__ == "__main__":
    sys.exit(main())
