"""Fabrique toutes les images du logo à partir d'un seul tracé.

    python outils/logo.py

Écrit logo/*.svg, les icônes de l'appli et le composant Logo.svelte lit le même tracé (à recopier s'il change).
"""
import struct, io
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw

R = Path(__file__).resolve().parent.parent
W, H = 753, 743
BLEU, NOIR = "#5B8DEF", "#0B0C0E"
# Icônes au choix : (dessin, fond). Mêmes couleurs dans app/ui/src/lib/util/appIcons.ts et values/colors.xml.
CHOIX = {"bleu": (BLEU, NOIR), "blanc": ("#F2F3F5", NOIR), "clair": (NOIR, "#F2F3F5"), "rouge": ("#D8434A", NOIR), "vert": ("#4DB380", NOIR)}
CORPS = "M0 22C0 9.8 9.8 0 22 0H438C588 0 753 141 753 358C753 524 654 685 547 685C489 685 473 647 414 647C336 647 322 743 246 743C182 743 164 684 98 684C64 684 34 703 17 719C9 727 0 722 0 711Z"
YEUX = [(364, 181, 110, 235), (545, 181, 110, 235)]
OEIL = "".join(f"M{x} {y+w//2}a{w//2} {w//2} 0 0 1 {w} 0v{h-w}a{w//2} {w//2} 0 0 1 -{w} 0z" for x, y, w, h in YEUX)

def points():
    import re
    out, cur, t = [], np.zeros(2), np.linspace(0, 1, 120)[:, None]
    for c, a in re.findall(r"([MCHZ])([^MCHZ]*)", CORPS):
        n = [float(v) for v in re.findall(r"-?[\d.]+", a)]
        if c == "M": cur = np.array(n)
        elif c == "H": cur = np.array([n[0], cur[1]])
        elif c == "C":
            b, d, e = (np.array(n[i:i+2]) for i in (0, 2, 4))
            out += list((1-t)**3*cur + 3*(1-t)**2*t*b + 3*(1-t)*t**2*d + t**3*e); cur = e; continue
        else: continue
        out.append(cur)
    return np.array(out)

def rendu(px, part, fond=True, rayon=0.225, encre=BLEU, papier=NOIR):
    """`part` : place du symbole dans le carré."""
    s = 8 if px >= 256 else 16
    n = px * s
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
    if fond: d.rounded_rectangle((0, 0, n - 1, n - 1), n * rayon, fill=papier)
    k = n * part / W; o = np.array([(n - W * k) / 2, (n - H * k) / 2 ])
    d.polygon([tuple(p) for p in points() * k + o], fill=encre)
    vide = papier if fond else (0, 0, 0, 0)
    for x, y, w, h in YEUX:
        a = np.array([x, y]) * k + o; b = np.array([x + w, y + h]) * k + o
        d.rounded_rectangle((*a, *b), w * k / 2, fill=vide)
    return im.resize((px, px), Image.LANCZOS)

def ico(p, tailles):
    # Plus l'icône est petite, plus le symbole occupe de place.
    png = []
    for t in tailles:
        b = io.BytesIO(); rendu(t, 0.86 if t <= 24 else 0.76 if t <= 48 else 0.64).save(b, "PNG"); png.append(b.getvalue())
    pos, tete = 6 + 16 * len(tailles), b""
    for t, b in zip(tailles, png):
        tete += struct.pack("<BBBBHHII", t % 256, t % 256, 0, 0, 1, 32, len(b), pos); pos += len(b)
    p.write_bytes(struct.pack("<HHH", 0, 1, len(tailles)) + tete + b"".join(png))

if __name__ == "__main__":
    L = R / "logo"; L.mkdir(exist_ok=True)
    sym = f'<path fill="{BLEU}" fill-rule="evenodd" d="{CORPS}{OEIL}"/>'
    (L / "declined.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}">{sym}</svg>\n', "utf-8")
    (L / "declined-icone.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><rect width="1024" height="1024" rx="230" fill="{NOIR}"/><g transform="translate(184.3 188.7) scale(.8703)">{sym}</g></svg>\n', "utf-8")
    rendu(1024, 0.64).save(L / "declined-icone.png"); rendu(1024, 0.9, fond=False).save(L / "declined.png")
    I = R / "app/src-tauri/icons"; rendu(512, 0.64).save(I / "icon.png"); ico(I / "icon.ico", [16, 20, 24, 32, 40, 48, 64, 128, 256])
    rendu(32, 0.94, fond=False).save(I / "tray.png")
    C = I / "choix"; C.mkdir(exist_ok=True)
    A = R / "app/src-tauri/gen/android/app/src/main/res"; base = (A / "drawable/ic_launcher_foreground.xml").read_text("utf-8")
    for nom, (encre, papier) in CHOIX.items():
        rendu(64, 0.76, encre=encre, papier=papier).save(C / f"{nom}.png")
        # Près de l'horloge, sans fond : un dessin noir y serait invisible.
        rendu(32, 0.94, fond=False, encre="#F2F3F5" if nom == "clair" else encre).save(C / f"{nom}-horloge.png")
        if nom == "bleu": continue
        (A / f"drawable/ic_dessin_{nom}.xml").write_text(base.replace("@color/logo", encre), "utf-8", newline="\n")
        (A / f"mipmap-anydpi/ic_launcher_{nom}.xml").write_text(f"""<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/{'papier_clair' if papier != NOIR else 'logo_fond'}" />
    <foreground android:drawable="@drawable/ic_dessin_{nom}" />
    <monochrome android:drawable="@drawable/ic_launcher_mono" />
</adaptive-icon>
""", "utf-8", newline="\n")
    print(f'<path fill="currentColor" fill-rule="evenodd" d="{CORPS}{OEIL}" />')
