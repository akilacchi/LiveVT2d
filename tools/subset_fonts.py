"""Genera las fuentes recortadas (Noto Sans CJK, licencia OFL) que lleva el programa.

Uso: python3 tools/subset_fonts.py /ruta/NotoSansCJK-Regular.ttc
Necesita fonttools. Incluye los caracteres de src/idiomas.tsv más los más comunes de
cada idioma; si añades traducciones con caracteres nuevos, vuelve a ejecutarlo.
"""
import sys, os
from fontTools import subset
from fontTools.ttLib import TTFont

src = sys.argv[1]
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
rows = [l.rstrip("\n").split("|") for l in open(os.path.join(root, "src", "idiomas.tsv"), encoding="utf8") if l.strip()]
names = "日本語中文한국어"

def codec_chars(codec, ranges):
    out = set()
    for hi in ranges:
        for lo in range(0xA1, 0xFF):
            try:
                out.add(bytes([hi, lo]).decode(codec))
            except UnicodeDecodeError:
                pass
    return out

ascii_ = {chr(c) for c in range(0x20, 0x7F)}
punct = set("、。・「」『』〜～…—–“”‘’()（）：；！？，．％＋－＝／→←↔·«»")
kana = {chr(c) for c in list(range(0x3041, 0x3097)) + list(range(0x30A1, 0x30FB)) + [0x30FC]}
sets = {
    # (número de la cara en el .ttc, columna del tsv, caracteres comunes)
    "JP": (0, 2, kana | codec_chars("shift_jis", range(0x88, 0x99))),
    "SC": (2, 3, codec_chars("gb2312", range(0xB0, 0xD8))),
    "KR": (1, 4, codec_chars("euc-kr", range(0xB0, 0xC9))),
}
os.makedirs(os.path.join(root, "assets", "fonts"), exist_ok=True)
for tag, (number, col, common) in sets.items():
    chars = set(names) | ascii_ | punct | common
    for r in rows:
        chars |= set(r[col])
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    font = TTFont(src, fontNumber=number)
    sub = subset.Subsetter(options)
    sub.populate(text="".join(sorted(chars)))
    sub.subset(font)
    out = os.path.join(root, "assets", "fonts", f"NotoSansCJK-{tag}-recortada.otf")
    font.save(out)
    print(tag, len(chars), os.path.getsize(out) // 1024, "KB")
