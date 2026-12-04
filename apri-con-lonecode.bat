@echo off
setlocal
title LoneCode - Apri con
REM Aggiunge (o toglie) la voce "Apri con LoneCode" in Windows, solo per il tuo utente.
REM Scrive solo in HKEY_CURRENT_USER\Software\Classes: non serve essere amministratore
REM e non cambia le app predefinite (Visual Studio, Blocco note...) a meno che non lo scelga tu.
set "EXE=%~dp0LoneCode-App.exe"
set "EXTS=py js ts tsx jsx rs go c h cpp hpp cs java kt swift rb php lua pl sh bat ps1 sql html css json xml yml yaml toml md txt ini cfg"

echo.
echo ================== LoneCode: voce "Apri con" ==================
echo.
echo   [1] Aggiungi "Apri con LoneCode" (tasto destro su un file)
echo   [2] Togli la voce
echo   [0] Esci
echo.
set "S="
set /p S=Scegli 0, 1 o 2 e premi Invio: 
if "%S%"=="1" goto aggiungi
if "%S%"=="2" goto togli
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
for %%E in (%EXTS%) do reg add "HKCU\Software\Classes\.%%E\OpenWithList\LoneCode-App.exe" /f >nul 2>&1
reg add "HKCU\Software\Classes\*\shell\LoneCode" /ve /d "Apri con LoneCode" /f >nul
reg add "HKCU\Software\Classes\*\shell\LoneCode" /v Icon /d "\"%EXE%\"" /f >nul
reg add "HKCU\Software\Classes\*\shell\LoneCode\command" /ve /d "\"%EXE%\" \"%%1\"" /f >nul
echo.
echo Fatto. Ora tasto destro su un file: "Apri con LoneCode".
echo Su Windows 11 clicca prima "Mostra altre opzioni". LoneCode compare anche in "Apri con".
echo Per usarlo con un doppio clic: tasto destro sul file - Apri con - Scegli un'altra app -
echo LoneCode - "Usa sempre questa app".
goto fine

:togli
reg delete "HKCU\Software\Classes\Applications\LoneCode-App.exe" /f >nul 2>&1
for %%E in (%EXTS%) do reg delete "HKCU\Software\Classes\.%%E\OpenWithList\LoneCode-App.exe" /f >nul 2>&1
reg delete "HKCU\Software\Classes\*\shell\LoneCode" /f >nul 2>&1
echo Voce tolta. Non ho cambiato altro.

:fine
echo.
pause
endlocal
