# Appele par l'empaqueteur de Tauri pour chaque executable (voir publier.ps1). ASCII volontaire.
param([string]$Fichier)
$ErrorActionPreference = "Stop"
# Seule l'appli porte une signature a part ; l'installeur est couvert par latest.json.
if ((Split-Path -Leaf $Fichier) -ne "declined.exe") { exit 0 }
& $env:DECLINED_OUTIL sign $env:DECLINED_CLE $Fichier
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -LiteralPath "$Fichier.sig" -Destination $env:DECLINED_SIG -Force
