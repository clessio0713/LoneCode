@echo off
REM Prova installazione, disinstallazione e modalita' portatile di LoneCode (punto 22.4).
REM Prima esegui build-windows.bat. Lavora in una cartella di prova dentro %TEMP% e alla
REM fine la cancella. Il rapporto va in verifica-rapporto.txt.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0verifica-installazione.ps1"
echo.
echo Manda a Claude il file verifica-rapporto.txt (o il suo contenuto).
pause
