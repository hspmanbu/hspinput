#!/usr/bin/env python3
"""按 GitHub Release 标签同步双端版本号（Windows 各壳 + 设置 + 剪贴板 + Android core + Cargo.lock）。

用法：
  python3 tools/release/stamp_self_version.py v1.0.0
  python3 tools/release/stamp_self_version.py self-v1.0.0
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

MANIFESTS = [
    "apps/windows/server/Cargo.toml",
    "apps/windows/tsf/Cargo.toml",
    "apps/windows/settings/Cargo.toml",
    "apps/settings/Cargo.toml",
    "apps/clipboard/Cargo.toml",
    "apps/android/core/Cargo.toml",
]


def parse_version(raw_tag: str) -> str:
    tag = raw_tag.strip()
    if tag.startswith("refs/tags/"):
        tag = tag[len("refs/tags/") :]
    if tag.startswith("self-v"):
        tag = tag[len("self-v") :]
    elif tag.startswith("v"):
        tag = tag[1:]
    if not re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?", tag):
        sys.exit(f"非法版本标签：{raw_tag!r}（解析为 {tag!r}）")
    return tag


def stamp(version: str, mark_assume_unchanged: bool) -> None:
    lock_path = ROOT / "Cargo.lock"
    lock = lock_path.read_text(encoding="utf-8")
    changed = ["Cargo.lock"]

    for rel in MANIFESTS:
        path = ROOT / rel
        text = path.read_text(encoding="utf-8")
        name_m = re.search(r'^name = "([^"]+)"', text, re.MULTILINE)
        ver_m = re.search(r'^version = "([^"]+)"', text, re.MULTILINE)
        if not name_m or not ver_m:
            sys.exit(f"{rel} 缺少 name 或 version 字段")
        pkg_name = name_m.group(1)
        old_ver = ver_m.group(1)
        if old_ver != version:
            new_text, count = re.subn(
                r'^(version = ")[^"]+(")',
                lambda m: m.group(1) + version + m.group(2),
                text,
                count=1,
                flags=re.MULTILINE,
            )
            if count != 1:
                sys.exit(f"{rel} 版本替换次数异常：{count}")
            path.write_text(new_text, encoding="utf-8")
            pattern = rf'(name = "{re.escape(pkg_name)}"\r?\nversion = "){re.escape(old_ver)}(")'
            lock, lock_count = re.subn(
                pattern,
                lambda m: m.group(1) + version + m.group(2),
                lock,
                count=1,
            )
            if lock_count != 1:
                sys.exit(f"Cargo.lock 中 {pkg_name}@{old_ver} 替换失败（匹配 {lock_count} 次）")
            changed.append(rel)

    lock_path.write_text(lock, encoding="utf-8")
    if mark_assume_unchanged and changed:
        subprocess.run(
            ["git", "update-index", "--assume-unchanged", *changed],
            cwd=ROOT,
            check=True,
        )
    gh_env = os.environ.get("GITHUB_ENV")
    if gh_env:
        with open(gh_env, "a", encoding="utf-8") as f:
            f.write(f"APP_VERSION={version}\n")
    print(f"已同步双端版本号为 {version}（更新 {len(changed) - 1} 个 Cargo.toml + Cargo.lock）")


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit("用法：stamp_self_version.py <tag-or-version> [--no-assume-unchanged]")
    version = parse_version(sys.argv[1])
    mark = "--no-assume-unchanged" not in sys.argv[2:]
    stamp(version, mark_assume_unchanged=mark)


if __name__ == "__main__":
    main()
