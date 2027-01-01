#!/usr/bin/env python3
"""从上游 iDvel/rime-ice（雾凇拼音）构建精选现代常用词库 `data/generated/dicts/modern.qj`。

筛选策略（兼顾全拼整句与九宫格低重码率）：
  - base.dict.yaml：2 字词取权重 >= 1000（过滤冷僻两字词，避免九键碰撞），3–4 字词取权重 >= 100；
    权重经平方根温和压缩到 [50, 8000]，既不压过基础词库核心词，又能让现代热词稳居候选前列。
  - ext.dict.yaml：仅取 3–5 字纯汉字现代扩展词（大模型、拼多多、短视频、情绪价值、显眼包、松弛感等），
    统一赋予温和词频 120，几乎不增加九键短码重码。

用法：
    python3 tools/release/modern-dict-build.py
    python3 tools/release/modern-dict-build.py --tsv-only /tmp/modern.tsv
"""

from __future__ import annotations

import argparse
import math
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
CACHE_DIR = ROOT / "target/release-data/rime-ice"
DEFAULT_OUTPUT = ROOT / "data/generated/dicts/modern.qj"

SOURCES = (
    (
        "base.dict.yaml",
        (
            "https://raw.githubusercontent.com/iDvel/rime-ice/main/cn_dicts/base.dict.yaml",
            "https://cdn.jsdelivr.net/gh/iDvel/rime-ice@main/cn_dicts/base.dict.yaml",
        ),
    ),
    (
        "ext.dict.yaml",
        (
            "https://raw.githubusercontent.com/iDvel/rime-ice/main/cn_dicts/ext.dict.yaml",
            "https://cdn.jsdelivr.net/gh/iDvel/rime-ice@main/cn_dicts/ext.dict.yaml",
        ),
    ),
)

HAN_RE = re.compile(r"^[\u4e00-\u9fff]+$")
SYLLABLE_RE = re.compile(r"^[a-z]{1,6}(?: [a-z]{1,6})+$")
VERSION_RE = re.compile(r'^version:\s*"?([^"\s]+)"?')

BASE_MIN_WEIGHT_2CHAR = 1000
BASE_MIN_WEIGHT_34CHAR = 100
EXT_FREQUENCY = 120
FREQ_MIN = 50
FREQ_MAX = 8000


def fetch_file(filename: str, urls: tuple[str, ...]) -> Path:
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    cached = CACHE_DIR / filename
    if cached.is_file() and cached.stat().st_size > 100_000:
        print(f"cached {cached.relative_to(ROOT)} ({cached.stat().st_size:,} bytes)")
        return cached

    last_error: Exception | None = None
    for attempt in range(3):
        for url in urls:
            try:
                print(f"downloading {url}")
                req = urllib.request.Request(url, headers={"User-Agent": "hspinput-build/1.0"})
                with urllib.request.urlopen(req, timeout=60) as resp:
                    data = resp.read()
                if len(data) < 100_000:
                    raise RuntimeError(f"unexpectedly small payload ({len(data)} bytes)")
                part = cached.with_suffix(cached.suffix + ".part")
                part.write_bytes(data)
                part.replace(cached)
                print(f"saved {cached.relative_to(ROOT)} ({len(data):,} bytes)")
                return cached
            except (urllib.error.URLError, TimeoutError, RuntimeError) as err:
                last_error = err
                print(f"warning: {url} failed ({err})", file=sys.stderr)
        time.sleep(2 * (attempt + 1))

    sys.exit(f"failed to download {filename}: {last_error}")


def normalize_base_freq(raw_weight: int) -> int:
    scaled = int(round(math.sqrt(max(raw_weight, 1)) * 12.0))
    return max(FREQ_MIN, min(FREQ_MAX, scaled))


def parse_rime_dict(path: Path) -> tuple[str, list[tuple[str, str, int]]]:
    version = ""
    rows: list[tuple[str, str, int]] = []
    in_body = False
    with path.open("r", encoding="utf-8") as fh:
        for raw in fh:
            line = raw.strip()
            if not in_body:
                if line == "...":
                    in_body = True
                else:
                    match = VERSION_RE.match(line)
                    if match:
                        version = match.group(1)
                continue
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) < 2:
                continue
            word = parts[0].strip()
            pinyin = " ".join(parts[1].strip().split())
            weight = 0
            if len(parts) >= 3:
                weight_str = parts[2].strip()
                if weight_str.isdigit():
                    weight = int(weight_str)
            rows.append((word, pinyin, weight))
    return version, rows


