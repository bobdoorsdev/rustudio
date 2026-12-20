#!/usr/bin/env python3
"""Rename remaining project identifiers and references to Studio."""

import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OLD_TOKEN = "ru" + "studio"
TOKEN_RE = re.compile(re.escape(OLD_TOKEN), re.IGNORECASE)
SKIP_DIRS = {".git", "target", "node_modules", ".venv", "venv", "dist", "build"}


def replacement(match: re.Match[str]) -> str:
    original = match.group(0)
    if original.isupper():
        return "STUDIO"
    if original[0].isupper():
        return "Studio"
    return "studio"


def replace_token(value: str) -> str:
    return TOKEN_RE.sub(replacement, value)


def skipped(path: Path) -> bool:
    return any(part in SKIP_DIRS for part in path.relative_to(ROOT).parts)


def text_files():
    for path in ROOT.rglob("*"):
        if path.is_file() and not skipped(path):
            yield path


def rename_text() -> int:
    changed = 0
    for path in text_files():
        try:
            raw = path.read_bytes()
            if b"\\x00" in raw:
                continue
            original = raw.decode("utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        updated = replace_token(original)
        if updated != original:
            path.write_bytes(updated.encode("utf-8"))
            changed += 1
    return changed


def rename_paths() -> int:
    changed = 0
    paths = sorted(
        (path for path in ROOT.rglob("*") if path != ROOT and not skipped(path)),
        key=lambda path: len(path.parts),
        reverse=True,
    )
    for path in paths:
        new_name = replace_token(path.name)
        if new_name == path.name:
            continue
        target = path.with_name(new_name)
        if target.exists():
            raise FileExistsError(f"Cannot rename {path} to existing path {target}")
        path.rename(target)
        changed += 1
    return changed


def find_remaining() -> list[str]:
    remaining = []
    for path in ROOT.rglob("*"):
        if path == ROOT or skipped(path):
            continue
        relative = path.relative_to(ROOT).as_posix()
        if TOKEN_RE.search(relative):
            remaining.append(f"path: {relative}")
        if not path.is_file():
            continue
        try:
            raw = path.read_bytes()
            if b"\\x00" in raw:
                continue
            content = raw.decode("utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        if TOKEN_RE.search(content):
            remaining.append(f"content: {relative}")
    return remaining


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="fail if any old references remain")
    args = parser.parse_args()

    if args.check:
        remaining = find_remaining()
        if remaining:
            print("Old references remain:")
            for item in remaining:
                print(item)
            return 1
        print("Verified: no old project identifiers remain in text files or paths.")
        return 0

    text_count = rename_text()
    path_count = rename_paths()
    print(f"Updated {text_count} text files and renamed {path_count} paths.")

    remaining = find_remaining()
    if remaining:
        print("Old references remain:")
        for item in remaining:
            print(item)
        return 1
    print("Verified: no old project identifiers remain in text files or paths.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
