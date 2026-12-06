@echo off
REM Compila LoneCode per Windows. Serve Rust (https://rustup.rs) e internet (prima volta).
echo [1/3] Compilo il motore di LoneCode...
cargo build --release -p lonecode-app -p lonecode-cli
if errorlevel 1 goto errore
copy /Y target\release\lonecode-ide.exe LoneCode-IDE.exe >nul
if errorlevel 1 goto aperto
copy /Y target\release\lonecode.exe lonecode.exe >nul
if errorlevel 1 goto aperto
echo.
echo [2/3] Compilo LoneCode-App.exe: la finestra di LoneCode con l'icona di LoneCode.
echo       (la prima volta scarica alcune librerie e puo richiedere vari minuti)
cargo build --release --manifest-path window\Cargo.toml
if errorlevel 1 goto errore_finestra
copy /Y window\target\release\LoneCode-App.exe LoneCode-App.exe >nul
if errorlevel 1 goto aperto
:installatore
echo.
echo [3/3] Creo LoneCode-Setup.exe: l'installatore con TUTTO dentro (un solo file).
REM "copy" conserva la data dei file: Cargo potrebbe credere che i programmi non siano
REM cambiati e mettere nell'installatore quelli vecchi. Si ricompila sempre l'installatore.
cargo clean --release -p lonecode-setup >nul 2>&1
set "LONECODE_PAYLOAD_DIR=%~dp0"
cargo build --release -p lonecode-setup
if errorlevel 1 goto errore
set "LONECODE_PAYLOAD_DIR="
copy /Y target\release\lonecode-setup.exe LoneCode-Setup.exe >nul
if errorlevel 1 goto aperto
echo.
echo FATTO. Fai doppio clic su LoneCode-App.exe: e il tuo programma, in una finestra tutta sua.
echo (Non si apre Edge ne Chrome. Usa il componente WebView2 di Windows, gia presente
echo  in Windows 10 e 11, per disegnare l'interfaccia.)
echo.
echo LoneCode-Setup.exe contiene tutto: puoi copiarlo da solo su un altro PC o su una
echo chiavetta e installare LoneCode con un doppio clic (menu Start, Pannello di controllo,
echo Uninstall.exe nella cartella di installazione).
pause
exit /b 0

:aperto
echo.
echo Non riesco a sostituire un programma di LoneCode in questa cartella: probabilmente
echo LoneCode e' aperto. Chiudi tutte le finestre di LoneCode e lancia di nuovo build-windows.bat.
echo (Niente e' stato perso: i programmi nuovi sono gia' compilati, va solo ripetuta la copia.)
pause
exit /b 1

:errore_finestra
echo.
echo La finestra di LoneCode non si e compilata. Copia tutto il testo dell'errore qui sopra
echo e mandalo a Claude. Nel frattempo LoneCode-IDE.exe funziona, ma si apre con Edge o Chrome.
pause
exit /b 1

:errore
echo.
echo Compilazione non riuscita. Copia il testo dell'errore e mandalo a Claude.
pause
exit /b 1
