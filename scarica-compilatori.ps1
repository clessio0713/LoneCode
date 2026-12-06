<#
  LoneCode - scarica-compilatori.ps1  (autore: Clessio Barone)

  Scarica compilatori e interpreti in versione PORTATILE dai siti ufficiali e li
  mette nella cartella indicata (di solito "compilatori" accanto a LoneCode,
  oppure %LOCALAPPDATA%\LoneCode\compilatori). Non installa niente nel sistema:
  niente registro, niente PATH di Windows. LoneCode legge "percorsi.txt" e mette
  queste cartelle nel PATH solo dei programmi che avvia lui.

  Ogni file scaricato viene controllato con l'impronta (SHA-256 o SHA-512)
  pubblicata dal sito ufficiale o da GitHub: se non corrisponde, il file viene
  scartato e quel linguaggio NON viene installato.

  Uso:
    powershell -ExecutionPolicy Bypass -File scarica-compilatori.ps1 -Lingue go,java -Cartella C:\LoneCode\compilatori
    powershell -ExecutionPolicy Bypass -File scarica-compilatori.ps1 -Lingue tutti   -Cartella C:\LoneCode\compilatori
    powershell -ExecutionPolicy Bypass -File scarica-compilatori.ps1 -Elenco

  Codice di uscita: 0 = tutto installato; altrimenti il numero di linguaggi non riusciti.
#>
param(
    [string]$Lingue = "",
    [string]$Cartella = "",
    [switch]$Elenco
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # senza, Invoke-WebRequest e' lentissimo
try { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 } catch { }

# chiave -> descrizione (l'ordine conta: node prima di typescript, java prima di kotlin)
$Catalogo = [ordered]@{
    'c'          = 'C e C++ (GCC di WinLibs, MinGW-w64 UCRT)'
    'rust'       = 'Rust (rustup, toolchain GNU: non serve Visual Studio)'
    'python'     = 'Python 3.13 (pacchetto ufficiale NuGet, con pip)'
    'node'       = 'Node.js (ultima LTS)'
    'typescript' = 'TypeScript (tsc, con npm: serve Node.js)'
    'go'         = 'Go'
    'java'       = 'Java (Eclipse Temurin JDK 25)'
    'kotlin'     = 'Kotlin (compilatore da riga di comando: serve Java)'
    'dotnet'     = 'C# / .NET SDK (ultima LTS)'
    'php'        = 'PHP (ultima versione, NTS x64)'
    'perl'       = 'Perl (Strawberry Perl portatile)'
    'zig'        = 'Zig'
    'deno'       = 'Deno (esegue anche TypeScript)'
    'julia'      = 'Julia'
    'dart'       = 'Dart SDK'
    'sass'       = 'Sass (SCSS, con npm: serve Node.js)'
    'less'       = 'Less (con npm: serve Node.js)'
    'coffeescript' = 'CoffeeScript (con npm: serve Node.js)'
    'wabt'       = 'WebAssembly Binary Toolkit (wat2wasm)'
    'jupyter'    = 'Jupyter (con pip, in una cartella sua: serve Python)'
}

if ($Elenco) {
    foreach ($k in $Catalogo.Keys) { Write-Host ("{0,-11} {1}" -f $k, $Catalogo[$k]) }
    Write-Host ""
    Write-Host "Non disponibili in versione portatile (usa winget da LoneCode o il sito ufficiale):"
    Write-Host "Swift, Ruby, Lua, R, Elixir, Haskell, PowerShell 7 e gli altri strumenti installati con winget."
    exit 0
}

if (-not $Cartella) { Write-Host "Manca -Cartella (dove mettere i compilatori)."; exit 100 }
if (-not $Lingue)   { Write-Host "Manca -Lingue (per esempio: go,java oppure tutti)."; exit 100 }

$Cartella = [IO.Path]::GetFullPath($Cartella)
New-Item -ItemType Directory -Force -Path $Cartella | Out-Null
$Tmp = Join-Path $Cartella '.scaricamenti'
$Manifest = Join-Path $Cartella 'percorsi.txt'
$Ua = @{ 'User-Agent' = 'LoneCode-scarica-compilatori' }

$richieste = @()
foreach ($l in ($Lingue -split '[,; ]+')) {
    $l = $l.Trim().ToLower()
    if (-not $l) { continue }
    if ($l -eq 'tutti') { $richieste += $Catalogo.Keys; continue }
    if (-not $Catalogo.Contains($l)) { Write-Host "Linguaggio sconosciuto: '$l'. Usa -Elenco per vedere quelli disponibili."; exit 100 }
    $richieste += $l
}
# ordine del catalogo, senza doppioni
$richieste = @($Catalogo.Keys | Where-Object { $richieste -contains $_ })

# ------------------------------------------------------------------ funzioni

function Leggi-Json([string]$url) {
    Invoke-RestMethod -Uri $url -UseBasicParsing -Headers $Ua
}

function Leggi-Testo([string]$url) {
    $r = Invoke-WebRequest -Uri $url -UseBasicParsing -Headers $Ua
    if ($r.Content -is [byte[]]) { return [Text.Encoding]::UTF8.GetString($r.Content) }
    return [string]$r.Content
}

function Scarica([string]$url, [string]$nome) {
    New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
    $f = Join-Path $Tmp $nome
    Write-Host "  scarico $url"
    Invoke-WebRequest -Uri $url -OutFile $f -UseBasicParsing -Headers $Ua
    return $f
}

function Da-Hex([string]$hex) {
    $b = New-Object byte[] ($hex.Length / 2)
    for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($hex.Substring($i * 2, 2), 16) }
    return ,$b
}

