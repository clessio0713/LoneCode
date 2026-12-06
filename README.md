<p align="center"><img src="assets/logo.webp" alt="Logo di LoneCode" width="200"></p>

LoneCode v.0.1.44
Ambiente di sviluppo (IDE) per Windows, gratuito e open source, di Clessio Barone.

LoneCode serve per scrivere, eseguire e correggere programmi in molti linguaggi, in un'unica finestra. È pensato sia per chi programma da tempo sia per studenti, docenti e principianti.

Scaricare e installare
- Vai su Releases (a destra in questa pagina) e scarica l'ultima versione.
- LoneCode-Setup.exe: doppio clic e segui le domande. Lo trovi poi nel menu Start.
- LoneCode-windows-x64.zip: la versione senza installazione. Estrai lo zip in una cartella e avvia LoneCode-App.exe.
- Serve Windows 10 o 11 a 64 bit. Se Windows mostra «Windows ha protetto il PC», clicca Ulteriori informazioni → Esegui comunque (il programma non è ancora firmato digitalmente).
- I compilatori non sono dentro il download: li installi quando vuoi da CodeFlow → Installa compilatori, una casella per linguaggio.

Cosa sa fare
- Editor: colori della sintassi, numeri di riga, schede, cerca e sostituisci (anche su più file), più cursori, minimappa, percorso nel codice (progetto › file › classe › metodo), modelli di codice con Tab, formatta al salvataggio, vista divisa modificabile, cronologia degli appunti (solo in memoria), zoom, temi, salvataggio automatico, ripristino delle schede aperte.
- Navigazione: cerca simbolo in tutto il progetto, vai alla definizione e all'implementazione, gerarchia del tipo e delle chiamate (con il server dei linguaggi o con l'indice dei simboli di LoneCode).
- Catalogo linguaggi: 90 linguaggi riconosciuti dall'estensione del file (Python, C, C++, C#, Java, JavaScript, TypeScript, Rust, Go, Kotlin, Swift, PHP, Ruby, Dart, HTML, CSS, SQL, Lua, R, Assembly, Visual Basic, PowerShell, Bash e molti altri).
- Esegui (F5): compila ed esegue il file con i compilatori veri, mostra l'output, accetta l'input da tastiera e si ferma con Stop. Gli errori compaiono nel pannello Problemi con la riga giusta.
- Installa compilatori: per tutti i 90 linguaggi, con winget o in versione portatile dal sito ufficiale (controllata con SHA-256). Per i linguaggi che non hanno bisogno di niente, la finestra spiega perché.
- Server dei linguaggi (LSP): se sul PC c'è il server ufficiale del linguaggio (pyright, rust-analyzer, gopls, clangd, jdtls, typescript-language-server e altri), completamento, definizione, riferimenti, rinomina e azioni rapide capiscono tipi e import. Parte solo con la tua conferma e ogni modifica si vede prima di applicarla.
- Correttore: trova gli errori mentre scrivi, li spiega con parole semplici e propone la correzione, che si applica solo dopo averla vista.
- Debugger: punti di interruzione (anche con una condizione o alla N-esima volta), passo passo, variabili, valori accanto alla riga ferma, watch e pausa sulle eccezioni (Python, JavaScript con Node.js, C, C++, Rust). Per Python c'è anche il debugger visuale, che va avanti e indietro tra i passi.
- Diagrammi di flusso disegnati dal codice.
- Converti codice (in CodeFlow): riscrive un programma Python in JavaScript o in Java analizzandone struttura e tipi, controlla il risultato con il compilatore vero e, se lo chiedi, confronta l'esecuzione dei due programmi. L'originale non viene toccato; quello che non si può convertire viene segnalato con la riga.
- CodeFlow: la gestione del codice e delle versioni, con Git come motore. Clona e crea repository, stage, commit, cronologia, rami, merge e conflitti, pull e push con conferma, annulla modifiche, metti da parte (stash), versioni di un file, attività del progetto e snapshot di sicurezza prima delle operazioni rischiose.
- Palette dei comandi (Ctrl+Maiusc+P), terminale, confronto tra file, attività e test.
- CodeFlow (Altri strumenti): calcolatrice, convertitori, strumenti per JSON, XML e SQL, crea programma (un .exe o una cartella pronta da distribuire), aggiornamenti.
- Tre modalità: Developer, Education (laboratorio con esercizi e verifica automatica, per studenti e docenti) e Beginner (interfaccia semplice, guide, esempi).
- Manuale in italiano dentro il programma (F1).
- Apri con LoneCode da Esplora file; una sola finestra anche aprendo più file.
- Aggiornamenti da questa pagina, solo quando lo chiedi, controllati con SHA-256 e con ritorno alla versione precedente se qualcosa va storto.

Sicurezza e privacy
- Nessuna telemetria: LoneCode non manda niente su internet se non lo chiedi tu.
- Non esegue mai da solo i file che apri.
- La disinstallazione toglie il programma ma non i tuoi progetti né le tue impostazioni.

Dire la tua
Hai trovato un errore o hai un'idea? Apri una Issue in questa pagina: cosa hai fatto, cosa ti aspettavi, cosa è successo.

Per chi vuole compilarlo
Serve Rust (rustup.rs). Su Windows: doppio clic su build-windows.bat. Il manuale completo è in docs/MANUALE.md.
