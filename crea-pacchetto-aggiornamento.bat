@echo off
REM Crea il pacchetto di aggiornamento di LoneCode da pubblicare in una release GitHub.
REM Prima esegui build-windows.bat. Risultato nella cartella "pacchetto-release":
REM   LoneCode-windows-x64.zip          (i programmi + file VERSION)
REM   LoneCode-windows-x64.zip.sha256   (impronta SHA-256 da pubblicare insieme)
REM   LoneCode-Setup.exe + .sha256      (per chi ha installato LoneCode con l'installatore)
cd /d "%~dp0"
if not exist LoneCode-App.exe goto manca
if not exist lonecode.exe goto manca
REM lonecode.exe deve essere il programma a riga di comando (meno di 3 MB), non la finestra di LoneCode
for %%f in (lonecode.exe) do if %%~zf GTR 3000000 goto scambiato
set "VER="
REM La versione si legge da Cargo.toml (senza avviare nessun programma)
for /f "tokens=3" %%v in ('findstr /b /c:"version = " Cargo.toml') do set "VER=%%~v"
if not defined VER goto manca
set "VER=%VER:v.=%"
echo Versione: %VER%
if exist pacchetto-release rmdir /s /q pacchetto-release
mkdir pacchetto-release\contenuto
copy /Y LoneCode-App.exe pacchetto-release\contenuto\ >nul
copy /Y lonecode.exe pacchetto-release\contenuto\ >nul
if exist LoneCode-IDE.exe copy /Y LoneCode-IDE.exe pacchetto-release\contenuto\ >nul
copy /Y apri-con-lonecode.bat pacchetto-release\contenuto\ >nul
copy /Y uninstalla-lonecode.bat pacchetto-release\contenuto\ >nul
if exist lonecode-terminale.bat copy /Y lonecode-terminale.bat pacchetto-release\contenuto\ >nul
if exist GUIDA-AGGIORNAMENTI.md copy /Y GUIDA-AGGIORNAMENTI.md pacchetto-release\contenuto\ >nul
copy /Y README.md pacchetto-release\contenuto\ >nul
> pacchetto-release\contenuto\VERSION echo version=%VER%
>> pacchetto-release\contenuto\VERSION echo platform=windows-x64
powershell -NoProfile -ExecutionPolicy Bypass -Command "Compress-Archive -Path 'pacchetto-release\contenuto\*' -DestinationPath 'pacchetto-release\LoneCode-windows-x64.zip' -Force; $h=(Get-FileHash 'pacchetto-release\LoneCode-windows-x64.zip' -Algorithm SHA256).Hash.ToLower(); Set-Content -Path 'pacchetto-release\LoneCode-windows-x64.zip.sha256' -Value ($h + '  LoneCode-windows-x64.zip') -Encoding ascii; Write-Host ('SHA-256: ' + $h)"
if errorlevel 1 goto errore
rmdir /s /q pacchetto-release\contenuto
if not exist LoneCode-Setup.exe goto nosetup
copy /Y LoneCode-Setup.exe pacchetto-release\ >nul
powershell -NoProfile -ExecutionPolicy Bypass -Command "$h=(Get-FileHash 'pacchetto-release\LoneCode-Setup.exe' -Algorithm SHA256).Hash.ToLower(); Set-Content -Path 'pacchetto-release\LoneCode-Setup.exe.sha256' -Value ($h + '  LoneCode-Setup.exe') -Encoding ascii; Write-Host ('SHA-256 installatore: ' + $h)"
if errorlevel 1 goto errore
goto fatto
:nosetup
echo ATTENZIONE: manca LoneCode-Setup.exe ^(lo crea build-windows.bat^): chi ha installato LoneCode con l'installatore non potra' aggiornare dal programma.
:fatto
echo.
echo FATTO. Nella release GitHub "v.%VER%" carica TUTTI i file della cartella pacchetto-release.
echo Guida completa: GUIDA-AGGIORNAMENTI.md
pause
exit /b 0
:scambiato
echo.
echo lonecode.exe qui e' la finestra di LoneCode, non il programma a riga di comando
echo ^(succedeva con crea-LoneCode-exe.bat delle versioni fino alla 0.1.35^).
echo Lancia di nuovo build-windows.bat, poi questo file.
pause
exit /b 1

:manca
echo Mancano LoneCode-App.exe o lonecode.exe: esegui prima build-windows.bat.
pause
exit /b 1
:errore
echo Creazione del pacchetto non riuscita.
pause
exit /b 1
