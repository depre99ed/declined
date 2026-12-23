"""Vérifie que l'interface, le contrat et le moteur disent la même chose.

1. chaque méthode de backend.ts existe dans App::dispatch (ou dans la coque) ;
2. chaque méthode est appelée quelque part dans l'interface ;
3. chaque réglage de types.ts existe dans model.rs, est modifiable ET lu quelque part ;
4. les trois préréglages ont les mêmes valeurs des deux côtés.
"""
import json
import re
import sys
from pathlib import Path

R = Path(__file__).resolve().parent.parent
UI = R / "app/ui/src"
back = (UI / "lib/api/backend.ts").read_text("utf-8")
types = (UI / "lib/api/types.ts").read_text("utf-8")
rust = (R / "crates/declined-core/src/app.rs").read_text("utf-8")
model = (R / "crates/declined-core/src/model.rs").read_text("utf-8")
shell = (UI / "lib/api/tauri.ts").read_text("utf-8")
code = {p: p.read_text("utf-8") for p in UI.rglob("*") if p.suffix in (".ts", ".svelte") and "api" not in p.parts}
core_rs = "\n".join(p.read_text("utf-8") for p in (R / "crates/declined-core/src").rglob("*.rs") if p.name not in ("model.rs", "tests.rs"))

methods = re.findall(r"^  (\w+)\(", back, re.M)
arms = set(re.findall(r'"(\w+)"', rust))
special = set(re.findall(r"^  (?:async )?(\w+)[:(]", shell, re.M)) | {"openExternal"}
bad = 0
for m in methods:
    if m not in arms and m not in special:
        print(f"MOTEUR     {m} : absente"); bad += 1
    if not any(re.search(rf"\b{m}\b", t) for t in code.values()):
        print(f"INTERFACE  {m} : jamais appelée"); bad += 1

block = types[types.index("export interface Settings {"):]
fields = re.findall(r"^  (\w+)\??:", block[: block.index("\n}")], re.M)
snake = lambda s: re.sub(r"([A-Z])", lambda m: "_" + m.group(1).lower(), s)
explained = (UI / "lib/components/settings/allSettings.ts").read_text("utf-8")
for f in fields:
    if f"pub {snake(f)}:" not in model:
        print(f"RÉGLAGE    {f} : absent du moteur"); bad += 1
    uses = [p for p, t in code.items() if re.search(rf"\b{f}\b", t)]
    in_pages = any("settings" in p.parts for p in uses)
    effect = any("settings" not in p.parts for p in uses) or len(re.findall(rf"\.{snake(f)}\b", core_rs)) > 0
    if f"  {f}:" not in explained:
        print(f"RÉGLAGE    {f} : sans explication dans « Tous les réglages »"); bad += 1
    if not in_pages and f not in ("relays", "callVolumes", "recentEmojis"):
        print(f"RÉGLAGE    {f} : pas dans les paramètres"); bad += 1
    if not effect:
        print(f"RÉGLAGE    {f} : sans effet"); bad += 1
guard = (R / "crates/declined-core/src/guard.rs").read_text("utf-8")
rust_presets = {n: json.loads(b) for n, b in re.findall(r'"(\w+)" => json!\((\{.*?\})\)', guard, re.S)}
ts = (UI / "lib/privacy/presets.ts").read_text("utf-8")
ts_presets = {}
for n, b in re.findall(r"^const (\w+): PresetValues = (\{.*?^\});", ts, re.S | re.M):
    b = re.sub(r"//.*", "", b)
    base = {k: v for ref in re.findall(r"\.\.\.(\w+),", b) for k, v in ts_presets[ref].items()}
    b = re.sub(r"\.\.\.\w+,", "", b)
    b = re.sub(r"^\s*(\w+):", r'"\1":', b, flags=re.M)
    b = re.sub(r": ([\d_ *]+),", lambda m: f": {eval(m.group(1))},", b)
    ts_presets[n] = {**base, **json.loads(re.sub(r",\s*\}", "}", b))}
for n, want in rust_presets.items():
    have = ts_presets.get(n, {})
    for k in sorted(want.keys() | have.keys()):
        if want.get(k, "?") != have.get(k, "?"):
            print(f"PRÉRÉGLAGE {n}.{k} : {want.get(k, 'absent')} (moteur) ≠ {have.get(k, 'absent')} (interface)"); bad += 1
if len(rust_presets) != 3:
    print("PRÉRÉGLAGE lecture de guard.rs impossible"); bad += 1
print(f"{len(methods)} commandes, {len(fields)} réglages, {bad} écart(s)")
sys.exit(bool(bad))
