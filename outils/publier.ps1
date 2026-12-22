# Construit l'installeur Windows. Avec -Cle : version officielle signee + annonce latest.json.
# N'envoie rien sur Internet : la mise en ligne reste une etape volontaire (voir la fin).
# ASCII volontaire pour Windows PowerShell 5.1.
#
#   powershell -NoProfile -File outils/publier.ps1
#   powershell -NoProfile -File outils/publier.ps1 -Cle E:\release-key.secret -Depot compte/declined -Notes notes.txt
param(
    # Cle secrete de publication (idealement sur une cle USB). Jamais dans le depot.
    [string]$Cle = "",
    # Depot GitHub public qui portera les versions : compte/nom
    [string]$Depot = "",
    # Nouveautes affichees dans l'appli (texte UTF-8)
    [string]$Notes = "",
    [string]$Cible = (Join-Path $env:TEMP "declined-publier")
)
$ErrorActionPreference = "Stop"
$racine = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$utf8 = New-Object System.Text.UTF8Encoding $false
$doux = Join-Path $PSScriptRoot "doux.py"
function Verifie([string]$quoi) { if ($LASTEXITCODE -ne 0) { throw "$quoi (code $LASTEXITCODE)" } }

$pub = Join-Path $racine "crates\declined-crypto\release-key.pub"
$url = ""
if ($Cle) {
    $Cle = (Resolve-Path -LiteralPath $Cle).Path
    if ($Cle.StartsWith($racine, [StringComparison]::OrdinalIgnoreCase)) { throw "La cle secrete ne doit pas etre dans le depot." }
    if ($Depot -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') { throw "Avec -Cle, indique -Depot compte/nom" }
    if (-not (Test-Path -LiteralPath $Notes)) { throw "Avec -Cle, indique -Notes <fichier>" }
    if ((Get-Item -LiteralPath $pub).Length -ne 2624) { throw "Copie d'abord release-key.pub dans crates\declined-crypto (voir docs\CRYPTO.md)" }
    $url = "https://github.com/$Depot/releases/latest/download/latest.json"
}

Push-Location $racine
$avant = @{}
foreach ($n in 'CARGO_TARGET_DIR', 'DECLINED_UPDATE_URL', 'DECLINED_CLE', 'DECLINED_OUTIL', 'DECLINED_SIG', 'CARGO_ENCODED_RUSTFLAGS') { $avant[$n] = [Environment]::GetEnvironmentVariable($n) }
try {
    $env:CARGO_TARGET_DIR = $Cible
    $env:DECLINED_UPDATE_URL = $url
    # Aucun chemin de cette machine dans le programme livre.
    $cache = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cache=cargo", "--remap-path-prefix=$racine=declined", "--remap-path-prefix=$Cible=cible" -join [char]0x1f
    $conf = Get-Content -Raw -Encoding UTF8 app\src-tauri\tauri.conf.json | ConvertFrom-Json
    $version = $conf.version
    $cargo = [regex]::Match([IO.File]::ReadAllText((Join-Path $racine 'Cargo.toml')), '(?m)^version = "([^"]+)"').Groups[1].Value
    $ui = (Get-Content -Raw -Encoding UTF8 app\ui\package.json | ConvertFrom-Json).version
    if ($cargo -ne $version -or $ui -ne $version) { throw "Numeros de version differents : Cargo.toml $cargo, tauri.conf.json $version, package.json $ui" }

    if (-not (Test-Path app\src-tauri\tiers\lyrebird.exe)) {
        & python -X utf8 outils/recuperer_lyrebird.py app/src-tauri/tiers
        Verifie "Programme de l'equipe Tor"
    }
    & python -X utf8 outils/licences.py | Out-Null
    Verifie "Licences"
    & python $doux npm.cmd --prefix app/ui run build
    Verifie "Interface"
    & python $doux cargo build --release -p declined-crypto --example release_tool
    Verifie "Outil de signature"
    $outil = Join-Path $Cible "release\examples\release_tool.exe"

    # Tauri ecrit le type de paquet DANS l'executable au moment de l'empaqueter : la signature doit
    # venir apres. Il appelle signCommand juste apres cette ecriture ; NSIS embarque ensuite declined.sig.
    $sig = Join-Path $Cible "declined.sig"
    [IO.File]::WriteAllBytes($sig, (New-Object byte[] 0))
    $env:DECLINED_CLE = $Cle; $env:DECLINED_OUTIL = $outil; $env:DECLINED_SIG = $sig
    $crochet = Join-Path $Cible "declined.nsh"
    [IO.File]::WriteAllText($crochet, @"
!macro NSIS_HOOK_POSTINSTALL
  SetOutPath "`$INSTDIR"
  File "$sig"
!macroend
!macro NSIS_HOOK_PREUNINSTALL
  Delete "`$INSTDIR\declined.sig"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Declined"
!macroend
"@, $utf8)
    $windows = @{ nsis = @{ installMode = "currentUser"; installerHooks = $crochet } }
    if ($Cle) {
        $windows.signCommand = @{ cmd = "powershell"; args = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Join-Path $PSScriptRoot "signer-exe.ps1"), "%1") }
    }
    $extra = Join-Path $Cible "extra.conf.json"
    [IO.File]::WriteAllText($extra, (@{ build = @{ beforeBuildCommand = "" }; bundle = @{ windows = $windows } } | ConvertTo-Json -Depth 8), $utf8)
    Push-Location app\src-tauri
    try {
        & python $doux ..\ui\node_modules\.bin\tauri.cmd build --config $extra
        Verifie "Empaquetage"
    } finally { Pop-Location }

    $setup = Join-Path $Cible "release\bundle\nsis\$($conf.productName)_${version}_x64-setup.exe"
    if (-not (Test-Path -LiteralPath $setup)) { throw "Installeur introuvable : $setup" }

    if ($Cle) {
        # Preuve sur le fichier FINI : on rouvre l'installeur et on verifie ce qui sera vraiment installe.
        $sept = Get-Command 7z -ErrorAction SilentlyContinue
        $sept = if ($sept) { $sept.Source } else { Join-Path $env:ProgramFiles "7-Zip\7z.exe" }
        if (-not (Test-Path -LiteralPath $sept)) { throw "7-Zip est necessaire pour controler l'installeur" }
        $sorti = Join-Path $Cible "controle"
        if (Test-Path -LiteralPath $sorti) { Remove-Item -LiteralPath $sorti -Recurse -Force }
        & $sept x $setup "-o$sorti" -y | Out-Null
        Verifie "Ouverture de l'installeur"
        Move-Item -LiteralPath (Join-Path $sorti "declined.sig") -Destination (Join-Path $sorti "declined.exe.sig")
        & $outil verify $pub (Join-Path $sorti "declined.exe")
        Verifie "Signature de l'executable installe"

        $annonce = Join-Path (Split-Path $setup) "latest.json"
        $adresse = "https://github.com/$Depot/releases/download/v$version/$(Split-Path -Leaf $setup)"
        & $outil manifest $Cle $setup $version $adresse $Notes $annonce
        Verifie "Annonce de mise a jour"
        Write-Host "Version officielle prete. Pour la mettre en ligne :"
        Write-Host "gh release create v$version `"$setup`" `"$annonce`" --repo $Depot --title `"$($conf.productName) $version`" --notes-file `"$Notes`""
    }
    Write-Host "Installeur : $setup"
} finally {
    foreach ($n in $avant.Keys) { [Environment]::SetEnvironmentVariable($n, $avant[$n]) }
    Pop-Location
}
