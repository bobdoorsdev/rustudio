#!/usr/bin/env python3
"""Rename the remaining Rustudio text identifiers to Studio across the checkout."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OLD_LOWER = "ru" + "studio"
OLD_TITLE = "Ru" + "studio"
OLD_UPPER = "RU" + "STUDIO"
REPLACEMENTS = (
    (OLD_UPPER, "STUDIO"),
    (OLD_TITLE, "Studio"),
    (OLD_LOWER, "studio"),
)
SKIP_DIRS = {".git", "target", "node_modules", ".venv", "venv", "dist", "build"}

def skipped(path: Path) -> bool:
    return any(part in SKIP_DIRS for part in path.relative_to(ROOT).parts)

def rename_text() -> int:
    changed = 0
    for path in ROOT.rglob("*"):
        if not path.is_file() or skipped(path):
            continue
        try:
            raw = path.read_bytes()
            if b"\\0" in raw:
                continue
            text = raw.decode("utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        updated = text
        for old, new in REPLACEMENTS:
            updated = updated.replace(old, new)
        if updated != text:
            path.write_bytes(updated.encode("utf-8"))
            changed += 1
    return changed

def rename_paths() -> int:
    changed = 0
    paths = sorted(
        (p for p in ROOT.rglob("*") if p != ROOT and not skipped(p)),
        key=lambda p: len(p.parts),
        reverse=True,
    )
    for path in paths:
        old_name = path.name
        new_name = old_name
        for old, new in REPLACEMENTS:
            new_name = new_name.replace(old, new)
        if new_name == old_name:
            continue
        target = path.with_name(new_name)
        if target.exists():
            raise FileExistsError(f"Cannot rename {path} to existing path {target}")
        path.rename(target)
        changed += 1
    return changed

if __name__ == "__main__":
    text_count = rename_text()
    path_count = rename_paths()
    print(f"Updated {text_count} text files and renamed {path_count} paths.")
