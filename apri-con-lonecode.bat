@echo off
setlocal
title LoneCode - Apri con
REM Aggiunge (o toglie) la voce "Apri con LoneCode" in Windows, solo per il tuo utente.
REM Scrive solo in HKEY_CURRENT_USER\Software\Classes: non serve essere amministratore
REM e non cambia le app predefinite (Visual Studio, Blocco note...) a meno che non lo scelga tu.
set "EXE=%~dp0LoneCode-App.exe"
set "EXTS=py pyw java cs go scala sc rb hs ex exs erl hrl fs fsx ml mli clj cljs nim cr groovy gvy rkt scm ss lisp lsp cl vb pas pp adb ads f90 f95 f03 for cob cbl html htm css scss sass less js mjs cjs ts mts cts jsx tsx php vue svelte coffee wat wast graphql gql c h cpp cc cxx hpp hh hxx rs zig asm s d m mm vhd vhdl odin swift kt kts dart smali sh bash zsh fish lua pl pm raku p6 tcl awk sql plsql pks pkb cypher cql rq sparql prisma r jl wl wls sas do ado ipynb mojo md markdown json jsonc yaml yml toml xml xsd xsl xslt ini cfg conf csv tsv tex sty rst adoc asciidoc proto svg properties tf hcl nix dockerfile txt"
REM Script che Windows ESEGUE con il doppio clic: LoneCode non si registra mai per questi,
REM altrimenti Windows chiederebbe con quale app aprirli invece di eseguirli.
set "SCRIPTS= bat cmd ps1 psm1 vbs ahk "

echo.
echo ================== LoneCode: voce "Apri con" ==================
echo.
echo   [1] Aggiungi "Apri con LoneCode" (tasto destro su un file) e LoneCode tra le app
echo       che Windows propone per questi file (anche come app predefinita, se la scegli tu)
echo   [2] Togli tutto quello che aggiunge la scelta 1
echo   [3] Controlla quale LoneCode-App.exe e registrato ora
echo   [0] Esci
echo.
set "S="
set /p S=Scegli 0, 1, 2 o 3 e premi Invio: 
if "%S%"=="1" goto aggiungi
if "%S%"=="2" goto togli
if "%S%"=="3" goto controlla
goto fine

:aggiungi
if not exist "%EXE%" (
  echo Non trovo LoneCode-App.exe in questa cartella: %~dp0
  echo Compila prima con build-windows.bat.
  goto fine
)
reg add "HKCU\Software\Classes\Applications\LoneCode-App.exe" /v FriendlyAppName /d "LoneCode" /f >nul
reg add "HKCU\Software\Classes\Applications\LoneCode-App.exe\shell\open" /v FriendlyAppName /d "LoneCode" /f >nul
reg add "HKCU\Software\Classes\Applications\LoneCode-App.exe\shell\open\command" /ve /d "\"%EXE%\" \"%%1\"" /f >nul
reg add "HKCU\Software\Classes\Applications\LoneCode-App.exe\DefaultIcon" /ve /d "\"%EXE%\",0" /f >nul
REM ProgID: tipo di file "File di codice (LoneCode)" con icona e comando di apertura
reg add "HKCU\Software\Classes\LoneCode.File" /ve /d "File di codice (LoneCode)" /f >nul
reg add "HKCU\Software\Classes\LoneCode.File\DefaultIcon" /ve /d "\"%EXE%\",0" /f >nul
reg add "HKCU\Software\Classes\LoneCode.File\shell\open\command" /ve /d "\"%EXE%\" \"%%1\"" /f >nul
for %%E in (%SCRIPTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithProgids" /v LoneCode.File /f >nul 2>&1
for %%E in (%SCRIPTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithList\LoneCode-App.exe" /f >nul 2>&1
for %%E in (%EXTS%) do reg add "HKCU\Software\Classes\.%%E\OpenWithList\LoneCode-App.exe" /f >nul 2>&1
for %%E in (%EXTS%) do reg add "HKCU\Software\Classes\.%%E\OpenWithProgids" /v LoneCode.File /t REG_NONE /f >nul 2>&1
reg add "HKCU\Software\Classes\*\shell\LoneCode" /ve /d "Apri con LoneCode" /f >nul
reg add "HKCU\Software\Classes\*\shell\LoneCode" /v Icon /d "\"%EXE%\"" /f >nul
reg add "HKCU\Software\Classes\*\shell\LoneCode\command" /ve /d "\"%EXE%\" \"%%1\"" /f >nul
echo.
echo Fatto. Ora tasto destro su un file: "Apri con LoneCode".
echo Su Windows 11 clicca prima "Mostra altre opzioni". LoneCode compare anche in "Apri con".
echo Per usarlo con un doppio clic: tasto destro sul file - Apri con - Scegli un'altra app -
echo LoneCode - "Usa sempre questa app". (Windows non permette ai programmi di diventare
echo predefiniti da soli: la scelta finale e sempre tua.)
echo Se LoneCode e gia aperto, i file aperti dopo vanno nella stessa finestra.
echo Se sposti la cartella di LoneCode, esegui di nuovo la scelta 1 da qui.
goto fine

:controlla
echo.
echo Comando registrato per "Apri con LoneCode":
reg query "HKCU\Software\Classes\Applications\LoneCode-App.exe\shell\open\command" /ve 2>nul || echo   (nessuno: la voce non e stata aggiunta)
echo.
echo Questa cartella: "%EXE%"
echo Se il percorso registrato e diverso (per esempio una versione vecchia), scegli 1.
goto fine

:togli
reg delete "HKCU\Software\Classes\Applications\LoneCode-App.exe" /f >nul 2>&1
for %%E in (%EXTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithList\LoneCode-App.exe" /f >nul 2>&1
for %%E in (%EXTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithProgids" /v LoneCode.File /f >nul 2>&1
for %%E in (%SCRIPTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithProgids" /v LoneCode.File /f >nul 2>&1
for %%E in (%SCRIPTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithList\LoneCode-App.exe" /f >nul 2>&1
reg delete "HKCU\Software\Classes\LoneCode.File" /f >nul 2>&1
reg delete "HKCU\Software\Classes\*\shell\LoneCode" /f >nul 2>&1
echo Voce tolta. Non ho cambiato altro (se avevi scelto LoneCode come app predefinita,
echo Windows ti chiedera di nuovo con quale app aprire quei file).

:fine
echo.
pause
endlocal
