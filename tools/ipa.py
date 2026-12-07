# -*- coding: utf-8 -*-
"""ARPAbet → IPA（英式·DJ 风格，非儿化）。

中考考纲手册用的是英式音标，这里按英式输出：
- 长元音补 ː（iː / uː / ɑː / ɔː / ɜː）
- 词尾 r 不发音（card → /kɑːd/），只有后面跟元音才保留（far away 的连读）
- 重音 ˈ / 次重音 ˌ 放在音节起点，而不是元音前
"""
import gzip
import re
from pathlib import Path

# ARPAbet → (IPA, 是否元音)
MAP = {
    "AA": ("ɒ", True), "AE": ("æ", True), "AH": ("ʌ", True), "AO": ("ɔː", True),
    "AW": ("aʊ", True), "AY": ("aɪ", True), "EH": ("e", True), "ER": ("ɜː", True),
    "EY": ("eɪ", True), "IH": ("ɪ", True), "IY": ("iː", True), "OW": ("əʊ", True),
    "OY": ("ɔɪ", True), "UH": ("ʊ", True), "UW": ("uː", True),
    "B": ("b", False), "CH": ("tʃ", False), "D": ("d", False), "DH": ("ð", False),
    "F": ("f", False), "G": ("ɡ", False), "HH": ("h", False), "JH": ("dʒ", False),
    "K": ("k", False), "L": ("l", False), "M": ("m", False), "N": ("n", False),
    "NG": ("ŋ", False), "P": ("p", False), "R": ("r", False), "S": ("s", False),
    "SH": ("ʃ", False), "T": ("t", False), "TH": ("θ", False), "V": ("v", False),
    "W": ("w", False), "Y": ("j", False), "Z": ("z", False), "ZH": ("ʒ", False),
}

CMU_PATH = Path(__file__).resolve().parent / "data" / "cmudict.dict.gz"

# 英语里合法的「音节首」两辅音组合。判断重音落点时用它来决定往前吃几个辅音：
# (k,t) 不合法 → activity 的 k 留给前一个音节。
VALID_ONSET_PAIRS = {
    ("p", "l"), ("p", "r"), ("p", "j"), ("b", "l"), ("b", "r"), ("b", "j"),
    ("t", "r"), ("t", "w"), ("t", "j"), ("d", "r"), ("d", "w"), ("d", "j"),
    ("k", "l"), ("k", "r"), ("k", "w"), ("k", "j"), ("ɡ", "l"), ("ɡ", "r"), ("ɡ", "w"),
    ("f", "l"), ("f", "r"), ("f", "j"), ("v", "j"), ("θ", "r"), ("θ", "w"), ("ʃ", "r"),
    ("m", "j"), ("n", "j"), ("h", "j"), ("s", "p"), ("s", "t"), ("s", "k"),
    ("s", "m"), ("s", "n"), ("s", "l"), ("s", "w"), ("s", "j"), ("s", "f"),
}

# BATH 分化：这些词英式读 ɑː，美式（CMU）读 æ。
# 中考考纲手册用英式，所以把这些词里的 æ 换回 ɑː。
BATH_WORDS = {
    "after", "afternoon", "answer", "ask", "aunt", "bath", "bathroom", "can't", "cast",
    "chance", "class", "classroom", "dance", "demand", "example", "fast", "father",
    "France", "glass", "grass", "half", "last", "laugh", "mask", "pass", "past",
    "path", "plant", "rather", "sample", "task", "grant", "advance", "banana",
}