# Avvia un programma e mostra il suo output. PowerShell 5, quando l'output e' catturato,
# tratterebbe come errori le righe che il programma scrive su stderr (avvisi, avanzamento):
# qui conta solo il codice di uscita. Restituisce il codice di uscita.
function Esegui([string]$exe, [string[]]$argomenti) {
    $vecchia = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $exe @argomenti 2>&1 | ForEach-Object { Write-Host "    $_" }
        $codice = $LASTEXITCODE
    } finally { $ErrorActionPreference = $vecchia }
    return $codice
}

# Confronta l'impronta del file con quella ufficiale (esadecimale, o base64 per NuGet).
function Controlla([string]$file, [string]$algoritmo, [string]$atteso, [switch]$Base64) {
    $h = (Get-FileHash -Path $file -Algorithm $algoritmo).Hash
    if ($Base64) { $calc = [Convert]::ToBase64String((Da-Hex $h)); $ok = ($calc -ceq $atteso.Trim()) }
    else { $ok = ($h.ToLower() -eq $atteso.Trim().ToLower()) }
    if (-not $atteso -or -not $ok) {
        Remove-Item -Force $file -ErrorAction SilentlyContinue
        throw "l'impronta $algoritmo del file scaricato non corrisponde a quella ufficiale: file scartato (scaricamento rovinato o file non originale)"
    }
    Write-Host "  impronta $algoritmo verificata"
}

# Ultima release di un progetto GitHub: l'impronta SHA-256 la da' GitHub stesso (campo digest).
function Da-GitHub([string]$repo, [string]$modello) {
    $r = Leggi-Json "https://api.github.com/repos/$repo/releases/latest"
    $a = $r.assets | Where-Object { $_.name -match $modello } | Select-Object -First 1
    if (-not $a) { throw "nella release $($r.tag_name) di $repo non trovo il file atteso" }
    if (-not $a.digest -or -not ([string]$a.digest).StartsWith('sha256:')) { throw "GitHub non indica l'impronta di $($a.name): non lo scarico" }
    return @{ url = $a.browser_download_url; sha = ([string]$a.digest).Substring(7); nome = $a.name; versione = $r.tag_name }
}

