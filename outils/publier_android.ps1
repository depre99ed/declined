# Construit l'APK Android signe. N'envoie rien sur Internet et ne cree aucune cle.
# ASCII volontaire pour Windows PowerShell 5.1.
#
#   powershell -NoProfile -File outils/publier_android.ps1 -Magasin E:\declined.jks -Alias declined
#   ... -Cle E:\release-key.secret -Depot compte/declined -Annonce <dossier>\latest.json
#
# Deux cles, deux roles. Le magasin (-Magasin) porte le certificat Android : le meme pour toujours, sinon les
# telephones refusent la mise a jour. La cle de publication (-Cle) est celle des versions Windows : elle signe le
# code Rust (version officielle) et ajoute l'APK a l'annonce deja faite par publier.ps1.
# Mot de passe du magasin : demande a l'ecran, ou lu dans DECLINED_KEYSTORE_PASS (et DECLINED_KEY_PASS s'il differe).
# Creer le magasin, une seule fois, puis le garder en double hors de ce PC :
#   keytool -genkeypair -keystore E:\declined.jks -alias declined -keyalg RSA -keysize 4096 -validity 20000
param(
    [Parameter(Mandatory = $true)][string]$Magasin,
    [string]$Alias = "declined",
    # Cle secrete de publication (voir publier.ps1). Sans elle : version non officielle.
    [string]$Cle = "",
    [string]$Depot = "",
    # latest.json ecrit par publier.ps1 pour la meme version : l'APK y est ajoute.
    [string]$Annonce = "",
    # arm64 : les telephones. tout : aussi l'emulateur, deux fois plus lourd.
    [ValidateSet("arm64", "x86_64", "tout")][string]$Abi = "arm64",
    [string]$Cible = (Join-Path $env:TEMP "declined-publier-android")
)
$ErrorActionPreference = "Stop"
$racine = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$doux = Join-Path $PSScriptRoot "doux.py"
$android = Join-Path $PSScriptRoot "android.py"
function Verifie([string]$quoi) { if ($LASTEXITCODE -ne 0) { throw "$quoi (code $LASTEXITCODE)" } }
function HorsDepot([string]$f) {
    $p = (Resolve-Path -LiteralPath $f).Path
    if ($p.StartsWith($racine, [StringComparison]::OrdinalIgnoreCase)) { throw "Aucune cle ne doit etre dans le depot : $p" }
    $p
}

