@echo off
REM Crea solo LoneCode.exe (Windows 10/11 a 64 bit): la finestra di LoneCode,
REM un unico file da copiare e avviare dove vuoi. Serve Rust (https://rustup.rs).
cd /d "%~dp0"
echo Compilo LoneCode.exe (64 bit)...
echo (la prima volta scarica alcune librerie e puo richiedere vari minuti)
cargo build --release --target x86_64-pc-windows-msvc --manifest-path window\Cargo.toml
if errorlevel 1 goto errore
copy /Y window\target\x86_64-pc-windows-msvc\release\LoneCode-App.exe LoneCode.exe >nul
if errorlevel 1 goto errore
echo.
echo FATTO: LoneCode.exe e pronto in questa cartella.
echo Funziona da solo anche su altri PC con Windows 10 o 11 a 64 bit
echo (usa WebView2, gia presente in Windows 11 e nei Windows 10 aggiornati).
pause
exit /b 0

:errore
echo.
echo Compilazione non riuscita. Copia il testo dell'errore e mandalo a Claude.
pause
exit /b 1