# Estrae l'archivio nella cartella <Cartella>\<nome>. Se l'archivio contiene una sola
# cartella principale (es. go\, jdk-25...\), il suo contenuto diventa <nome>.
function Estrai([string]$archivio, [string]$nome) {
    $dest = Join-Path $Cartella $nome
    $tmpx = Join-Path $Tmp ("x-" + $nome)
    if (Test-Path $tmpx) { Remove-Item -Recurse -Force $tmpx }
    New-Item -ItemType Directory -Force -Path $tmpx | Out-Null
    $tar = Join-Path $env:SystemRoot 'System32\tar.exe'
    Write-Host "  estraggo..."
    if (Test-Path $tar) {
        $c = Esegui $tar @('-xf', $archivio, '-C', $tmpx)
        if ($c -ne 0) { throw "estrazione non riuscita (tar, codice $c)" }
    } else {
        $zip = $archivio
        if (-not $zip.EndsWith('.zip')) { $zip = "$archivio.zip"; Move-Item -Force $archivio $zip }
        Expand-Archive -Path $zip -DestinationPath $tmpx -Force
    }
    $voci = @(Get-ChildItem -Force $tmpx)
    $sorgente = $tmpx
    if ($voci.Count -eq 1 -and $voci[0].PSIsContainer) { $sorgente = $voci[0].FullName }
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    Move-Item -Path $sorgente -Destination $dest
    if (Test-Path $tmpx) { Remove-Item -Recurse -Force $tmpx -ErrorAction SilentlyContinue }
    Remove-Item -Force $archivio -ErrorAction SilentlyContinue
    return $dest
}

# Aggiorna percorsi.txt: toglie le righe di quel linguaggio e aggiunge quelle nuove.
function Registra([string]$lingua, [string[]]$righe) {
    $vecchie = @()
    if (Test-Path $Manifest) {
        $vecchie = @(Get-Content $Manifest | Where-Object { $_ -and -not $_.StartsWith('#') -and -not $_.StartsWith("$lingua`t") })
    }
    $testa = @(
        '# LoneCode - compilatori portatili. Scritto da scarica-compilatori.ps1: non modificarlo a mano.',
        '# Formato: linguaggio<TAB>PATH<TAB>cartella   oppure   linguaggio<TAB>ENV<TAB>VARIABILE<TAB>cartella'
    )
    $nuove = $righe | ForEach-Object { "$lingua`t$_" }
    Set-Content -Path $Manifest -Value ($testa + $vecchie + $nuove) -Encoding Ascii
}

# Pacchetto npm in una cartella sua (<Cartella>\<chiave>). npm controlla da solo
# l'integrita' di ogni pacchetto (campo integrity, SHA-512).
function Da-Npm([string]$chiave, [string]$pacchetto) {
    $npm = Join-Path $Cartella 'node\npm.cmd'
    if (-not (Test-Path $npm)) {
        $c = Get-Command npm.cmd -ErrorAction SilentlyContinue
        if (-not $c) { throw "serve Node.js (con npm): installa prima Node.js" }
        $npm = $c.Source
    }
    $dest = Join-Path $Cartella $chiave
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    $c = Esegui $npm @('install', '-g', $pacchetto, '--prefix', $dest, '--no-fund', '--no-audit')
    if ($c -ne 0) { throw "npm non e' riuscito (codice $c)" }
    Registra $chiave @("PATH`t$chiave")
    return $pacchetto
}

# ------------------------------------------------------------ un linguaggio

