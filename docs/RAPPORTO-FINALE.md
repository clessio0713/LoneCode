# LoneCode v.0.1.38 — Rapporto finale (FASE E del Prompt Master)

Autore del progetto: Clessio Barone. Data: 6 dicembre 2026.

Questo rapporto dice, per ogni punto del Prompt Master, **cosa c'è**, **come è stato verificato davvero** e **cosa manca o ha limiti**. Non è dichiarato verificato niente che non sia stato provato.

## Come è stato verificato

| Verifica | Dove | Esito |
|---|---|---|
| Compilazione Debug e Release di tutto il progetto | Linux (ambiente di sviluppo) e Windows 11 (PC dell'autore, `build-windows.bat`) | senza errori; nessun warning sui file cambiati |
| 351 test automatici (`cargo test --workspace`) | Linux | 351 superati, 0 falliti, 4 ignorati (richiedono Windows) |
| Prova dell'interfaccia vera: LoneCode avviato e comandato da un browser (Playwright) | Linux | tutte superate (dettagli sotto) |
| `verifica-installazione.bat`: installazione, disinstallazione e modalità portatile | Windows 11 (build 26200), PowerShell 5.1 | 33 prove su 33 superate |
| Installa compilatori: un linguaggio con winget e Kotlin in versione portatile | Windows 11, dall'autore | funziona |
| Release su GitHub (v.0.1.36 e v.0.1.37): impronte SHA-256, versione nei programmi, contenuto dello zip | controllo dei file scaricati | corrette |

**Prova dell'interfaccia** (ripetuta sulla v.0.1.38): Esegui di Python con input da tastiera, C (gcc), Java, JavaScript e Rust; Stop su un programma che non finisce; errore di compilazione mostrato nel terminale e nel pannello Problemi; tutti i 149 comandi della palette avviati uno per uno senza errori JavaScript; Correttore, diagramma di flusso, debugger visuale, manuale, prestazioni, controllo di sicurezza, aggiornamenti, Installa compilatori, Git, ricerca nei file, catalogo da 90 linguaggi; scrivere e salvare con Ctrl+S.

**`verifica-installazione.bat`** (rapporto del 6/12/2026 alle 10:39): installazione senza errori; tutti i file al loro posto; `file_installati.txt` con file e versione; voce nel Pannello di controllo (versione 0.1.38, autore Clessio Barone); collegamento nel menu Start; «Apri con LoneCode» con il percorso tra virgolette e `"%1"`, anche per `.py`, e mai per `.bat`; riga di comando installata. Disinstallazione: tutto tolto, un file dell'utente nella cartella resta, voce, collegamento e «Apri con» tolti, nessuna copia temporanea rimasta. Modalità portatile: dati in `dati` accanto al programma, cartella `compilatori` sua, niente registro né menu Start. Impostazioni personali e compilatori non toccati; cartella di prova cancellata.

## Punto per punto

| Punto | Stato | Verificato | Limiti e cosa manca |
|---|---|---|---|
| 1. Regole fondamentali | rispettate in ogni versione | — | — |
| 2. Analisi del progetto | fatta all'inizio (v.0.1.16) | — | LoneCode è scritto in **Rust** con interfaccia HTML/JS in WebView2, non in C#/.NET come dice l'intestazione del Prompt Master: l'architettura esistente è stata mantenuta (regola 2) |
| 3. Esegui e compilazione | Esegui, Stop, compila Debug/Release, errori nel pannello Problemi, strumenti mancanti segnalati | prova dell'interfaccia (Python, C, Java, JS, Rust, Stop, errore di compilazione); test | C# non provato con un programma vero: sul PC di sviluppo non c'è .NET (i test che ne hanno bisogno vengono saltati) |
| 4. Editor | sintassi, numeri di riga, parentesi, rientro, cerca/sostituisci, multi-cursore, schede, zoom, temi, salvataggio automatico, ripristino schede | prova dell'interfaccia (palette completa, scrivi e salva) | niente albero dei file, come chiesto |
| 5. Catalogo linguaggi | 90 linguaggi con estensione, tipo, colori, formattazione, esecuzione, strumenti necessari | test; prova dell'interfaccia | — |
| 6. Comandi e pulsanti | un solo Esegui, «Pulisci codice» con conferma e Ctrl+Z | test; palette | — |
| 7. Funzioni da Notepad++ | schede, ricerca su più file, confronto, codifiche, fine riga, caratteri speciali, file grandi, macro | test; palette | estensioni elencate e verificate, non eseguite |
| 8. Funzioni da VS Code | palette Ctrl+Maiusc+P, completamento e diagnostica (LSP se installato), navigazione, terminale, Attività, Test, workspace, cronologia | test; prova dell'interfaccia | il terminale non è un PTY (vim, top non funzionano); IntelliSense completo solo con il server LSP del linguaggio |
| 9. Funzioni da Visual Studio | progetti, Debug/Release, debugger con breakpoint e watch, Test, dipendenze, refactoring, profiler, diagnostica | test | debugger: Python (pdb) e C/C++/Rust (gdb); per gli altri linguaggi no |
| 10. Apertura file da Windows | «Apri con», più file, percorsi con spazi e Unicode, una sola finestra, mai esecuzione | test; `verifica-installazione` (comando e associazioni) | il doppio clic su un file associato va provato a mano (non automatizzabile senza toccare le tue associazioni) |
| 11. Git | stato, commit, cronologia, diff, branch, pull, push con conferma, conflitti | test; prova (cronologia) | — |
| 12. Utili | calcolatrice, unità, JSON, XML, SQL, codifiche, dipendenze, crea programma, aggiornamenti, installa compilatori | test; palette | — |
| 13. Tre modalità | Developer, Education, Beginner sullo stesso nucleo | test; palette | — |
| 14. Laboratorio | esercizi con verifica automatica, raccolte, risultati in CSV | test; palette | collaborazione in rete assente (richiederebbe autenticazione e cifratura) |
| 15. Correttore | errori e avvisi spiegati, correzioni con anteprima | test; prova dell'interfaccia | guarda un file alla volta |
| 16. Debugger visuale e flusso | passo avanti e indietro per Python; diagrammi dal codice vero | test; prova dell'interfaccia | debugger visuale solo Python |
| 17. Documentazione | manuale (F1), documentazione del codice e del progetto, README | test; prova (manuale) | — |
| 18. Prestazioni | disegno solo delle righe visibili, terminale a blocchi, misure in «diagnostica interna» | test; prova (prestazioni) | oltre 100.000 righe la scrittura è più lenta |
| 19. Sicurezza | server solo su 127.0.0.1 con token, cartelle temporanee private, niente copie di file riservati, controllo di sicurezza | test; prova (controllo di sicurezza) | i programmi eseguiti non sono isolati (sandbox prevista in una fase successiva) |
| 20. Aggiornamenti | GitHub Releases, SHA-256, copia di sicurezza, ritorno alla versione precedente, «salta versione», novità | test; release v.0.1.36 e v.0.1.37 controllate | i programmi non sono firmati: Windows mostra «Windows ha protetto il PC» |
| 21. Installazione e compilatori | installatore e disinstallatore puliti, portatile, compilatori per tutti i 90 linguaggi (54 installazioni + 30 spiegati) | `verifica-installazione` 33/33; Installa compilatori provato su Windows | lo scaricamento è stato provato per due linguaggi, non per tutti i 54; `crea-pacchetto-completo` (diversi GB) non è ancora stato eseguito |
| 22. Controlli obbligatori | backup prima delle modifiche (punto di ripristino della tua installazione nella verifica), compatibilità, Debug/Release a ogni fase, prove di installazione e portatile | questo rapporto | — |

## Problemi trovati e corretti in questa verifica

- `build-windows.bat` andava avanti anche se non poteva sostituire `LoneCode-App.exe` (LoneCode aperto) e l'installatore conteneva la versione vecchia. Ora si ferma e lo dice.
- `copy` conserva la data dei file: Cargo poteva credere che i programmi non fossero cambiati e mettere nell'installatore quelli vecchi. Ora l'installatore viene sempre ricompilato.
- `Uninstall.exe` lasciava la cache della finestra (`%LOCALAPPDATA%\LoneCode\WebView2`) e file temporanei delle versioni vecchie: ora li toglie (mai i dati personali).
- Un avviso del compilatore su Windows (`selfcheck.rs`) e la cartella temporanea dei compilatori non contata nel controllo di sicurezza.

## Ancora da fare o da provare

1. Provare l'installazione con winget di più linguaggi (soprattutto quelli grandi: Swift, Docker, Wolfram) e `crea-pacchetto-completo.bat`.
2. Firma digitale dei programmi (per esempio SignPath, gratuito per i progetti open source) per togliere l'avviso di Windows.
3. Licenza nel repository (`Cargo.toml` dice MIT o Apache-2.0, ma i file `LICENSE` non ci sono).
4. Fasi successive del piano: esecuzione isolata (sandbox), estensioni eseguibili, terminale PTY, debugger visuale per altri linguaggi.
