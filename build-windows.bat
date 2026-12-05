@echo off
REM Compila LoneCode per Windows. Serve Rust (https://rustup.rs) e internet (prima volta).
echo [1/2] Compilo il motore di LoneCode...
cargo build --release -p lonecode-app -p lonecode-cli -p lonecode-setup
if errorlevel 1 goto errore
copy /Y target\release\lonecode-ide.exe LoneCode-IDE.exe >nul
copy /Y target\release\lonecode.exe lonecode.exe >nul
copy /Y target\release\lonecode-setup.exe LoneCode-Setup.exe >nul
echo.
echo [2/2] Compilo LoneCode-App.exe: la finestra di LoneCode con l'icona di LoneCode.
echo       (la prima volta scarica alcune librerie e puo richiedere vari minuti)
cargo build --release --manifest-path window\Cargo.toml
if errorlevel 1 goto errore_finestra
copy /Y window\target\release\LoneCode-App.exe LoneCode-App.exe >nul
echo.
echo FATTO. Fai doppio clic su LoneCode-App.exe: e il tuo programma, in una finestra tutta sua.
echo (Non si apre Edge ne Chrome. Usa il componente WebView2 di Windows, gia presente
echo  in Windows 10 e 11, per disegnare l'interfaccia.)
echo.
echo Per INSTALLARE LoneCode come un normale programma (menu Start, Pannello di controllo,
echo Uninstall.exe): doppio clic su LoneCode-Setup.exe in questa cartella.
pause
exit /b 0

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
