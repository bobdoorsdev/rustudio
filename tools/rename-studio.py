#!/usr/bin/env python3
"""Rename renderer crates and migrate WGSL source assets into build-generated packs."""

import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OLD = "ru" + "studio"
OLD_RE = re.compile(re.escape(OLD), re.IGNORECASE)
CRATES = (
    ("studio-profiler-ui", "studio-profiler"),
    ("studio-core", "studio-server"),
    ("studio-net", "studio-network"),
    ("studio-render", "studio-renderer"),
    ("studio-web", "studio-website"),
    ("studio-user", "studio-users"),
)
IDENTIFIERS = (
    ("studio_profiler_ui", "studio_profiler"),
    ("studio_core", "studio_server"),
    ("studio_net", "studio_network"),
    ("studio_render", "studio_renderer"),
    ("studio_web", "studio_website"),
    ("studio_user", "studio_users"),
)
SKIP = {".git", "target", "node_modules", ".venv", "venv", "dist", "build"}
WGSL_MARKERS = ("@group(", "@vertex", "@fragment", "@compute", "@builtin(", "@workgroup_size", "var<storage", "var<uniform", "fn vs_", "fn fs_")
DECL = re.compile(
    r"(?P<visibility>(?:pub(?:\([^)]*\))?\s+)?)(?:const\s+)"
    r"(?P<name>[A-Z][A-Z0-9_]*)\s*:\s*&(?:'static\s+)?str\s*=\s*r#\"(?P<source>.*?)\"#;",
    re.DOTALL,
)


def replace_all(value: str) -> str:
    def studio_case(match):
        token = match.group(0)
        return "STUDIO" if token.isupper() else "Studio" if token[0].isupper() else "studio"
    value = OLD_RE.sub(studio_case, value)
    for old, new in CRATES:
        value = re.sub(rf"(?<![A-Za-z0-9]){re.escape(old)}(?![A-Za-z0-9]|-data-api|-settings)", new, value)
    for old, new in IDENTIFIERS:
        value = re.sub(rf"(?<![A-Za-z0-9_]){re.escape(old)}(?![A-Za-z0-9_])", new, value)
    return value


def skip(path: Path) -> bool:
    return any(part in SKIP for part in path.relative_to(ROOT).parts)


def files():
    script = ROOT / "tools" / "rename-studio.py"
    return (path for path in ROOT.rglob("*") if path.is_file() and path != script and not skip(path))


