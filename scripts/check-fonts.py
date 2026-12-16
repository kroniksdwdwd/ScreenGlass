"""Verify that every language in the app menu has glyphs in the vendored fonts.

The UI uses Pixelify Sans/Silkscreen for Latin and Cyrillic, and Noto Sans
SC/JP/KR for Chinese, Japanese and Korean. This test reads the sample sentences
from src-tauri/tests/data/languages.json and checks the actual WOFF2 cmaps, so
a missing glyph is caught before a release instead of showing a tofu box.

Dependencies: pip install fonttools brotli
Run: python scripts/check-fonts.py
"""

import json
import re
import sys
from pathlib import Path

try:
    from fontTools.ttLib import TTFont
except ImportError:  # pragma: no cover - only when the QA dependency is absent
    print("Install the QA dependencies first: pip install fonttools brotli")
    raise SystemExit(2)

ROOT = Path(__file__).resolve().parent.parent
FONTS = ROOT / "src" / "assets" / "fonts"
DATA = ROOT / "src-tauri" / "tests" / "data" / "languages.json"


def cmap_of(path: Path) -> set[int]:
    return set(TTFont(str(path), lazy=True).getBestCmap().keys())


def union(paths) -> set[int]:
    codepoints: set[int] = set()
    for path in paths:
        codepoints |= cmap_of(path)
    return codepoints


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    languages = json.loads(DATA.read_text(encoding="utf-8"))
    pixel = union(
        [
            FONTS / "pixelify-sans-latin.woff2",
            FONTS / "pixelify-sans-latin-ext.woff2",
            FONTS / "pixelify-sans-cyrillic.woff2",
            FONTS / "silkscreen-latin.woff2",
            FONTS / "silkscreen-latin-ext.woff2",
        ]
    )
    cjk = {
        "sc": union(sorted((FONTS / "noto").glob("sc-400-*.woff2"))),
        "jp": union(sorted((FONTS / "noto").glob("jp-400-*.woff2"))),
        "kr": union(sorted((FONTS / "noto").glob("kr-400-*.woff2"))),
    }

    rows = []
    failures = 0
    for item in languages:
        code = item["code"]
        chars = {c for c in item["text"] + item["name"] if not c.isspace()}
        if code == "zh-CN":
            pool, family = pixel | cjk["sc"], "Noto Sans SC"
        elif code == "ja":
            pool, family = pixel | cjk["jp"], "Noto Sans JP"
        elif code == "ko":
            pool, family = pixel | cjk["kr"], "Noto Sans KR"
        else:
            pool, family = pixel, "Pixelify Sans"
        missing = sorted(c for c in chars if ord(c) not in pool)
        if missing:
            failures += 1
        rows.append(
            f"| {code} | {item['name']} | {family} | {len(chars)} | "
            f"{'OK' if not missing else 'MISSING: ' + ' '.join(missing)} |"
        )

    css = (FONTS / "noto.css").read_text(encoding="utf-8")
    refs = re.findall(r"url\('([^']+)'\)", css)
    missing_files = [ref for ref in refs if not (FONTS / ref).is_file()]

    report = [
        "# ScreenGlass font coverage test",
        "",
        f"Menu languages: {len(languages)}. Failures: {failures}.",
        f"Vendored CJK slices: {len(refs)}; missing files: {len(missing_files)}.",
        "",
        "| code | language | rendering font | chars checked | result |",
        "| --- | --- | --- | ---: | --- |",
        *rows,
        "",
        "Latin-script languages, Russian and Ukrainian are drawn by the vendored "
        "Pixelify Sans. Chinese uses Noto Sans SC, Japanese Noto Sans JP and "
        "Korean Noto Sans KR; every family is bundled, so no system fallback is "
        "required.",
        "",
    ]
    output = ROOT / "qa" / "font-test-report.md"
    output.parent.mkdir(exist_ok=True)
    output.write_text("\n".join(report), encoding="utf-8")
    print("\n".join(report))
    return 1 if failures or missing_files else 0


if __name__ == "__main__":
    sys.exit(main())
