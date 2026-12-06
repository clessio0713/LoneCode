<#
  LoneCode - crea-pacchetto-completo.ps1  (autore: Clessio Barone)

  Crea "LoneCode completo": LoneCode portatile + compilatori portatili, per chi
  non ha internet o non vuole installare niente. Lo avvia crea-pacchetto-completo.bat
  (prima va eseguito build-windows.bat).

  1. copia i programmi di LoneCode in pacchetto-completo\LoneCode
  2. scarica i compilatori con scarica-compilatori.ps1 in pacchetto-completo\LoneCode\compilatori
     (ogni file controllato con l'impronta ufficiale)
  3. crea gli zip LoneCode-completo-parteN.zip, ognuno sotto i 2 GB (limite di GitHub),
     piu' un file .sha256 per ognuno

  Chi lo scarica estrae TUTTE le parti nella stessa cartella e avvia LoneCode-App.exe.
#>
param([string]$Lingue = 'tutti')

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-Location -Path $PSScriptRoot

$Massimo = 1900MB          # per parte, sui file NON compressi: lo zip e' sempre piu' piccolo
$LimiteGitHub = 2GB

foreach ($f in @('LoneCode-App.exe', 'lonecode.exe', 'scarica-compilatori.ps1')) {
    if (-not (Test-Path $f)) { Write-Host "Manca $f : esegui prima build-windows.bat."; exit 1 }
}
if ((Get-Item 'lonecode.exe').Length -gt 3000000) {
    Write-Host "lonecode.exe qui e' la finestra di LoneCode, non il programma a riga di comando: rilancia build-windows.bat."
    exit 1
}
$ver = (Select-String -Path 'Cargo.toml' -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "LoneCode completo v.$ver"

$out = Join-Path $PSScriptRoot 'pacchetto-completo'
$stage = Join-Path $out 'LoneCode'
$comp = Join-Path $stage 'compilatori'
New-Item -ItemType Directory -Force -Path $stage | Out-Null
# i compilatori gia' scaricati restano (si riscaricano solo con -Lingue)
Get-ChildItem -Force $out -Filter 'LoneCode-completo-parte*' -ErrorAction SilentlyContinue | Remove-Item -Force

$programmi = @('LoneCode-App.exe', 'LoneCode-IDE.exe', 'lonecode.exe', 'apri-con-lonecode.bat', 'uninstalla-lonecode.bat',
    'lonecode-terminale.bat', 'scarica-compilatori.ps1', 'README.md', 'GUIDA-AGGIORNAMENTI.md')
foreach ($p in $programmi) { if (Test-Path $p) { Copy-Item -Force $p $stage } }
Set-Content -Path (Join-Path $stage 'VERSION') -Value @("version=$ver", 'platform=windows-x64', 'edition=completo') -Encoding Ascii
Set-Content -Path (Join-Path $stage 'LEGGIMI-COMPLETO.txt') -Encoding Ascii -Value @(
    "LoneCode v.$ver - versione completa (programma + compilatori portatili)",
    '',
    '1. Estrai TUTTE le parti (LoneCode-completo-parte1.zip, parte2.zip, ...) nella STESSA cartella.',
    '2. Avvia LoneCode-App.exe.',
    '',
    'I compilatori sono nella cartella "compilatori": LoneCode li usa da li'' senza installarli in Windows.',
    'Per toglierli basta cancellare la cartella "compilatori" (o usare uninstalla-lonecode.bat).',
    'Non compresi (vanno installati a parte da LoneCode: Utili > Installa compilatori):',
    'Swift, Ruby, Lua, R, Elixir, Erlang, Scala, Nim, D, Pascal, LaTeX e gli altri che si installano con winget.'
)

Write-Host ''
Write-Host "[1/2] Compilatori (servono internet e alcuni GB di spazio)..."
$daFare = $Lingue
if ($Lingue -eq 'tutti' -and (Test-Path (Join-Path $comp 'percorsi.txt'))) {
    $gia = @(Get-Content (Join-Path $comp 'percorsi.txt') | Where-Object { $_ -and -not $_.StartsWith('#') } | ForEach-Object { ($_ -split "`t")[0] } | Select-Object -Unique)
    $tutte = @('c', 'rust', 'python', 'node', 'typescript', 'go', 'java', 'kotlin', 'dotnet', 'php', 'perl', 'zig', 'deno', 'julia', 'dart', 'sass', 'less', 'coffeescript', 'wabt', 'jupyter')
    $mancano = @($tutte | Where-Object { $gia -notcontains $_ })
    if ($gia.Count) { Write-Host ("Gia' scaricati: " + ($gia -join ', ')) }
    $daFare = $mancano -join ','
}
$falliti = 0
if ($daFare) {
    $ErrorActionPreference = 'Continue'
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'scarica-compilatori.ps1') -Lingue $daFare -Cartella $comp
    $falliti = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
}
if ($falliti -ne 0) {
    Write-Host ''
    Write-Host "$falliti linguaggi non sono stati scaricati. Puoi rilanciare: riprova solo quelli mancanti."
    $r = Read-Host 'Creo lo stesso il pacchetto senza di loro? (S/N)'
    if ($r -notmatch '^[sS]') { exit 1 }
}

Write-Host ''
Write-Host '[2/2] Creo gli zip (ognuno sotto i 2 GB)...'
function Dimensione($p) {
    if ((Get-Item $p).PSIsContainer) { return (Get-ChildItem -Recurse -Force -File $p | Measure-Object -Property Length -Sum).Sum }
    return (Get-Item $p).Length
}
# parte 1: programmi + percorsi.txt; poi le cartelle dei compilatori, dalla piu' grande
$parti = @(@{ voci = @(); peso = 0 })
foreach ($i in Get-ChildItem -Force $stage | Where-Object { $_.Name -ne 'compilatori' }) {
    $parti[0].voci += $i.Name; $parti[0].peso += (Dimensione $i.FullName)
}
if (Test-Path (Join-Path $comp 'percorsi.txt')) { $parti[0].voci += 'compilatori/percorsi.txt' }
$cartelle = @()
if (Test-Path $comp) {
    $cartelle = Get-ChildItem -Directory -Force $comp | Where-Object { -not $_.Name.StartsWith('.') } |
        ForEach-Object { @{ nome = $_.Name; peso = (Dimensione $_.FullName) } } | Sort-Object { $_.peso } -Descending
}
foreach ($c in $cartelle) {
    $posto = $null
    foreach ($p in $parti) { if ($p.peso + $c.peso -le $Massimo) { $posto = $p; break } }
    if (-not $posto) { $posto = @{ voci = @(); peso = 0 }; $parti += $posto }
    $posto.voci += "compilatori/$($c.nome)"; $posto.peso += $c.peso
}
$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
$n = 0
foreach ($p in $parti) {
    $n++
    $zip = Join-Path $out "LoneCode-completo-parte$n.zip"
    Write-Host ("  parte {0}: {1} ({2:N0} MB da comprimere)" -f $n, ($p.voci -join ', '), ($p.peso / 1MB))
    $argomenti = @('-a', '-c', '-f', $zip, '-C', $stage) + $p.voci
    $ErrorActionPreference = 'Continue'   # gli avvisi di tar su stderr non sono errori: conta il codice di uscita
    & $tar @argomenti 2>&1 | ForEach-Object { Write-Host "    $_" }
    $codice = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($codice -ne 0) { Write-Host "Creazione di $zip non riuscita."; exit 1 }
    $len = (Get-Item $zip).Length
    if ($len -ge $LimiteGitHub) { Write-Host "ATTENZIONE: $zip supera i 2 GB e GitHub non lo accetta." }
    $h = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    Set-Content -Path "$zip.sha256" -Value ($h + '  ' + [IO.Path]::GetFileName($zip)) -Encoding Ascii
    Write-Host ("    {0:N0} MB  SHA-256 {1}" -f ($len / 1MB), $h)
}
Write-Host ''
Write-Host "FATTO: $n parti in $out"
Write-Host 'Nella release GitHub carica tutti i file LoneCode-completo-parte* (zip e .sha256).'
exit 0