function Installa([string]$k) {
    switch ($k) {
        'c' {
            $g = Da-GitHub 'brechtsanders/winlibs_mingw' '^winlibs-x86_64-posix-seh-gcc-[0-9.]+-mingw-w64ucrt-[0-9.]+-r[0-9]+\.zip$'
            $f = Scarica $g.url $g.nome; Controlla $f 'SHA256' $g.sha
            Estrai $f 'c' | Out-Null
            Registra 'c' @("PATH`tc\bin")
            return "GCC ($($g.versione))"
        }
        'rust' {
            $url = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe'
            $sha = ((Leggi-Testo "$url.sha256").Trim() -split '\s+')[0]
            $f = Scarica $url 'rustup-init.exe'; Controlla $f 'SHA256' $sha
            $base = Join-Path $Cartella 'rust'
            if (Test-Path $base) { Remove-Item -Recurse -Force $base }
            $env:RUSTUP_HOME = Join-Path $base 'rustup'
            $env:CARGO_HOME = Join-Path $base 'cargo'
            Write-Host "  installo la toolchain stabile (scarica circa 300 MB)..."
            $c = Esegui $f @('-y', '--no-modify-path', '--default-host', 'x86_64-pc-windows-gnu', '--default-toolchain', 'stable', '--profile', 'default')
            if ($c -ne 0) { throw "rustup-init non e' riuscito (codice $c)" }
            Remove-Item -Force $f -ErrorAction SilentlyContinue
            Registra 'rust' @("PATH`trust\cargo\bin", "ENV`tRUSTUP_HOME`trust\rustup", "ENV`tCARGO_HOME`trust\cargo")
            return 'Rust stabile (GNU)'
        }
        'python' {
            $vers = (Leggi-Json 'https://api.nuget.org/v3-flatcontainer/python/index.json').versions |
                Where-Object { $_ -match '^3\.13\.[0-9]+$' } | Sort-Object { [version]$_ }
            $v = @($vers)[-1]
            if (-not $v) { throw "NuGet non ha versioni 3.13 di Python" }
            $foglia = Leggi-Json "https://api.nuget.org/v3/registration5-semver1/python/$v.json"
            $cat = Leggi-Json $foglia.catalogEntry
            if ($cat.packageHashAlgorithm -ne 'SHA512') { throw "NuGet indica un'impronta di tipo inatteso" }
            $f = Scarica "https://api.nuget.org/v3-flatcontainer/python/$v/python.$v.nupkg" "python.$v.zip"
            Controlla $f 'SHA512' $cat.packageHash -Base64
            $tmpx = Join-Path $Tmp 'x-pythonpkg'
            if (Test-Path $tmpx) { Remove-Item -Recurse -Force $tmpx }
            New-Item -ItemType Directory -Force -Path $tmpx | Out-Null
            Expand-Archive -Path $f -DestinationPath $tmpx -Force
            $dest = Join-Path $Cartella 'python'
            if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
            Move-Item (Join-Path $tmpx 'tools') $dest
            Remove-Item -Recurse -Force $tmpx, $f -ErrorAction SilentlyContinue
            Write-Host "  preparo pip..."
            $c = Esegui (Join-Path $dest 'python.exe') @('-m', 'ensurepip', '--default-pip')
            if ($c -ne 0) { Write-Host "  (pip non preparato: Python funziona lo stesso)" }
            New-Item -ItemType Directory -Force -Path (Join-Path $dest 'Scripts') | Out-Null
            Registra 'python' @("PATH`tpython", "PATH`tpython\Scripts")
            return "Python $v"
        }
        'node' {
            $r = (Leggi-Json 'https://nodejs.org/dist/index.json') | Where-Object { $_.lts -ne $false } | Select-Object -First 1
            $v = $r.version
            $nome = "node-$v-win-x64.zip"
            $riga = (Leggi-Testo "https://nodejs.org/dist/$v/SHASUMS256.txt") -split "`n" | Where-Object { $_ -match ("\s" + [regex]::Escape($nome) + "\s*$") } | Select-Object -First 1
            if (-not $riga) { throw "SHASUMS256.txt di Node.js non contiene $nome" }
            $f = Scarica "https://nodejs.org/dist/$v/$nome" $nome; Controlla $f 'SHA256' (($riga.Trim() -split '\s+')[0])
            Estrai $f 'node' | Out-Null
            Registra 'node' @("PATH`tnode")
            return "Node.js $v"
        }
        'typescript' { return (Da-Npm 'typescript' 'typescript') }
        'sass' { return (Da-Npm 'sass' 'sass') }
        'less' { return (Da-Npm 'less' 'less') }
        'coffeescript' { return (Da-Npm 'coffeescript' 'coffeescript') }
        'wabt' {
            $g = Da-GitHub 'WebAssembly/wabt' '^wabt-[0-9.]+-windows-x64\.tar\.gz$'
            $f = Scarica $g.url $g.nome; Controlla $f 'SHA256' $g.sha
            Estrai $f 'wabt' | Out-Null
            Registra 'wabt' @("PATH`twabt\bin")
            return "WABT $($g.versione)"
        }
        'jupyter' {
            $py = Join-Path $Cartella 'python\python.exe'
            if (-not (Test-Path $py)) {
                $c = Get-Command python.exe -ErrorAction SilentlyContinue | Where-Object { $_.Source -notmatch '\\WindowsApps\\' } | Select-Object -First 1
                if (-not $c) { throw "serve Python: installa prima Python" }
                $py = $c.Source
            }
            $dest = Join-Path $Cartella 'jupyter'
            if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
            Write-Host "  creo un ambiente Python separato..."
            $c = Esegui $py @('-m', 'venv', $dest)
            if ($c -ne 0) { throw "python -m venv non e' riuscito (codice $c)" }
            Write-Host "  installo Jupyter con pip (pacchetti da pypi.org, via HTTPS)..."
            $c = Esegui (Join-Path $dest 'Scripts\python.exe') @('-m', 'pip', 'install', '--disable-pip-version-check', 'jupyter')
            if ($c -ne 0) { throw "pip non e' riuscito (codice $c)" }
            Registra 'jupyter' @("PATH`tjupyter\Scripts")
            return 'Jupyter'
        }
        'go' {
            $rel = (Leggi-Json 'https://go.dev/dl/?mode=json') | Where-Object { $_.stable } | Select-Object -First 1
            $x = $rel.files | Where-Object { $_.os -eq 'windows' -and $_.arch -eq 'amd64' -and $_.kind -eq 'archive' } | Select-Object -First 1
            if (-not $x) { throw "go.dev non elenca l'archivio per Windows" }
            $f = Scarica "https://go.dev/dl/$($x.filename)" $x.filename; Controlla $f 'SHA256' $x.sha256
            Estrai $f 'go' | Out-Null
            Registra 'go' @("PATH`tgo\bin")
            return $rel.version
        }
        'java' {
            $a = @(Leggi-Json 'https://api.adoptium.net/v3/assets/latest/25/hotspot?architecture=x64&image_type=jdk&os=windows&vendor=eclipse')
            $p = $a[0].binary.package
            if (-not $p -or -not $p.link.EndsWith('.zip')) { throw "Adoptium non indica lo zip del JDK" }
            $f = Scarica $p.link $p.name; Controlla $f 'SHA256' $p.checksum
            Estrai $f 'java' | Out-Null
            Registra 'java' @("PATH`tjava\bin", "ENV`tJAVA_HOME`tjava")
            return "Java $($a[0].release_name)"
        }
        'kotlin' {
            $g = Da-GitHub 'JetBrains/kotlin' '^kotlin-compiler-[0-9.]+\.zip$'
            $f = Scarica $g.url $g.nome; Controlla $f 'SHA256' $g.sha
            Estrai $f 'kotlin' | Out-Null
            Registra 'kotlin' @("PATH`tkotlin\bin")
            return "Kotlin $($g.versione)"
        }
        'dotnet' {
            $idx = Leggi-Json 'https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/releases-index.json'
            $ch = $idx.'releases-index' | Where-Object { $_.'release-type' -eq 'lts' -and $_.'support-phase' -eq 'active' } | Select-Object -First 1
            if (-not $ch) { throw "nessuna versione LTS di .NET attiva" }
            $rel = Leggi-Json $ch.'releases.json'
            $sdk = $rel.releases[0].sdk
            $x = $sdk.files | Where-Object { $_.rid -eq 'win-x64' -and $_.name -like '*.zip' } | Select-Object -First 1
            if (-not $x) { throw "Microsoft non elenca lo zip dell'SDK per Windows x64" }
            $f = Scarica $x.url "dotnet-sdk-$($sdk.version).zip"; Controlla $f 'SHA512' $x.hash
            Estrai $f 'dotnet' | Out-Null
            Registra 'dotnet' @("PATH`tdotnet", "ENV`tDOTNET_ROOT`tdotnet")
            return ".NET SDK $($sdk.version)"
        }
        'php' {
            $j = Leggi-Json 'https://windows.php.net/downloads/releases/releases.json'
            $k2 = $j.PSObject.Properties.Name | Where-Object { $_ -match '^[0-9]+\.[0-9]+$' } | Sort-Object { [version]$_ } -Descending | Select-Object -First 1
            $o = $j.$k2
            $z = $null
            foreach ($b in @('nts-vs17-x64', 'nts-vs16-x64')) { if ($o.$b -and $o.$b.zip) { $z = $o.$b.zip; break } }
            if (-not $z) { throw "windows.php.net non elenca lo zip NTS x64 di PHP $k2" }
            $f = Scarica "https://windows.php.net/downloads/releases/$($z.path)" $z.path; Controlla $f 'SHA256' $z.sha256
            Estrai $f 'php' | Out-Null
            Registra 'php' @("PATH`tphp")
            return "PHP $($o.version)"
        }
        'perl' {
            $g = Da-GitHub 'StrawberryPerl/Perl-Dist-Strawberry' '^strawberry-perl-[0-9.]+-64bit-portable\.zip$'
            $f = Scarica $g.url $g.nome; Controlla $f 'SHA256' $g.sha
            $dest = Estrai $f 'perl'
            $rel = Join-Path $dest 'relocation.pl.bat'
            if (Test-Path $rel) { Write-Host "  adatto Perl alla nuova cartella..."; Esegui 'cmd.exe' @('/c', $rel) | Out-Null }
            Registra 'perl' @("PATH`tperl\perl\bin", "PATH`tperl\perl\site\bin")
            return "Strawberry Perl $($g.versione)"
        }
        'zig' {
            $j = Leggi-Json 'https://ziglang.org/download/index.json'
            $v = $j.PSObject.Properties.Name | Where-Object { $_ -match '^[0-9]+\.[0-9]+\.[0-9]+$' } | Sort-Object { [version]$_ } -Descending | Select-Object -First 1
            $o = $j.$v.'x86_64-windows'
            if (-not $o) { throw "ziglang.org non elenca Zig $v per Windows" }
            $f = Scarica $o.tarball ([IO.Path]::GetFileName($o.tarball)); Controlla $f 'SHA256' $o.shasum
            Estrai $f 'zig' | Out-Null
            Registra 'zig' @("PATH`tzig")
            return "Zig $v"
        }
        'deno' {
            $g = Da-GitHub 'denoland/deno' '^deno-x86_64-pc-windows-msvc\.zip$'
            $f = Scarica $g.url $g.nome; Controlla $f 'SHA256' $g.sha
            Estrai $f 'deno' | Out-Null
            Registra 'deno' @("PATH`tdeno")
            return "Deno $($g.versione)"
        }
        'julia' {
            $j = Leggi-Json 'https://julialang-s3.julialang.org/bin/versions.json'
            $v = $j.PSObject.Properties.Name | Where-Object { $_ -match '^[0-9]+\.[0-9]+\.[0-9]+$' -and $j.$_.stable } | Sort-Object { [version]$_ } -Descending | Select-Object -First 1
            $x = $j.$v.files | Where-Object { $_.os -eq 'winnt' -and $_.arch -eq 'x86_64' -and $_.kind -eq 'archive' -and $_.extension -eq 'zip' } | Select-Object -First 1
            if (-not $x) { throw "julialang.org non elenca lo zip di Julia $v" }
            $f = Scarica $x.url ([IO.Path]::GetFileName($x.url)); Controlla $f 'SHA256' $x.sha256
            Estrai $f 'julia' | Out-Null
            Registra 'julia' @("PATH`tjulia\bin")
            return "Julia $v"
        }
        'dart' {
            $v = (Leggi-Json 'https://storage.googleapis.com/dart-archive/channels/stable/release/latest/VERSION').version
            $url = "https://storage.googleapis.com/dart-archive/channels/stable/release/$v/sdk/dartsdk-windows-x64-release.zip"
            $sha = ((Leggi-Testo "$url.sha256sum").Trim() -split '\s+')[0]
            $f = Scarica $url 'dartsdk-windows-x64-release.zip'; Controlla $f 'SHA256' $sha
            Estrai $f 'dart' | Out-Null
            Registra 'dart' @("PATH`tdart\bin")
            return "Dart $v"
        }
    }
}

# ------------------------------------------------------------------- avvio

Write-Host "LoneCode - compilatori portatili in: $Cartella"
Write-Host ("Da preparare: " + ($richieste -join ', '))
Write-Host ""
$falliti = @()
$riusciti = @()
foreach ($k in $richieste) {
    Write-Host "== $($Catalogo[$k])"
    try {
        $v = Installa $k
        $riusciti += "$k ($v)"
        Write-Host "  OK: $v"
    } catch {
        $falliti += $k
        Write-Host "  ERRORE: $($_.Exception.Message)"
    }
    Write-Host ""
}
if (Test-Path $Tmp) { Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue }
Write-Host ("Pronti: " + $riusciti.Count + " su " + $richieste.Count)
if ($falliti.Count) { Write-Host ("Non riusciti: " + ($falliti -join ', ') + " (controlla la connessione e riprova: quelli gia' pronti restano)") }
exit $falliti.Count
