<#
  LoneCode - verifica-installazione.ps1  (autore: Clessio Barone)
  Punto 22.4 del Prompt Master: prova installazione, disinstallazione e modalita' portatile.

  Lo avvia verifica-installazione.bat (dopo build-windows.bat). Lavora SOLO in una
  cartella di prova dentro %TEMP%, che alla fine viene cancellata:
    1. installa LoneCode-Setup.exe nella cartella di prova (senza amministratore)
    2. controlla file, elenco per il disinstallatore, voce nel Pannello di controllo,
       collegamento nel menu Start, "Apri con LoneCode" (solo se non hai gia' le tue
       associazioni: le tue non vengono toccate), riga di comando
    3. disinstalla e cerca i residui
    4. prova la modalita' portatile in un'altra cartella di prova
    5. controlla che le tue impostazioni e i tuoi compilatori non siano cambiati
  Scrive il rapporto in verifica-rapporto.txt accanto a questo file.

  Se hai gia' LoneCode installato per il tuo utente, la sua voce nel Pannello di
  controllo e il suo collegamento nel menu Start vengono salvati prima della prova e
  rimessi com'erano alla fine. Il disinstallatore di prova toglie anche la cache
  della finestra (%LOCALAPPDATA%\LoneCode\WebView2): LoneCode la ricrea da solo.
#>
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-Location -Path $PSScriptRoot

$righe = New-Object System.Collections.Generic.List[string]
$script:errori = 0
function Nota([string]$t) { Write-Host $t; $righe.Add($t) }
function Prova([string]$nome, [bool]$ok, [string]$dettaglio = '') {
    $t = $(if ($ok) { 'OK     ' } else { 'ERRORE ' }) + $nome
    if ($dettaglio) { $t += '  -- ' + $dettaglio }
    if (-not $ok) { $script:errori++ }
    Nota $t
}
function Salva-Rapporto {
    $f = Join-Path $PSScriptRoot 'verifica-rapporto.txt'
    Set-Content -Path $f -Value $righe -Encoding UTF8
    Write-Host ''
    Write-Host "Rapporto: $f"
}

