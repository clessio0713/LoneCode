@echo off
REM Crea "LoneCode completo" (programma + compilatori portatili) nella cartella pacchetto-completo.
REM Prima esegui build-windows.bat. Servono internet e alcuni GB liberi su disco.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0crea-pacchetto-completo.ps1"
if errorlevel 1 (
  echo.
  echo Il pacchetto completo non e' stato creato. Copia il testo qui sopra e mandalo a Claude.
)
pause