def build_entries(base_path: Path, ext_path: Path) -> tuple[str, list[tuple[str, str, int]]]:
    version, base_rows = parse_rime_dict(base_path)
    ext_version, ext_rows = parse_rime_dict(ext_path)
    data_version = version or ext_version or time.strftime("%Y-%m-%d")

    merged: dict[tuple[str, str], int] = {}
    base_kept = 0
    for word, pinyin, weight in base_rows:
        n = len(word)
        if n < 2 or n > 4 or not HAN_RE.match(word):
            continue
        if not SYLLABLE_RE.match(pinyin) or pinyin.count(" ") + 1 != n:
            continue
        if n == 2 and weight < BASE_MIN_WEIGHT_2CHAR:
            continue
        if n >= 3 and weight < BASE_MIN_WEIGHT_34CHAR:
            continue
        freq = normalize_base_freq(weight)
        key = (word, pinyin)
        if merged.get(key, 0) < freq:
            merged[key] = freq
        base_kept += 1

    ext_kept = 0
    for word, pinyin, _ in ext_rows:
        n = len(word)
        if n < 3 or n > 5 or not HAN_RE.match(word):
            continue
        if not SYLLABLE_RE.match(pinyin) or pinyin.count(" ") + 1 != n:
            continue
        key = (word, pinyin)
        if key not in merged:
            merged[key] = EXT_FREQUENCY
            ext_kept += 1

    entries = sorted(
        ((word, pinyin, freq) for (word, pinyin), freq in merged.items()),
        key=lambda item: (item[1], -item[2], item[0]),
    )
    print(
        f"curated modern dict: {len(entries):,} entries "
        f"(base={base_kept:,}, ext_added={ext_kept:,}, version={data_version})"
    )
    return data_version, entries


def write_tsv(path: Path, entries: list[tuple[str, str, int]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as fh:
        fh.write("# 雾凇现代常用词（iDvel/rime-ice base + ext 精选）\n")
        for word, pinyin, freq in entries:
            fh.write(f"{word}\t{pinyin}\t{freq}\n")


def pack_qj(tsv_path: Path, output: Path, data_version: str) -> None:
    with tempfile.TemporaryDirectory(prefix="hspinput-modern-") as tmp:
        tmp_dir = Path(tmp)
        cmd = [
            "cargo",
            "run",
            "--release",
            "--locked",
            "-p",
            "qingjian-dict-convert",
            "--",
            "--out-dir",
            str(tmp_dir),
            "pack",
            "dict",
            "--input",
            str(tsv_path),
            "--name",
            "雾凇现代常用词",
            "--license",
            "GPL-3.0-only",
            "--attribution",
            "iDvel/rime-ice",
            "--source",
            "https://github.com/iDvel/rime-ice",
            "--data-version",
            data_version,
            "--description",
            "精选现代高频词与新词热词（源自雾凇拼音 base + ext）",
        ]
        print("running:", " ".join(cmd))
        subprocess.run(cmd, cwd=ROOT, check=True)
        packed = tmp_dir / "dict.qj"
        if not packed.is_file():
            sys.exit(f"expected packed dictionary at {packed}")
        output.parent.mkdir(parents=True, exist_ok=True)
        partial = output.with_suffix(output.suffix + ".part")
        shutil.copy2(packed, partial)
        partial.replace(output)
        print(f"wrote {output.relative_to(ROOT)} ({output.stat().st_size:,} bytes)")


def main() -> None:
    parser = argparse.ArgumentParser(description="Build curated modern.qj from iDvel/rime-ice")
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--tsv-only", type=Path, default=None)
    parser.add_argument("--force", action="store_true")
    args = parser.parse_args()

    output = args.output if args.output.is_absolute() else ROOT / args.output
    if not args.force and args.tsv_only is None and output.is_file() and output.stat().st_size > 1_000_000:
        print(f"{output.relative_to(ROOT)} already exists ({output.stat().st_size:,} bytes); skipping")
        return

    base_path = fetch_file(*SOURCES[0])
    ext_path = fetch_file(*SOURCES[1])
    data_version, entries = build_entries(base_path, ext_path)

    if args.tsv_only is not None:
        write_tsv(args.tsv_only, entries)
        print(f"wrote TSV to {args.tsv_only} ({args.tsv_only.stat().st_size:,} bytes)")
        return

    with tempfile.TemporaryDirectory(prefix="hspinput-modern-tsv-") as tmp:
        tsv = Path(tmp) / "modern.tsv"
        write_tsv(tsv, entries)
        pack_qj(tsv, output, data_version)


if __name__ == "__main__":
    main()
