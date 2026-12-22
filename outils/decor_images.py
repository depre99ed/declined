"""Prépare les images dessinées des décorations : recadrage, transparence, trou des cadres, WebP.

    python outils/decor_images.py <source.png> <genre> <collection> <identifiant> [hauteur du cadrage, 0 à 1]

genre : banner, avatar_frame, nameplate, profile_effect. Écrit app/ui/src/lib/decor/img/<collection>/<identifiant>.webp
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

TAILLE = {"banner": (1440, 720), "avatar_frame": (640, 640), "nameplate": (1280, 320), "profile_effect": (680, 1200)}


def detourer(im: Image.Image) -> Image.Image:
    """Fond vert uni → transparence, en retirant le vert qui bave sur les bords. Une image déjà transparente est gardée."""
    im = im.convert("RGBA")
    a = np.asarray(im).astype(np.float32)
    if (a[..., 3] < 20).mean() > 0.15:
        return im
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    exces = g - np.maximum(r, b)
    alpha = np.clip(1 - (exces - 25) / 95, 0, 1)
    a[..., 1] = np.minimum(g, np.maximum(r, b) + 6)  # plus aucun reflet vert
    a[..., 3] = alpha * 255
    return Image.fromarray(a.astype(np.uint8), "RGBA")


def remplir(im: Image.Image, w: int, h: int, cy: float = 0.5) -> Image.Image:
    k = max(w / im.width, h / im.height)
    im = im.resize((round(im.width * k), round(im.height * k)), Image.Resampling.LANCZOS)
    x, y = (im.width - w) // 2, round((im.height - h) * cy)
    return im.crop((x, y, x + w, y + h))


def trou(im: Image.Image) -> Image.Image:
    """Un objet peut mordre sur l'avatar (une main, un croc) ; le milieu du visage, lui, reste toujours libre."""
    w = im.width
    m = Image.new("L", (w * 2, w * 2), 255)
    r = w * 2 * 0.375 * 0.6
    ImageDraw.Draw(m).ellipse((w - r, w - r, w + r, w + r), fill=0)
    m = m.resize((w, w), Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur(1.2))
    a = np.asarray(im).copy()
    a[..., 3] = (a[..., 3].astype(np.float32) * np.asarray(m) / 255).astype(np.uint8)
    return Image.fromarray(a, "RGBA")


def preparer(source: str, genre: str, collection: str, ident: str, cy: float = 0.5) -> Path:
    im = Image.open(source)
    w, h = TAILLE[genre]
    if genre in ("banner", "nameplate"):
        im = remplir(im.convert("RGB"), w, h, cy)
    else:
        im = detourer(im)
        # Un effet vit sur les bords : on le resserre un peu plutôt que de les couper.
        im = im.resize((w, h), Image.Resampling.LANCZOS) if genre == "profile_effect" else remplir(im, w, h)
        if genre == "avatar_frame":
            im = trou(im)
    sortie = Path(__file__).resolve().parent.parent / "app/ui/src/lib/decor/img" / collection / f"{ident}.webp"
    sortie.parent.mkdir(parents=True, exist_ok=True)
    im.save(sortie, "WEBP", quality=84, method=6, alpha_quality=90)
    return sortie


if __name__ == "__main__":
    p = preparer(*sys.argv[1:5], float(sys.argv[5]) if len(sys.argv) > 5 else 0.5)
    print(p.name, p.stat().st_size // 1024, "Kio")