# ---------------------------------------------------------------- partenza
$setup = Join-Path $PSScriptRoot 'LoneCode-Setup.exe'
if (-not (Test-Path $setup)) { Write-Host 'Manca LoneCode-Setup.exe: esegui prima build-windows.bat.'; exit 1 }
$aperti = @(Get-Process -Name 'LoneCode-App', 'LoneCode-IDE' -ErrorAction SilentlyContinue)
if ($aperti.Count) { Write-Host 'LoneCode e'' aperto: chiudilo e avvia di nuovo la verifica.'; exit 1 }
$ver = (Select-String -Path (Join-Path $PSScriptRoot 'Cargo.toml') -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Nota "Verifica di LoneCode v.$ver - $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
Nota "Windows: $([Environment]::OSVersion.VersionString)  -  PowerShell $($PSVersionTable.PSVersion)"
Nota ''

$prova = Join-Path $env:TEMP ('lonecode-verifica-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
$inst = Join-Path $prova 'installato'
$port = Join-Path $prova 'portatile'
New-Item -ItemType Directory -Force -Path $prova | Out-Null

$chiaveUninst = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\LoneCode'
$chiaveUninstReg = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\LoneCode'
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'LoneCode.lnk'
$progid = 'HKCU:\Software\Classes\LoneCode.File'

# --- copie di sicurezza di quello che la prova potrebbe toccare (punto 22.1)
$backupReg = Join-Path $prova 'backup-uninstall.reg'
$backupLnk = Join-Path $prova 'backup-LoneCode.lnk'
$avevaUninst = Test-Path $chiaveUninst
$avevaLnk = Test-Path $lnk
if ($avevaUninst) { $ErrorActionPreference = 'Continue'; & reg.exe export $chiaveUninstReg $backupReg /y 2>&1 | Out-Null; $ErrorActionPreference = 'Stop' }
if ($avevaLnk) { Copy-Item -Force $lnk $backupLnk }
$conAssoc = -not (Test-Path $progid)
if ($avevaUninst -or $avevaLnk) { Nota 'Hai gia'' LoneCode installato per il tuo utente: voce del Pannello di controllo e collegamento salvati, verranno rimessi alla fine.' }
if (-not $conAssoc) { Nota 'Hai gia'' "Apri con LoneCode": per non toccare le tue associazioni la prova le salta.' }

# --- istantanea dei tuoi dati personali (non devono cambiare)
function Istantanea([string]$dir) {
    if (-not (Test-Path $dir)) { return '(non esiste)' }
    $f = Get-ChildItem -Recurse -Force -File $dir -ErrorAction SilentlyContinue
    return ('{0} file, ultima modifica {1}' -f @($f).Count, ((@($f) | Measure-Object -Property LastWriteTimeUtc -Maximum).Maximum))
}
$cfg = Join-Path $env:APPDATA 'LoneCode'
$comp = Join-Path $env:LOCALAPPDATA 'LoneCode\compilatori'
$prima = @{ cfg = (Istantanea $cfg); comp = (Istantanea $comp) }

function Attendi([scriptblock]$cond, [int]$secondi) {
    for ($i = 0; $i -lt ($secondi * 4); $i++) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 250 }
    return $false
}

try {
    # ============================================================ installazione
    Nota '== Installazione'
    $argomenti = @('--yes', '--dir', "`"$inst`"", '--desktop', '0', '--assoc', $(if ($conAssoc) { '1' } else { '0' }))
    $p = Start-Process -FilePath $setup -ArgumentList $argomenti -Wait -PassThru
    Prova 'LoneCode-Setup.exe termina senza errori' ($p.ExitCode -eq 0) "codice $($p.ExitCode)"
    foreach ($f in @('LoneCode-App.exe', 'LoneCode-IDE.exe', 'lonecode.exe', 'Uninstall.exe', 'README.md', 'lonecode-terminale.bat', 'file_installati.txt')) {
        Prova "file installato: $f" (Test-Path (Join-Path $inst $f))
    }
    $elenco = @()
    if (Test-Path (Join-Path $inst 'file_installati.txt')) { $elenco = Get-Content (Join-Path $inst 'file_installati.txt') }
    Prova 'file_installati.txt elenca i file e la versione' ((($elenco | Where-Object { $_ -like 'FILE=*' }).Count -ge 6) -and ($elenco -contains "VERSION=$ver"))
    $u = Get-ItemProperty -Path $chiaveUninst -ErrorAction SilentlyContinue
    Prova 'voce nel Pannello di controllo (Programmi)' ($null -ne $u -and $u.DisplayVersion -eq $ver -and $u.InstallLocation -eq $inst) $(if ($u) { "versione $($u.DisplayVersion), autore $($u.Publisher)" } else { 'manca' })
    Prova 'disinstallazione registrata su Uninstall.exe' ($null -ne $u -and ([string]$u.UninstallString).Contains((Join-Path $inst 'Uninstall.exe')))
    $okLnk = $false; $dest = ''
    if (Test-Path $lnk) { $dest = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk).TargetPath; $okLnk = ($dest -eq (Join-Path $inst 'LoneCode-App.exe')) }
    Prova 'collegamento nel menu Start' $okLnk $dest
    if ($conAssoc) {
        $cmd = (Get-ItemProperty -Path "$progid\shell\open\command" -ErrorAction SilentlyContinue).'(default)'
        Prova '"Apri con LoneCode": comando con percorso tra virgolette e "%1"' ($cmd -eq ('"' + (Join-Path $inst 'LoneCode-App.exe') + '" "%1"')) $cmd
        $py = Get-ItemProperty -Path 'HKCU:\Software\Classes\.py\OpenWithProgids' -ErrorAction SilentlyContinue
        Prova '"Apri con LoneCode" per i file .py' ($null -ne $py -and ($py.PSObject.Properties.Name -contains 'LoneCode.File'))
        $bat = Get-ItemProperty -Path 'HKCU:\Software\Classes\.bat\OpenWithProgids' -ErrorAction SilentlyContinue
        Prova 'gli script .bat restano eseguibili (niente "Apri con" su .bat)' (-not ($bat -and ($bat.PSObject.Properties.Name -contains 'LoneCode.File')))
    }
    $v = & (Join-Path $inst 'lonecode.exe') --version
    Prova 'riga di comando installata (lonecode --version)' ("$v" -match [regex]::Escape("v.$ver")) "$v"

    # ======================================================== disinstallazione
    Nota ''
    Nota '== Disinstallazione'
    Set-Content -Path (Join-Path $inst 'mio-file.txt') -Value 'file dell''utente: non va cancellato' -Encoding Ascii
    $p = Start-Process -FilePath (Join-Path $inst 'Uninstall.exe') -ArgumentList @('--yes') -Wait -PassThru
    Prova 'Uninstall.exe parte senza errori' ($p.ExitCode -eq 0) "codice $($p.ExitCode)"
    # continua una copia temporanea: si aspetta che finisca
    $finito = Attendi { -not (Test-Path (Join-Path $inst 'file_installati.txt')) } 60
    Prova 'disinstallazione completata entro un minuto' $finito
    Start-Sleep -Seconds 4
    $resto = @(Get-ChildItem -Force $inst -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
    Prova 'tolti tutti i file di LoneCode' (($resto | Where-Object { $_ -ne 'mio-file.txt' }).Count -eq 0) ($resto -join ', ')
    Prova 'il file dell''utente nella cartella resta' (Test-Path (Join-Path $inst 'mio-file.txt'))
    Prova 'voce del Pannello di controllo tolta' (-not (Test-Path $chiaveUninst))
    Prova 'collegamento del menu Start tolto' (-not (Test-Path $lnk))
    if ($conAssoc) {
        Prova '"Apri con LoneCode" tolto' (-not (Test-Path $progid))
        $py = Get-ItemProperty -Path 'HKCU:\Software\Classes\.py\OpenWithProgids' -ErrorAction SilentlyContinue
        Prova '"Apri con" per .py tolto' (-not ($py -and ($py.PSObject.Properties.Name -contains 'LoneCode.File')))
    }
    $tmpUninst = @(Get-ChildItem -Force $env:TEMP -Filter 'lonecode-uninstall-*.exe' -ErrorAction SilentlyContinue)
    Prova 'nessuna copia temporanea del disinstallatore rimasta' ($tmpUninst.Count -eq 0) (($tmpUninst | ForEach-Object { $_.Name }) -join ', ')

    # ======================================================= modalita' portatile
    Nota ''
    Nota '== Modalita'' portatile'
    New-Item -ItemType Directory -Force -Path $port | Out-Null
    foreach ($f in @('LoneCode-IDE.exe', 'lonecode.exe')) { Copy-Item -Force (Join-Path $PSScriptRoot $f) $port }
    Set-Content -Path (Join-Path $port 'portable.txt') -Value '' -Encoding Ascii
    New-Item -ItemType Directory -Force -Path (Join-Path $port 'compilatori\prova\bin') | Out-Null
    Set-Content -Path (Join-Path $port 'compilatori\percorsi.txt') -Value "prova`tPATH`tprova\bin" -Encoding Ascii
    $env:LONECODE_NO_BROWSER = '1'
    $ide = Start-Process -FilePath (Join-Path $port 'LoneCode-IDE.exe') -WorkingDirectory $port -PassThru
    $dati = Join-Path $port 'dati'
    $partito = Attendi { Test-Path (Join-Path $dati 'indirizzo.txt') } 20
    Prova 'LoneCode portatile parte e tiene i dati in "dati" accanto al programma' $partito
    if (-not $ide.HasExited) { Stop-Process -Id $ide.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item Env:\LONECODE_NO_BROWSER -ErrorAction SilentlyContinue
    $c = & (Join-Path $port 'lonecode.exe') compilatori
    Prova 'portatile: usa la sua cartella "compilatori"' ("$c" -match 'portatile\\compilatori') (("$c" -split "`n")[0])
    Prova 'portatile: nessuna voce nel Pannello di controllo' (-not (Test-Path $chiaveUninst))
    Prova 'portatile: nessun collegamento nel menu Start' (-not (Test-Path $lnk))
}
catch {
    Prova 'la verifica si e'' fermata per un errore' $false $_.Exception.Message
}
finally {
    # ------------------------------------------------- tutto com'era prima
    Nota ''
    Nota '== Ripristino e pulizia'
    if ($avevaUninst -and (Test-Path $backupReg)) { $ErrorActionPreference = 'Continue'; & reg.exe import $backupReg 2>&1 | Out-Null; $ErrorActionPreference = 'Stop'; Prova 'voce del tuo LoneCode installato rimessa' (Test-Path $chiaveUninst) }
    elseif (-not $avevaUninst -and (Test-Path $chiaveUninst)) { Remove-Item -Recurse -Force $chiaveUninst -ErrorAction SilentlyContinue }
    if ($avevaLnk -and (Test-Path $backupLnk)) { Copy-Item -Force $backupLnk $lnk; Prova 'collegamento del tuo LoneCode rimesso' (Test-Path $lnk) }
    $dopo = @{ cfg = (Istantanea $cfg); comp = (Istantanea $comp) }
    Prova "impostazioni personali non toccate ($cfg)" ($dopo.cfg -eq $prima.cfg) $dopo.cfg
    Prova "compilatori portatili non toccati ($comp)" ($dopo.comp -eq $prima.comp) $dopo.comp
    Get-Process -Name 'LoneCode-IDE' -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$prova*" } | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
    Remove-Item -Recurse -Force $prova -ErrorAction SilentlyContinue
    Prova 'cartella di prova cancellata' (-not (Test-Path $prova)) $prova
    Nota ''
    if ($script:errori -eq 0) { Nota 'RISULTATO: tutte le prove superate.' } else { Nota "RISULTATO: $($script:errori) prove non superate (vedi le righe ERRORE)." }
    Salva-Rapporto
}
exit $script:errori
