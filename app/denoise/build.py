"""Reconstruit le moteur livré avec l'appli : app/ui/src/lib/call/denoise/engine/{declined_denoise.wasm, strong.bin}.

    python outils/doux.py python app/denoise/build.py [DeepFilterNet3_onnx.tar.gz] [--verifier]

Demande Rust (cible wasm32-unknown-unknown) et, seulement si l'archive des poids est donnée, Python avec numpy et onnx.
Sans archive, les poids en place sont gardés. --verifier : ne remplace rien, compare les empreintes à SHA256SUMS.
"""
import hashlib, os, re, subprocess, sys, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "ui/src/lib/call/denoise/engine"
SUMS = HERE / "SHA256SUMS"
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", HERE / "target"))


def main():
    check = "--verifier" in sys.argv
    archive = next((a for a in sys.argv[1:] if not a.startswith("--")), None)
    # Aucun chemin de cette machine dans le fichier livré : le résultat ne dépend que des sources et de rustc.
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    flags = ["-C", "target-feature=+simd128,+bulk-memory", "-C", "link-arg=-zstack-size=131072"]
    for a, b in ((HERE, "denoise"), (home, "cargo"), (sysroot, "rust")):
        flags += [f"--remap-path-prefix={a}={b}"]
    env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags), "CARGO_TARGET_DIR": str(TARGET)}
    subprocess.check_call(["cargo", "build", "--release", "--locked", "--target", "wasm32-unknown-unknown"], cwd=HERE, env=env)
    files = {"declined_denoise.wasm": (TARGET / "wasm32-unknown-unknown/release/declined_denoise.wasm").read_bytes()}
    if archive:
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "strong.bin"
            subprocess.check_call([sys.executable, str(HERE / "tools/convert_dfn3.py"), archive, str(f)])
            files["strong.bin"] = f.read_bytes()
    else:
        files["strong.bin"] = (OUT / "strong.bin").read_bytes()
    text = "".join(f"{hashlib.sha256(b).hexdigest()}  {n}\n" for n, b in files.items())
    print(text, end="")
    if check:
        same = re.split(r"\r?\n", SUMS.read_text("utf-8").strip()) == text.strip().split("\n")
        sys.exit(0 if same else "Empreintes différentes de SHA256SUMS")
    OUT.mkdir(parents=True, exist_ok=True)
    for n, b in files.items():
        (OUT / n).write_bytes(b)
    SUMS.write_text(text, "utf-8", newline="\n")


main()
