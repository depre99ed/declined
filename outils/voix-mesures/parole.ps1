# Parole de synthèse Windows écrite dans des fichiers WAV (rien n'est joué). Voix françaises si Windows en
# a, sinon anglaises.  powershell -File parole.ps1 <dossier>
param([Parameter(Mandatory)][string]$Dossier)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force (Join-Path $Dossier 'wav') | Out-Null
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType=WindowsRuntime] | Out-Null
[Windows.Storage.Streams.DataReader, Windows.Storage.Streams, ContentType=WindowsRuntime] | Out-Null
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Wait-Op($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(); $t.Result }
$all = [Windows.Media.SpeechSynthesis.SpeechSynthesizer]::AllVoices
$voices = @($all | ? { $_.Language -like 'fr*' })
$lang = 'fr'
if ($voices.Count -lt 2) { $voices = @($all | ? { $_.Language -like 'en*' }); $lang = 'en' }
if ($lang -eq 'fr') {
  $sent = @("Le bateau glisse sur les planches lisses. Colle la feuille sur le fond bleu foncé.",
    "Il est facile de voir la profondeur d'un puits. Ces jours-ci, le poulet est un plat rare.",
    "Le riz est souvent servi dans des bols ronds. Le jus de citron fait une bonne boisson.",
    "La boîte a été jetée à côté du camion garé. Les cochons ont mangé du maïs haché.",
    "Quatre heures de travail nous attendaient. Les grandes chaussettes se vendent mal.",
    "Je l'ai vu quitter la gare à sept heures et demie, il portait une valise verte et un petit sac noir.")
} else {
  $sent = @("The birch canoe slid on the smooth planks. Glue the sheet to the dark blue background.",
    "It is easy to tell the depth of a well. These days a chicken leg is a rare dish.",
    "Rice is often served in round bowls. The juice of lemons makes fine punch.",
    "The box was thrown beside the parked truck. The hogs were fed chopped corn and garbage.",
    "Four hours of steady work faced us. A large size in stockings is hard to sell.",
    "I saw him leave the station at seven thirty, he was carrying a green suitcase and a small black bag.")
}
foreach ($v in $voices) {
  $syn = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer
  $syn.Voice = $v
  $name = $v.DisplayName.Split(' ')[-1]
  for ($i = 0; $i -lt $sent.Count; $i++) {
    $st = Wait-Op ($syn.SynthesizeTextToStreamAsync($sent[$i])) ([Windows.Media.SpeechSynthesis.SpeechSynthesisStream])
    $r = New-Object Windows.Storage.Streams.DataReader($st.GetInputStreamAt(0))
    $null = Wait-Op ($r.LoadAsync([uint32]$st.Size)) ([uint32])
    $b = New-Object byte[] ($st.Size)
    $r.ReadBytes($b)
    [IO.File]::WriteAllBytes((Join-Path $Dossier "wav\$($name)_$i.wav"), $b)
  }
}
$utf8 = New-Object Text.UTF8Encoding($false)
[IO.File]::WriteAllLines((Join-Path $Dossier 'phrases.txt'), [string[]]$sent, $utf8)
[IO.File]::WriteAllText((Join-Path $Dossier 'langue.txt'), $lang, $utf8)
"Langue : $lang ; voix : $(($voices | % DisplayName) -join ', ')"
