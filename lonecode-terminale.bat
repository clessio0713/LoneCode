@echo off
cd /d "%~dp0"
title LoneCode
if not exist "%~dp0lonecode.exe" (
  echo Non trovo lonecode.exe in questa cartella.
  echo Prima esegui build-windows.bat, poi riapri questo file.
  pause
  exit /b 1
)
set "PATH=%~dp0;%PATH%"
REM Compilatori portatili di LoneCode (cartella "compilatori"): solo per questa finestra
for /f "usebackq delims=" %%l in (`"%~dp0lonecode.exe" compilatori --cmd`) do %%l
echo.
echo  LoneCode - terminale
echo.
echo  Prova questi comandi:
echo    lonecode toolchains
echo    lonecode compilatori
echo    lonecode scan C:\percorso\cartella
echo    lonecode search C:\percorso\cartella testo
echo    lonecode           (elenco di tutti i comandi)
echo.
cmd /k
