"""Fabrique l'appli Android sans le « mode développeur » de Windows (l'outil de Tauri exige des liens symboliques).

    python outils/doux.py python outils/android.py                      essai, émulateur (x86_64)
    python outils/doux.py python outils/android.py --abi arm64 --final  version finale pour téléphone

1. l'interface (sauf avec --sans-ui) ; 2. le code Rust ; 3. l'APK avec Gradle.
Réglages lus dans l'environnement : ANDROID_HOME, NDK_HOME, JAVA_HOME, CARGO_TARGET_DIR, et pour signer
DECLINED_KEYSTORE, DECLINED_KEYSTORE_PASS, DECLINED_KEY_ALIAS, DECLINED_VERSION_CODE. Sans clé : signature d'essai.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

R = Path(__file__).resolve().parent.parent
TAURI = R / "app/src-tauri"
GEN = TAURI / "gen/android"
PACKAGE = "app.declined.messenger"
API = 29  # Android 10
ABIS = {"arm64": ("aarch64-linux-android", "arm64-v8a"), "x86_64": ("x86_64-linux-android", "x86_64")}
LIB = "libdeclined_app_lib.so"


def need(name):
    v = os.environ.get(name)
    if not v or not Path(v).exists():
        sys.exit(f"{name} manque ou ne mène nulle part.")
    return Path(v)


def run(cmd, cwd, env):
    print(">", " ".join(str(c) for c in cmd[:6]), "…" if len(cmd) > 6 else "", flush=True)
    exe = shutil.which(str(cmd[0]), path=env.get("PATH")) or str(cmd[0])
    if subprocess.call([exe, *map(str, cmd[1:])], cwd=cwd, env=env):
        sys.exit("échec : " + str(cmd[0]))


def rust_env(target, ndk, final=False):
    env = dict(os.environ)
    bin_ = next((ndk / "toolchains/llvm/prebuilt").iterdir()) / "bin"
    ext = ".exe" if os.name == "nt" else ""
    clang, up, low = bin_ / f"clang{ext}", target.upper().replace("-", "_"), target.replace("-", "_")
    where = f"--target={target}{API}"
    env[f"CARGO_TARGET_{up}_LINKER"] = str(clang)
    # Pages de 16 Kio : exigées par les téléphones récents.
    flags = [f"-Clink-arg={where}", "-Clink-arg=-Wl,-z,max-page-size=16384"]
    if final:  # aucun chemin de cette machine dans le programme livré
        cargo = os.environ.get("CARGO_HOME") or str(Path.home() / ".cargo")
        out = os.environ.get("CARGO_TARGET_DIR") or str(R / "target")
        flags += [f"--remap-path-prefix={a}={b}" for a, b in ((cargo, "cargo"), (R, "declined"), (out, "cible"))]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    env[f"CC_{low}"], env[f"CXX_{low}"] = str(clang), str(bin_ / f"clang++{ext}")
    env[f"AR_{low}"], env[f"RANLIB_{low}"] = str(bin_ / f"llvm-ar{ext}"), str(bin_ / f"llvm-ranlib{ext}")
    # Code C (SQLite, chiffrement) : débordements arrêtés net. Le code Rust les refuse déjà lui-même.
    env[f"CFLAGS_{low}"] = env[f"CXXFLAGS_{low}"] = where + (" -fstack-protector-strong -D_FORTIFY_SOURCE=2" if final else "")
    env.setdefault("CARGO_PROFILE_DEV_STRIP", "debuginfo")  # sinon l'APK d'essai pèse des centaines de Mo
    env["ANDROID_NDK_HOME"] = env["ANDROID_NDK_ROOT"] = str(ndk)
    # Ce que l'outil de Tauri donnerait : où écrire le code Kotlin commun, et sous quel nom.
    kotlin = GEN / "app/src/main/java" / PACKAGE.replace(".", "/") / "generated"
    kotlin.mkdir(parents=True, exist_ok=True)
    env.update(
        TAURI_ANDROID_PROJECT_PATH=str(GEN),
        TAURI_ANDROID_PACKAGE_UNESCAPED=PACKAGE,
        WRY_ANDROID_PACKAGE=PACKAGE,
        WRY_ANDROID_LIBRARY="declined_app_lib",
        WRY_ANDROID_KOTLIN_FILES_OUT_DIR=str(kotlin),
        # Pendant un appel, la page garde le son et la voix même quand l'appli n'est plus devant.
        WRY_RUSTWEBVIEW_CLASS_EXTENSION=(
            "override fun onPause() { if (!Etat.enAppel) super.onPause() }\n"
            "    override fun onWindowVisibilityChanged(visibility: Int) {\n"
            "        super.onWindowVisibilityChanged(if (Etat.enAppel) android.view.View.VISIBLE else visibility)\n"
            "    }\n"
            # L'assistant du téléphone ne reçoit rien de la page.
            "    override fun onProvideVirtualStructure(s: android.view.ViewStructure) {}\n"
            "    override fun onProvideAutofillVirtualStructure(s: android.view.ViewStructure, f: Int) {}\n"
            # Le clavier n'apprend rien de ce qui est tapé ici.
            "    override fun onCreateInputConnection(a: android.view.inputmethod.EditorInfo): android.view.inputmethod.InputConnection? =\n"
            "        super.onCreateInputConnection(a).also { a.imeOptions = a.imeOptions or android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING }"
        ),
        WRY_RUSTWEBVIEWCLIENT_CLASS_EXTENSION=(
            "// Android arrête la page pour reprendre sa mémoire : sans réponse, toute l'appli tomberait avec elle.\n"
            "    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {\n"
            "        (view.context as? MainActivity)?.pagePerdue()\n"
            "        return true\n"
            "    }"
        ),
    )
    return env


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--abi", choices=[*ABIS, "tout"], default="x86_64")
    p.add_argument("--final", action="store_true", help="version finale (optimisée)")
    p.add_argument("--sans-ui", action="store_true", help="garder l'interface déjà construite")
    p.add_argument("--sans-rust", action="store_true", help="garder le code Rust déjà construit")
    p.add_argument("--sans-apk", action="store_true", help="s'arrêter avant Gradle (le temps de signer le code Rust)")
    a = p.parse_args()
    ndk, sdk, _ = need("NDK_HOME"), need("ANDROID_HOME"), need("JAVA_HOME")
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR") or R / "target")
    version = json.loads((TAURI / "tauri.conf.json").read_text("utf-8"))["version"]
    major, minor, patch = map(int, re.match(r"(\d+)\.(\d+)\.(\d+)", version).groups())
    code = os.environ.get("DECLINED_VERSION_CODE") or str(major * 1_000_000 + minor * 1_000 + patch)

    if not a.sans_ui:
        run(["npx", "vite", "build"], R / "app/ui", dict(os.environ))
    abis = list(ABIS) if a.abi == "tout" else [a.abi]
    libs = GEN / "app/src/main/jniLibs"
    for name, (_, folder) in ABIS.items():
        if name not in abis:
            shutil.rmtree(libs / folder, ignore_errors=True)
    for name in abis:
        target, folder = ABIS[name]
        if not a.sans_rust:
            cmd = ["cargo", "build", "--locked", "--lib", "-p", "declined-app", "--target", target, "--features", "tauri/custom-protocol"]
            run(cmd + (["--release"] if a.final else []), R, rust_env(target, ndk, a.final))
        built = target_dir / target / ("release" if a.final else "debug") / LIB
        (libs / folder).mkdir(parents=True, exist_ok=True)
        shutil.copyfile(built, libs / folder / LIB)
        # Signature de cette version et programme de l'équipe Tor, s'ils ont été préparés (voir publier_android.ps1).
        for extra, to in ((target_dir / f"declined-{folder}.sig", "libdeclined_sig.so"), (TAURI / f"tiers/lyrebird-{folder}", "liblyrebird.so")):
            dst = libs / folder / to
            dst.unlink(missing_ok=True)
            if extra.exists():
                shutil.copyfile(extra, dst)
    if a.sans_apk:
        return
    (GEN / "app/tauri.properties").write_text(f"tauri.android.versionName={version}\ntauri.android.versionCode={code}\n", "utf-8")
    (GEN / "local.properties").write_text("sdk.dir=" + str(sdk).replace("\\", "/").replace(":", "\\:") + "\n", "utf-8")
    gradle = GEN / ("gradlew.bat" if os.name == "nt" else "gradlew")
    kind = "Release" if a.final else "Debug"
    run([gradle, "--no-daemon", "--console=plain", f"assemble{kind}"], GEN, dict(os.environ))
    # Ces protections viennent de `rust_env` : fabriquée autrement, l'appli marcherait sans elles, et rien ne le dirait.
    page = "".join(f.read_text("utf-8") for f in (GEN / "app/src/main/java" / PACKAGE.replace(".", "/") / "generated").glob("RustWebView*.kt"))
    for wanted in ("IME_FLAG_NO_PERSONALIZED_LEARNING", "onProvideVirtualStructure", "onProvideAutofillVirtualStructure", "onRenderProcessGone"):
        if wanted not in page:
            sys.exit(f"Protection absente du code fabriqué : {wanted}")
    out = GEN / f"app/build/outputs/apk/{kind.lower()}/app-{kind.lower()}.apk"
    print(f"APK : {out} ({out.stat().st_size / 1e6:.1f} Mo)")


if __name__ == "__main__":
    main()
