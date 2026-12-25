"""Fabrique l'appli espionne d'essai (émulateur seulement) : python outils/essai-espion/fabriquer.py <dossier de sortie>"""
import os, subprocess, sys
from pathlib import Path
ICI = Path(__file__).resolve().parent
out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
sdk = Path(os.environ["ANDROID_HOME"]); jdk = Path(os.environ["JAVA_HOME"]) / "bin"
bt = sdk / "build-tools/34.0.0"; jar = sdk / "platforms/android-34/android.jar"
def run(*c): subprocess.run([str(x) for x in c], check=True)
run(bt / "aapt2.exe", "compile", "--dir", ICI / "res", "-o", out / "res.zip")
run(bt / "aapt2.exe", "link", "-I", jar, "--manifest", ICI / "AndroidManifest.xml", "-o", out / "nu.apk", out / "res.zip")
run(jdk / "javac.exe", "-nowarn", "--release", "11", "-cp", jar, "-d", out / "classes", *(ICI / "src/essai/espion").glob("*.java"))
run(jdk / "java.exe", "-cp", bt / "lib/d8.jar", "com.android.tools.r8.D8", "--min-api", "29", "--lib", jar, "--output", out, *(out / "classes").rglob("*.class"))
import zipfile
with zipfile.ZipFile(out / "nu.apk", "a") as z: z.write(out / "classes.dex", "classes.dex")
run(bt / "zipalign.exe", "-f", "4", out / "nu.apk", out / "aligne.apk")
cle = out / "jetable.jks"
if not cle.exists(): run(jdk / "keytool.exe", "-genkeypair", "-keystore", cle, "-storepass", "jetable", "-alias", "x", "-keyalg", "RSA", "-validity", "30", "-dname", "CN=essai")
run(jdk / "java.exe", "-jar", bt / "lib/apksigner.jar", "sign", "--ks", cle, "--ks-pass", "pass:jetable", "--out", out / "espion.apk", out / "aligne.apk")
print(out / "espion.apk")