foreach ($n in 'ANDROID_HOME', 'NDK_HOME', 'JAVA_HOME') {
    $v = [Environment]::GetEnvironmentVariable($n)
    if (-not $v -or -not (Test-Path -LiteralPath $v)) { throw "$n manque ou ne mene nulle part." }
}
$Magasin = HorsDepot $Magasin
$pub = Join-Path $racine "crates\declined-crypto\release-key.pub"
$url = ""
if ($Cle) {
    $Cle = HorsDepot $Cle
    if ($Depot -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') { throw "Avec -Cle, indique -Depot compte/nom" }
    if ((Get-Item -LiteralPath $pub).Length -ne 2624) { throw "Copie d'abord release-key.pub dans crates\declined-crypto (voir docs\CRYPTO.md)" }
    $url = "https://github.com/$Depot/releases/latest/download/latest.json"
}
if ($Annonce -and -not $Cle) { throw "-Annonce demande -Cle" }

$avant = @{}
foreach ($n in 'CARGO_TARGET_DIR', 'DECLINED_UPDATE_URL', 'DECLINED_KEYSTORE', 'DECLINED_KEYSTORE_PASS', 'DECLINED_KEY_PASS', 'DECLINED_KEY_ALIAS') { $avant[$n] = [Environment]::GetEnvironmentVariable($n) }
Push-Location $racine
try {
    if (-not $env:DECLINED_KEYSTORE_PASS) {
        $s = Read-Host "Mot de passe du magasin" -AsSecureString
        $env:DECLINED_KEYSTORE_PASS = (New-Object System.Net.NetworkCredential("", $s)).Password
    }
    New-Item -ItemType Directory -Force $Cible | Out-Null
    $env:CARGO_TARGET_DIR = $Cible
    $env:DECLINED_UPDATE_URL = $url
    $env:DECLINED_KEYSTORE = $Magasin
    $env:DECLINED_KEY_ALIAS = $Alias
    $version = (Get-Content -Raw -Encoding UTF8 app\src-tauri\tauri.conf.json | ConvertFrom-Json).version

    # Programme de l'equipe Tor ("cacher Tor") : absent, il est pris a la source et son empreinte est verifiee.
    $dossiers = @(@{ arm64 = "arm64-v8a"; x86_64 = "x86_64"; tout = @("arm64-v8a", "x86_64") }[$Abi])
    if ($dossiers | Where-Object { -not (Test-Path "app\src-tauri\tiers\lyrebird-$_") }) {
        & python -X utf8 outils/recuperer_lyrebird.py app/src-tauri/tiers --android
        Verifie "Programme de l'equipe Tor"
    }
    if (-not $env:DECLINED_COMMUNITY_RELAY) { Write-Host "DECLINED_COMMUNITY_RELAY est vide : cette version ne proposera pas le relais de la communaute." }

    # 1. Interface et code Rust. Les signatures d'une fabrication precedente ne doivent pas resservir.
    Get-ChildItem -Path $Cible -Filter "declined-*.sig" | Remove-Item -Force
    & python -X utf8 outils/licences.py | Out-Null
    Verifie "Licences"
    & python $doux python $android --abi $Abi --final --sans-apk
    Verifie "Code Rust"

    # 2. Preuve de version : la bibliotheque est signee telle qu'elle sera installee.
    $libs = Join-Path $racine "app\src-tauri\gen\android\app\src\main\jniLibs"
    $outil = Join-Path $Cible "release\examples\release_tool.exe"
    if ($Cle) {
        & python $doux cargo build --release -p declined-crypto --example release_tool
        Verifie "Outil de signature"
        foreach ($d in $dossiers) {
            $copie = Join-Path $Cible "declined-$d"
            Copy-Item -LiteralPath (Join-Path $libs "$d\libdeclined_app_lib.so") -Destination $copie -Force
            & $outil sign $Cle $copie
            Verifie "Signature $d"
        }
    }

    # 3. L'APK.
    & python $doux python $android --abi $Abi --final --sans-ui --sans-rust
    Verifie "APK"
    $fait = Join-Path $racine "app\src-tauri\gen\android\app\build\outputs\apk\release\app-release.apk"
    $apk = Join-Path $Cible "Declined_$version.apk"
    Copy-Item -LiteralPath $fait -Destination $apk -Force

    # 4. Controle du fichier FINI : certificat, alignement, et code Rust tel que signe.
    $outils = Get-ChildItem (Join-Path $env:ANDROID_HOME "build-tools") | Sort-Object { [version]$_.Name } | Select-Object -Last 1
    & (Join-Path $outils.FullName "apksigner.bat") verify --verbose --print-certs $apk
    Verifie "Signature de l'APK"
    & (Join-Path $outils.FullName "zipalign.exe") -c -P 16 4 $apk
    Verifie "Alignement"
    if ($Cle) {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($apk)
        try {
            foreach ($d in $dossiers) {
                $sorti = Join-Path $Cible "controle-$d"
                foreach ($x in @(@("libdeclined_app_lib.so", ""), @("libdeclined_sig.so", ".sig"))) {
                    $e = $zip.GetEntry("lib/$d/$($x[0])")
                    if (-not $e) { throw "Absent de l'APK : lib/$d/$($x[0])" }
                    [IO.Compression.ZipFileExtensions]::ExtractToFile($e, "$sorti$($x[1])", $true)
                }
                & $outil verify $pub $sorti
                Verifie "Version officielle $d"
            }
        } finally { $zip.Dispose() }
    }
    if ($Annonce) {
        $Annonce = (Resolve-Path -LiteralPath $Annonce).Path
        $lu = (Get-Content -Raw -Encoding UTF8 -LiteralPath $Annonce | ConvertFrom-Json).version
        if ($lu -ne $version) { throw "L'annonce parle de la version $lu, l'APK est en $version" }
        & $outil android $Cle $apk "https://github.com/$Depot/releases/download/v$version/$(Split-Path -Leaf $apk)" $Annonce
        Verifie "Annonce de mise a jour"
        Write-Host "A mettre en ligne avec la version Windows : `"$apk`" et `"$Annonce`""
    }
    Write-Host ("APK : {0} ({1:N1} Mo)" -f $apk, ((Get-Item -LiteralPath $apk).Length / 1MB))
} finally {
    foreach ($n in $avant.Keys) { [Environment]::SetEnvironmentVariable($n, $avant[$n]) }
    Pop-Location
}
