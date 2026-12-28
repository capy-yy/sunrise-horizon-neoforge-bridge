#!/usr/bin/env python3
"""Stage a flat Horizon `.hmod` package directory from the shared Sunrise repo root."""

from __future__ import annotations

import argparse
import os
import shutil
import sys
from pathlib import Path

PRESERVED_DIRS = {".horizon", "target"}
OVERRIDDEN_SRC_FILES = {"src/lib.rs", "src/target.rs"}


def copy_regular_file(src: Path, dst: Path) -> None:
    if src.is_symlink():
        raise RuntimeError(f"Refusing to stage symlink: {src}")
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst, follow_symlinks=False)


def clean_stage_dir(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    for child in list(out.iterdir()):
        if child.name in PRESERVED_DIRS and child.is_dir() and not child.is_symlink():
            continue
        if child.is_dir() and not child.is_symlink():
            shutil.rmtree(child)
        else:
            child.unlink()


def stage_horizon(repo_root: Path, out: Path) -> None:
    overlay_root = repo_root / "horizon"
    if not overlay_root.is_dir():
        raise RuntimeError(f"Missing Horizon overlay directory: {overlay_root}")

    clean_stage_dir(out)

    # 1. Shared Rust sources under src/ (excluding target-specific overrides and Sunrise mixins).
    src_root = repo_root / "src"
    for path in sorted(src_root.rglob("*.rs")):
        rel = path.relative_to(repo_root).as_posix()
        if rel in OVERRIDDEN_SRC_FILES or rel.startswith("src/mixins/"):
            continue
        copy_regular_file(path, out / rel)

    # 2. Root docs/licenses recognized by Horizon packaging.
    for entry in sorted(repo_root.iterdir()):
        if not entry.is_file() or entry.is_symlink():
            continue
        if entry.name == "README.md" or entry.name.startswith("LICENSE"):
            copy_regular_file(entry, out / entry.name)

    # 3. Horizon overlay files (horizon-mod.toml, Cargo.toml, optional Cargo.lock, src/*).
    for path in sorted(overlay_root.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(overlay_root)
        copy_regular_file(path, out / rel)

    # 4. Sanity checks matching Horizon's strict manifest package rules.
    validate_stage_dir(out)


def validate_stage_dir(out: Path) -> None:
    for forbidden in ("sunrise-mod.toml", "rust-toolchain.toml", "examples"):
        if (out / forbidden).exists():
            raise RuntimeError(f"Forbidden path staged in {out}: {forbidden}")

    for dirpath, dirnames, filenames in os.walk(out, followlinks=False):
        dp = Path(dirpath)
        rel_dir = dp.relative_to(out)
        if rel_dir.parts and rel_dir.parts[0] in PRESERVED_DIRS:
            dirnames[:] = []
            continue
        for name in list(dirnames) + filenames:
            p = dp / name
            if p.is_symlink():
                raise RuntimeError(f"Symlink found in staged package: {p}")
        for name in filenames:
            p = dp / name
            rel = p.relative_to(out).as_posix()
            if p.suffix == ".toml" and not rel.startswith("src/"):
                if rel not in {"Cargo.toml", "horizon-mod.toml"}:
                    raise RuntimeError(f"Unexpected .toml file in staged package: {rel}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--out",
        default="target/horizon-stage",
        help="Destination staging directory (default: target/horizon-stage)",
    )
    args = parser.parse_args()
    repo_root = Path(__file__).resolve().parent.parent
    out = Path(args.out)
    if not out.is_absolute():
        out = repo_root / out
    stage_horizon(repo_root, out)
    print(f"Staged Horizon package at {out}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        raise SystemExit(1)
