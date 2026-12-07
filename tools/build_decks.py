#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""把《2024 上海市初中英语考纲词汇用法手册》的 OCR 提取结果做成 App 用的词库。

输入：..\\2024上海市初中英语考纲词汇用法手册_OCR提取.xlsx
输出：public/data/index.json
      public/data/words/<L>.json   每个首字母一个文件
      public/data/phrases/<L>.json
      docs/proofread-sample.md     抽样核对清单（30 条）

按决策 D3 只保留：单词、音标、词性、中文释义、例句(英中)、常考星标、页码。
按决策 D8 用首字母分组。
按决策 D10 做自动清洗。
"""
import json
import re
import sys
from pathlib import Path

import openpyxl

sys.path.insert(0, str(Path(__file__).resolve().parent))
from ipa import Cmudict, from_ocr  # noqa: E402

CMU = Cmudict()
FIXUPS = json.loads((Path(__file__).resolve().parent / "fixups.json").read_text(encoding="utf-8"))
FIXUPS.pop("_说明", None)

# OCR 把字母认成数字：夹在字母之间的 0/1 一定是 o/l
DIGIT_FIX = [(re.compile(r"(?<=[a-z])0(?=[a-z])", re.I), "o"),
             (re.compile(r"(?<=[a-z])1(?=[a-z])", re.I), "l")]


def undigit(w: str) -> str:
    for pat, rep in DIGIT_FIX:
        w = pat.sub(rep, w)
    return w

ROOT = Path(__file__).resolve().parent.parent
XLSX = ROOT.parent / "2024上海市初中英语考纲词汇用法手册_OCR提取.xlsx"
OUT = ROOT / "data"
DOCS = ROOT / "docs"

# ---------------------------------------------------------------- 清洗

FULLWIDTH = str.maketrans({"（": "(", "）": ")", "，": ",", "。": ".", "；": ";",
                           "：": ":", "！": "!", "？": "?", "　": " "})


def clean_text(s: str) -> str:
    if not s:
        return ""
    s = s.replace("\u00a0", " ").replace("\r", "")
    s = re.sub(r"[ \t]+", " ", s)
    s = re.sub(r"\n{3,}", "\n\n", s)
    return s.strip()


def clean_meaning(s: str) -> str:
    """释义：统一分号、去多余空格、去掉 OCR 残留的序号。"""
    s = clean_text(s).replace(";", "；")
    s = re.sub(r"^[0-9]+[.。、]\s*", "", s)
    s = re.sub(r"\s*；\s*", "；", s)
    return s.strip("； ")


IPA_OK = set("abcdefghijklmnopqrstuvwxyzæɑɒɔəɜɪʊʌθðʃʒŋːˈˌ()")


def _tidy_ipa(s: str) -> str:
    """只保留 IPA 会出现的字符；OCR 噪声（引号、点号、全角）一律扔掉。"""
    s = s.replace("／", "/").replace("、", "")
    s = re.sub(r"[\"'‘’ʼ`´“”]", "ˈ", s)
    s = re.sub(r"[^a-zA-Zæɑɒɔəɜɪʊʌθðʃʒŋːˈˌ()/]", "", s)
    s = s.replace("3", "ʒ")          # 音标里不会出现阿拉伯数字，3 必是 ʒ 的 OCR 错
    s = re.sub(r"ˈ+", "ˈ", s)
    return s


def clean_phonetic(raw: str, orig_first_line: str = "") -> str:
    """音标优先从「原文摘录」首行捞（那里保留了 /.../ 和重音符），
    捞不到再退回「音标」列。统一成 /.../ 形式。"""
    cand = ""
    line = _tidy_ipa(orig_first_line or "")
    m = re.search(r"/([^/]{1,40})/", line)
    if m:
        cand = m.group(1)
    if not cand:
        cand = _tidy_ipa(raw or "")
    cand = re.sub(r"\s+", "", cand).strip("/")
    if not cand:
        return ""
    return f"/{cand}/"


def clean_word(s: str) -> str:
    s = clean_text(s)
    s = s.strip("／/ ")
    return s


def split_examples(en: str, zh: str):
    """例句列里是多句用 \\n 分隔、中英一一对应。"""
    en_lines = [clean_text(x) for x in (en or "").split("\n") if clean_text(x)]
    zh_lines = [clean_text(x) for x in (zh or "").split("\n") if clean_text(x)]
    out = []
    for i, e in enumerate(en_lines):
        z = zh_lines[i] if i < len(zh_lines) else ""
        out.append({"en": e, "zh": z})
    return out


def letter_of(word: str) -> str:
    m = re.match(r"[A-Za-z]", word or "")
    return m.group(0).upper() if m else ""


# ---------------------------------------------------------------- 产出

def build(kind: str, sheet: str, word_col: str, index_key: str):
    wb = openpyxl.load_workbook(XLSX, read_only=True, data_only=True)
    ws = wb[sheet]
    rows = ws.iter_rows(values_only=True)
    hdr = [str(c) for c in next(rows)]
    idx = {name: i for i, name in enumerate(hdr)}

    def cell(row, name):
        i = idx.get(name)
        if i is None or i >= len(row) or row[i] is None:
            return ""
        return str(row[i])

    items = []
    no_stress = 0
    no_ipa = 0
    fallback = 0
    for row in rows:
        raw_w = clean_word(cell(row, word_col))
        if not raw_w:
            continue
        w = raw_w
        lookup = undigit(raw_w)
        ipa_override = ""
        fx = FIXUPS.get(raw_w) or FIXUPS.get(raw_w.lower())
        if fx:
            lookup = fx.get("w", lookup)
            ipa_override = fx.get("ipa", "")
            w = fx.get("label", raw_w)

        # 音标优先用 CMU 词典转 IPA（准），查不到才退回 OCR 音标（脏）
        if ipa_override:
            ph_clean, src = ipa_override, "fixup"
        else:
            ph_clean = CMU.ipa(lookup)
            src = "cmu"
        if not ph_clean:
            ph_clean = from_ocr(_tidy_ipa(cell(row, "音标")))
            src = "ocr"
        if not ph_clean:
            no_ipa += 1
            src = "none"
        elif src == "ocr":
            fallback += 1
        item = {
            "i": int(cell(row, "序号") or 0) or len(items) + 1,
            "w": w,
            "p": ph_clean,
            "ps": src,
            "pos": clean_text(cell(row, "词性")),
            "m": clean_meaning(cell(row, "中文释义")),
            "star": "★" in cell(row, "常考"),
            "pg": int(cell(row, "页码") or 0),
            "ex": split_examples(cell(row, "例句(英)"), cell(row, "例句(汉)")),
        }
        items.append({"L": letter_of(w), **item})

    # 按首字母分桶
    groups = {}
    for it in items:
        groups.setdefault(it.pop("L"), []).append(it)

    deck_dir = OUT / kind
    deck_dir.mkdir(parents=True, exist_ok=True)
    for old in deck_dir.glob("*.json"):
        old.unlink()

    manifest = []
    for L in sorted(groups):
        items_l = groups[L]
        items_l.sort(key=lambda x: (x["w"].lower(), x["i"]))
        path = deck_dir / f"{L}.json"
        path.write_text(json.dumps(items_l, ensure_ascii=False, separators=(",", ":")),
                        encoding="utf-8")
        manifest.append({"key": L, "count": len(items_l),
                         "file": f"data/{kind}/{L}.json", "bytes": path.stat().st_size})

    print(f"{kind}: {len(items)} 条, {len(manifest)} 个字母文件, "
          f"总 {sum(m['bytes'] for m in manifest)/1024:.0f} KB, CMU命中 {len(items)-fallback}, OCR兜底 {fallback}, 无音标 {no_ipa}")
    return {"id": index_key, "count": len(items), "groups": manifest}, items


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    words_meta, words = build("words", "考纲单词", "单词", "words")
    phrases_meta, phrases = build("phrases", "考纲词组", "词组", "phrases")

    index = {
        "version": 1,
        "generatedAt": "2026-12-07",
        "source": "2024 上海市初中英语考纲词汇用法手册",
        "decks": [
            {"id": "words", "name": "考纲单词", "short": "单词",
             "count": words_meta["count"], "groups": words_meta["groups"]},
            {"id": "phrases", "name": "考纲词组", "short": "词组",
             "count": phrases_meta["count"], "groups": phrases_meta["groups"]},
        ],
    }
    (OUT / "index.json").write_text(json.dumps(index, ensure_ascii=False, indent=1),
                                    encoding="utf-8")

    # 抽样核对清单：每 60 条取 1 条，最多 30 条
    DOCS.mkdir(parents=True, exist_ok=True)
    step = max(1, len(words) // 30)
    sample = words[::step][:30]
    lines = ["# 词库抽样核对（30 条）", "",
             "对着 PDF 原页核一遍：音标是否准、释义有没有串行、例句中英文是否对得上。",
             "发现错的记下行号，回来改 `tools/build_decks.py` 的清洗规则或直接改 `tools/fixups.json`。", "",
             "| # | 单词 | 音标 | 词性 | 释义 | 例句(英) | 页码 |", "|---|---|---|---|---|---|---|"]
    for w in sample:
        ex = w["ex"][0]["en"] if w["ex"] else ""
        lines.append(f"| {w['i']} | {w['w']} | {w['p']} | {w['pos']} | {w['m']} | {ex[:60]} | {w['pg']} |")
    (DOCS / "proofread-sample.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"抽样清单: docs/proofread-sample.md ({len(sample)} 条)")


if __name__ == "__main__":
    main()