class Cmudict:
    def __init__(self, path: Path = CMU_PATH):
        self.table = {}
        if not path.exists():
            return
        opener = gzip.open if path.suffix == ".gz" else open
        with opener(path, "rt", encoding="utf-8", errors="replace") as f:
            for line in f:
                line = line.replace("’", "'").strip()
                if not line or line.startswith(";;;"):
                    continue
                parts = line.split()
                if len(parts) < 2:
                    continue
                word = parts[0]
                # "word(2)" 是异读，只留第一读
                if word.endswith(")") and "(" in word:
                    continue
                word = re.sub(r"\(\d+\)$", "", word).lower()
                self.table.setdefault(word, parts[1:])

    def __len__(self):
        return len(self.table)

    def ipa(self, word: str) -> str:
        phones = self.table.get(word.lower().strip())
        if not phones:
            return ""
        segs = []          # [(ipa, is_vowel, stress, original_phone)]
        for ph in phones:
            m = re.match(r"([A-Z]+)([0-2])?$", ph)
            if not m:
                continue
            base = m.group(1)
            stress = int(m.group(2)) if m.group(2) else 0
            if base not in MAP:
                continue
            ipa, is_vowel = MAP[base]
            segs.append({"ipa": ipa, "v": is_vowel, "s": stress if is_vowel else 0,
                         "src": base})
        if not segs:
            return ""
        # 词尾 -ty / -y 的次重音是 CMU 的标注习惯（ability、activity），
        # 传统词典不标，而且会读成 -tiː。这里把末尾那个次重音降为普通 i。
        if word.lower().endswith(("y", "ies")):
            for seg in reversed(segs):
                if seg["v"]:
                    if seg["s"] == 2 and seg["src"] == "IY":
                        seg["s"] = 0
                        seg["ipa"] = "i"
                    break
        # AH0 弱读成 ə；IY0/UW0/ER0 同理去掉长音
        for seg in segs:
            if seg["s"] != 0:
                continue
            if seg["src"] == "AH":
                seg["ipa"] = "ə"
            elif seg["src"] == "IY":
                seg["ipa"] = "i"
            elif seg["src"] == "UW":
                seg["ipa"] = "u"
            elif seg["src"] == "ER":
                seg["ipa"] = "ə"
        # AA 在英式里分两种：后面跟 r 的是 ɑː（car/heart），其余是 ɒ（hot/box）
        for i, seg in enumerate(segs):
            if seg["src"] == "AA":
                nxt = segs[i + 1] if i + 1 < len(segs) else None
                if nxt is not None and nxt["src"] == "R":
                    seg["ipa"] = "ɑː"
        # 非儿化：r 后面不是元音就不发音
        out = []
        for i, seg in enumerate(segs):
            if seg["src"] == "R":
                nxt = segs[i + 1] if i + 1 < len(segs) else None
                if nxt is None or not nxt["v"]:
                    continue
            out.append(seg)
        # 重音标记放到音节起点：往前吃辅音，但只吃合法的音节首辅音簇。
        # 靠这条规则，activity 是 /ækˈtɪvəti/ 而不是 /ˈæktɪvəti/ 或 /æˈktɪvəti/，
        # computer 是 /kəmˈpjuːtə/ 而不是 /kəˈmpjuːtə/。
        marks = {}
        for i, seg in enumerate(out):
            if seg["s"] not in (1, 2):
                continue
            j = i - 1
            taken: list[str] = []
            while j >= 0 and not out[j]["v"]:
                ch = out[j]["ipa"]
                if taken and (ch, taken[0]) not in VALID_ONSET_PAIRS:
                    # 再往前就不是同一个音节了（例如 activity 的 k 属于前一个音节）
                    break
                taken.insert(0, ch)
                j -= 1
            j += 1
            marks.setdefault(j, "")
            marks[j] += "ˈ" if seg["s"] == 1 else "ˌ"
        text = "".join(marks.get(i, "") + seg["ipa"] for i, seg in enumerate(out))
        if word.lower().strip() in BATH_WORDS:
            text = text.replace("æ", "ɑː").replace("ɒ", "ɑː")
        return f"/{text}/"


def from_ocr(raw: str) -> str:
    """CMU 里查不到时，用 OCR 音标兜底（已知粗糙，标 _raw 用）。"""
    if not raw:
        return ""
    s = raw.strip().strip("/")
    s = re.sub(r"[‘’ʼ`´\"]", "ˈ", s)
    s = s.replace("3", "ʒ").replace("J", "ʃ").replace("^", "ʌ").replace(":", "ː")
    s = re.sub(r"\s+", "", s)
    return f"/{s}/" if s else ""