def replace_text() -> int:
    changed = 0
    for path in files():
        try:
            data = path.read_bytes()
            if b"\x00" in data:
                continue
            original = data.decode("utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        updated = replace_all(original)
        if updated != original:
            path.write_text(updated, encoding="utf-8")
            changed += 1
    return changed


def extract_inline_wgsl() -> int:
    src_root = ROOT / "crates" / "studio-renderer" / "src"
    if not src_root.exists():
        return 0
    count = 0
    for path in sorted(src_root.rglob("*.rs")):
        original = path.read_text(encoding="utf-8")
        matches = list(DECL.finditer(original))
        edits = []
        references = []
        for match in matches:
            shader = match.group("source")
            if not any(marker in shader for marker in WGSL_MARKERS):
                continue
            name = match.group("name")
            visibility = match.group("visibility")
            helper = f"{path.stem.lower()}_{name.lower()}_source"
            asset_name = f"{path.stem.lower()}__{name.lower()}.wgsl"
            asset = src_root / "inline" / asset_name
            asset.parent.mkdir(parents=True, exist_ok=True)
            if asset.exists() and asset.read_text(encoding="utf-8") != shader:
                raise FileExistsError(f"WGSL asset collision: {asset}")
            asset.write_text(shader, encoding="utf-8")
            key = f"inline/{asset_name}"
            helper_code = f"{visibility}fn {helper}() -> &'static str {{ crate::shader_pack::source(\"{key}\") }}"
            edits.append((match.start(), match.end(), helper_code))
            references.append((name, helper))
            count += 1
        updated = original
        for start, end, replacement in reversed(edits):
            updated = updated[:start] + replacement + updated[end:]
        for name, helper in references:
            updated = re.sub(rf"\b{re.escape(name)}\b", helper + "()", updated)
        if updated != original:
            path.write_text(updated, encoding="utf-8")
    return count


INLINE_SYMBOLS = {
    "adorn.rs": {"SHADER_BODY": "adorn_shader_body_source"},
    "forcefield.rs": {
        "DEPTH_MSAA": "forcefield_depth_msaa_source",
        "DEPTH_SINGLE": "forcefield_depth_single_source",
        "SHADER_BODY": "forcefield_shader_body_source",
    },
    "highlight.rs": {"SHADER": "highlight_shader_source"},
    "render.rs": {"LSHADOW_BLUR_WGSL": "render_lshadow_blur_wgsl_source"},
    "skin_gpu.rs": {"SHADER": "skin_gpu_shader_source"},
    "sun_shadow.rs": {"BLUR_WGSL": "sun_shadow_blur_wgsl_source"},
    "vf_render.rs": {"BLIT": "vf_render_blit_source"},
    "world_gui.rs": {
        "SHADER": "world_gui_shader_source",
        "MIP_SHADER": "world_gui_mip_shader_source",
    },
}


def rewrite_inline_references() -> int:
    src_root = ROOT / "crates" / "studio-renderer" / "src"
    if not src_root.exists():
        return 0
    changed = 0
    for filename, symbols in INLINE_SYMBOLS.items():
        path = src_root / filename
        if not path.exists():
            continue
        original = path.read_text(encoding="utf-8")
        updated = original
        for symbol, helper in symbols.items():
            updated = re.sub(rf"\b{re.escape(symbol)}\b", helper + "()", updated)
        if updated != original:
            path.write_text(updated, encoding="utf-8")
            changed += 1
    return changed


def rewire_wgsl_includes() -> int:
    src_root = ROOT / "crates" / "studio-renderer" / "src"
    if not src_root.exists():
        return 0
    count = 0
    pattern = re.compile(r'include_str!\(\s*"([^"]+\.wgsl)"\s*\)')
    for path in src_root.rglob("*.rs"):
        original = path.read_text(encoding="utf-8")
        updated, n = pattern.subn(lambda m: f'crate::shader_pack::source("{m.group(1)}")', original)
        if n:
            path.write_text(updated, encoding="utf-8")
            count += n
    return count


def rename_paths() -> int:
    changed = 0
    paths = sorted((p for p in ROOT.rglob("*") if p != ROOT and not skip(p)), key=lambda p: len(p.parts), reverse=True)
    for path in paths:
        new_name = replace_all(path.name)
        if new_name == path.name:
            continue
        target = path.with_name(new_name)
        if target.exists():
            raise FileExistsError(f"Cannot rename {path} to existing path {target}")
        path.rename(target)
        changed += 1
    return changed


def remaining() -> list[str]:
    found = []
    script = ROOT / "tools" / "rename-studio.py"
    for path in ROOT.rglob("*"):
        if path == ROOT or path == script or skip(path):
            continue
        rel = path.relative_to(ROOT).as_posix()
        if replace_all(rel) != rel:
            found.append(f"path: {rel}")
        if path.is_file():
            try:
                raw = path.read_bytes()
                if b"\x00" in raw:
                    continue
                text = raw.decode("utf-8")
            except (OSError, UnicodeDecodeError):
                continue
            if replace_all(text) != text:
                found.append(f"content: {rel}")
    return found


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.check:
        found = remaining()
        if found:
            print("Legacy crate identifiers remain:")
            print("\\n".join(found))
            return 1
        print("Verified: no old crate identifiers or project tokens remain in text files or paths.")
        return 0

    text_count = replace_text()
    inline_count = extract_inline_wgsl()
    reference_count = rewrite_inline_references()
    include_count = rewire_wgsl_includes()
    path_count = rename_paths()
    print(f"Updated {text_count} files; extracted {inline_count} inline WGSL assets; rewired {reference_count} inline references and {include_count} includes; renamed {path_count} paths.")
    found = remaining()
    if found:
        print("Legacy crate identifiers remain:")
        print("\\n".join(found))
        return 1
    print("Verified: no old crate identifiers or project tokens remain in text files or paths.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
