<p align="center"><img src="assets/logo.webp" alt="Logo di LoneCode" width="200"></p>

# LoneCode v.0.1.37

Ambiente di sviluppo open source scritto in Rust. Progetto di Clessio Barone.

Versione: una sola fonte, `version` in `Cargo.toml` (radice, sezione `[workspace.package]`); in alto a sinistra compare «v.0.1.37» accanto alla scritta LoneCode. Numerazione: la versione va solo avanti (0.1.17, 0.1.18 … 0.1.50); dopo 0.1.50 viene 0.2.0, poi 0.2.1 … 0.2.50, poi 0.3.0, e così via.

Manuale per chi usa LoneCode: [docs/MANUALE.md](docs/MANUALE.md) (lo stesso che si apre dentro il programma con F1). Stato, architettura e limiti noti: vedi [ARCHITETTURA.md](ARCHITETTURA.md).

```
cargo test
cargo run -p lonecode-cli -- toolchains
```

Strumenti a riga di comando: `toolchains`, `scan`, `search`, `diff`, `snapshot`, `git`, `sandbox` (vedi `lonecode` senza argomenti).

Identità visiva: nuovo logo poligonale (verde, ciano, viola su nero). File: `assets/logo.webp`.

## Come si usa (interfaccia)

- **Esegui** è solo nella barra in alto (F5): chiede di salvare, chiede conferma e avvia il file in un terminale interattivo (output in tempo reale, errori in rosso, input da tastiera, Stop che chiude anche i processi figli, «Fine input»). Stato del processo (In esecuzione / Completato / Errore (codice) / Interrotto), **↻ Riesegui**, **Cronologia** delle esecuzioni (solo su questo PC, cancellabile), avviso se lo stesso file è già in esecuzione. **Configurazione di esecuzione** per file (palette: «Esegui: configurazione…»): argomenti (senza shell), cartella di lavoro, variabili d'ambiente; salvata nel progetto in `.lonecode/project.json`. Gli errori dell'esecuzione finiscono nel pannello Problemi.
- **Barra laterale**: cartella di lavoro, *Nuovo file* (sceglie il linguaggio e mette l'estensione giusta), *+ Cartella*, *Rinomina*, **Pulisci codice** (svuota solo l'editor, con conferma e Annulla), *Apri file…*. Non c'è un albero di file.
- **Schede in basso**: Sicurezza, Cerca, Confronta, **Utili**, Snapshot, Catalogo (90 linguaggi, categorie personali).
  - **Sicurezza** (5 aree): *Scansione progetto* (credenziali esposte sempre oscurate, analisi statica per linguaggio con «confermato»/«da verificare», punteggio 0–100 calcolato solo dai controlli eseguiti), *Dipendenze* (Cargo, npm, pip/pyproject con i soli dati locali; vulnerabilità note solo su richiesta con `cargo audit`/`npm audit`/`pip-audit`), *Sandbox* (cosa è davvero protetto e cosa no), *Controllo file* (.env, chiavi, temporanei, eseguibili, file sensibili in Git o non esclusi dal .gitignore), *Registro sicurezza* (locale, con catena di hash). Non modifica né cancella mai file.
  - **Cerca**: testo o espressione regolare (validata), maiuscole, parola intera, filtri includi/escludi (`*.py, src/`), Ferma, file saltati (grandi, binari, non leggibili), file non UTF-8 letti come Windows-1252, avviso se i risultati non sono più aggiornati. Nel file: Ctrl+F / Ctrl+H con Regex (`$1` nella sostituzione) e annullamento con Ctrl+Z.
  - **Confronta**: due file, due schede aperte (anche non salvate), scheda ↔ disco, snapshot ↔ file; vista affiancata o unificata, conteggi, Precedente/Successiva tra le differenze. Non modifica mai i file.
  - **Utili** (sostituisce la scheda Git): *Repository* (Clona, Recenti, Apri repository locale), *Gestione Git* (stato, commit, rami, merge, Fetch/Pull/Push, cronologia, remoti), *Altri strumenti* (Aggiornamenti).
  - **Snapshot**: nome e descrizione, ricerca e ordinamento, spazio occupato, rinomina, elimina (con conferma), confronto con il progetto o con un altro snapshot, snapshot interrotti segnalati come non validi; ripristino verificato, con snapshot di sicurezza prima e ritorno automatico se qualcosa va storto a metà.
- **Ctrl+Maiusc+P**: palette dei comandi (compilatori e interpreti, impostazioni, profili, scorciatoie, attività, workspace…).
- Pannello destro (Ctrl+B): Funzioni, Cronologia locale + Git del file, **Problemi** (compilatore/interprete reale, LSP, errori di Esegui e test falliti; filtri per gravità e origine; «risolti di recente»), Test (anche «↻ Falliti»), Attività, Debug (Python/pdb; C, C++, Rust/gdb), Estensioni (solo elenco e verifica del manifesto).
- **Impostazioni** (Ctrl+,): categorie Profilo, Editor, Aspetto, Esecuzione, Linguaggi, Comportamento generale (riapri ultima cartella, riapri schede, cartella predefinita), Aggiornamenti, Scorciatoie (ricerca, conflitti evidenziati, ripristino singolo o totale); ricerca tra le impostazioni.
- **Progetto: nuovo…** (palette) crea la cartella e la apre; **Aiuto: diagnostica interna** mostra lo stato dei componenti e gli errori interni della sessione (solo locale).
- Protezione dati: salvataggio atomico che conserva codifica e fine riga, cronologia locale prima di ogni sovrascrittura, bozze di recupero, controllo modifiche esterne, ripristino snapshot con confronto e snapshot di sicurezza automatico.

- **Editor (stile Notepad++)**: zoom con Ctrl++ / Ctrl+- / Ctrl+0 o Ctrl+rotellina; «Vista: mostra spazi, tabulazioni e a capo»; fine riga (LF/CRLF/CR) e codifica dalla barra in basso o dalla palette; **Formatta documento** (Alt+Maiusc+F) con il formattatore vero se installato (Python: ruff/black/autopep8, Rust: rustfmt, Go: gofmt, C/C++/Java/C#: clang-format, JS/TS/CSS/HTML/Markdown/YAML: prettier; JSON: interno), sempre con anteprima delle differenze e annullabile con Ctrl+Z; **salvataggio automatico** facoltativo (spento di default: dopo N secondi senza modifiche o quando cambi finestra), che non sovrascrive mai un file cambiato da un altro programma.

Altro: ripiegamento codice, vista divisa, macro, modifica a colonna, vai alla definizione/riferimenti/rinomina, correzioni rapide (Ctrl+.), Problemi, Test Explorer, debug con variabili e call stack, workspace multi-cartella, profili con modelli, temi scuri.

Rete spenta di default, nessuna telemetria. Limiti noti e parti incomplete: vedi ARCHITETTURA.md §9.

## Fase 4: compilazione, debug e anteprima

- **Compila (Debug / Release)** per C, C++, Rust e Go (palette dei comandi; Debug anche con Ctrl+Shift+B). Il programma viene scritto in `build\debug` o `build\release`, accanto al file. Con un progetto Cargo si usa `cargo build`, che scrive in `target\`. Gli errori del compilatore finiscono nel pannello Problemi, con file e riga. Il programma non viene avviato.
- **Espressioni osservate (Watch)** nel pannello Debug, per Python (pdb) e C/C++/Rust (gdb). Scrivi una variabile o un'espressione e il valore si aggiorna a ogni fermata. L'elenco viene ricordato. Ora anche lo stack delle chiamate di gdb si vede ed è cliccabile.
- **Suggerimento dei parametri**: quando scrivi `(` dopo il nome di una funzione compare l'elenco dei parametri, con quello corrente in grassetto. Il suggerimento arriva dalle funzioni dei file aperti, da una tabella delle funzioni più usate (Python, JavaScript, C/C++, Go, Rust, Java, C#) e, se è già acceso, dal server dei linguaggi.
- **Anteprima HTML** nel pannello a destra (scheda «Anteprima»). Si aggiorna mentre scrivi, anche senza salvare, e mostra la pagina con i CSS, le immagini e gli script della sua cartella. La pagina gira isolata e non può leggere LoneCode né i tuoi file. Le risorse da internet sono bloccate.

## Editor (punto 4 del Prompt Master)

- **Errori dentro l'editor:** i problemi trovati da «Controlla il file», Esegui, Compila o dal server dei linguaggi sono sottolineati con un'onda (rossa = errore, gialla = avviso) e segnati nel margine. Col cursore su quella riga, il messaggio compare in alto. **F8** porta al problema successivo, **Maiusc+F8** al precedente.
- **Selezione multipla:** **Ctrl+D** seleziona la parola sotto il cursore e poi aggiunge ogni volta la prossima uguale. **Ctrl+Maiusc+L** le seleziona tutte. Quello che scrivi (anche Backspace, Canc e incolla) cambia tutti i punti insieme; **Esc** esce. Resta anche la selezione a colonna (Alt+Maiusc+frecce o Alt+trascina).
- **Annulla / Ripeti** anche dalla palette dei comandi (oltre a Ctrl+Z / Ctrl+Y).

## Catalogo linguaggi (punto 5 del Prompt Master)

Scheda **Catalogo** in basso: oltre 70 linguaggi divisi in categorie, che si possono rinominare, creare e spostare. Per ogni linguaggio il pulsante **Scheda** mostra:
- estensioni e tipo di documento;
- se i colori della sintassi ci sono;
- formattatore;
- come lo esegue Esegui;
- se si può usare Compila Debug/Release;
- server dei linguaggi, debugger e Crea programma;
- gli strumenti necessari, ciascuno con ✓ (trovato) o ✗ (manca) e la voce di «Compilatori e interpreti» da cui installarlo.

Tutto viene dalle stesse tabelle che usano le funzioni vere. Clic sul nome = nuovo file di quel linguaggio. Dalla barra in basso (nome del linguaggio) si cambia il linguaggio di una scheda. Tutte le estensioni del Catalogo hanno i colori della sintassi, tranne i formati di solo testo (CSV, reStructuredText, AsciiDoc).

## Funzioni in stile Notepad++ (punto 7 del Prompt Master)

- **Sostituisci nei file trovati** (scheda Cerca): usa gli stessi criteri della ricerca (maiuscole, parola intera, espressione regolare con $1, $2…). Prima di cambiare qualcosa mostra l'anteprima: i file, il numero di sostituzioni e le differenze. I file chiusi vengono salvati e la versione precedente resta nella Cronologia del file. I file aperti cambiano solo nell'editor (Ctrl+Z annulla). Un file cambiato nel frattempo da un altro programma non viene toccato.
- **Operazioni sulle righe** (palette dei comandi; sulle righe selezionate o su tutto il file): ordina A→Z e Z→A, rimuovi le righe doppie, rimuovi le righe vuote, togli gli spazi a fine riga, unisci le righe (Ctrl+J), MAIUSCOLE (Ctrl+Maiusc+U), minuscole (Ctrl+U), Iniziali Maiuscole. Si annullano con Ctrl+Z.
- **Segnalibri:** Ctrl+F2 mette o toglie il segnalibro (segno azzurro nel margine); Alt+F2 porta al successivo, Alt+Maiusc+F2 al precedente; dalla palette anche l'elenco e «togli tutti».
- **Schede:** si riordinano anche trascinandole.

## Navigazione in stile VS Code (punto 8 del Prompt Master)

- **Ctrl+P — Vai al file:** si scrive parte del nome (anche a lettere sparse, es. «hlp» trova helpers.js) e si apre il file del progetto. Le cartelle generate sono escluse.
- **Ctrl+Maiusc+O — Vai al simbolo nel file** (funzioni, classi, variabili); **Ctrl+T** fa lo stesso in tutti i file aperti. Frecce e Invio per scegliere.
- **Informazioni sul simbolo** (Ctrl+Alt+I): con il server dei linguaggi la risposta è completa; senza, LoneCode mostra la definizione e il commento di documentazione dai file aperti, oppure la descrizione della libreria standard.
- La **Timeline** è la scheda «Cronologia» del pannello a destra: versioni salvate, snapshot e commit Git del file, ciascuno confrontabile con l'editor.

## Strumenti in stile Visual Studio (punto 9 del Prompt Master)

- **Dipendenze del progetto** (Utili → Altri strumenti, o dalla palette). Legge Cargo.toml, package.json, requirements.txt, pyproject.toml, go.mod e .csproj, anche nelle sottocartelle, e mostra nome, versione e tipo di ogni dipendenza. I pulsanti **Installa**, **Aggiorna** e **Aggiungi…** usano il comando ufficiale del gestore (cargo, npm, pip, go, dotnet): lo mostrano, chiedono conferma e lo eseguono nel terminale. Di solito questi comandi usano internet.
- **Profiler** (palette: «Esegui con il profiler»): per Python usa cProfile, incluso in Python, e mostra nel terminale le funzioni ordinate per tempo totale. Per gli altri linguaggi indica lo strumento del loro ecosistema.

## Strumenti per sviluppatori (punto 12 del Prompt Master)

**Utili → Altri strumenti → Strumenti** (o dalla palette dei comandi). Tutto funziona dentro LoneCode, senza rete e senza eseguire codice.
- **Calcolatrice:** precedenze, parentesi, potenze, fattoriale, funzioni (sqrt, sin, log…), numeri esadecimali e binari; il risultato appare anche in esadecimale, binario e ottale; c'è la cronologia dei calcoli.
- **Convertitore di unità:** lunghezza, massa, dati (KB/KiB…), tempo, velocità, area, volume, temperatura.
- **JSON:** controlla (con riga e colonna dell'errore), formatta, compatta, ordina le chiavi, JSON → CSV e CSV → JSON.
- **XML:** controlla che sia ben formato, formatta (spazi o tabulazioni), compatta.
- **SQL:** formatta (parole chiave in maiuscolo, una clausola per riga, stringhe e commenti intatti), compatta, testo → stringa SQL.
- **Testo e codifiche:** Base64, URL, HTML, SHA-256/SHA-1/SHA-512, conteggi, camelCase/snake_case/PascalCase/kebab-case/COSTANTE, UUID, timestamp ↔ data.
- **Generatore di codice:** classe o struttura da un elenco di campi (Python, Java, C#, Rust, TypeScript, Go, C++).
- **Riferimenti rapidi:** Python, JavaScript, C, Rust, Git, SQL, espressioni regolari.

«Prendi dall'editor» usa il testo selezionato (o tutto il file); «Inserisci nell'editor» rimette il risultato al suo posto (Ctrl+Z annulla).

## Tre modalità: Developer, Education, Beginner (punto 13 del Prompt Master)

La modalità si cambia con un clic sull'etichetta accanto alla versione, in alto a sinistra (anche dalla palette o dalle Impostazioni). Il programma è lo stesso: cambiano solo cosa si vede e quanto aiuto arriva. I file, i progetti e le impostazioni restano uguali.
- **Developer** (predefinita): tutto, come prima. Le spiegazioni degli errori si possono accendere nelle Impostazioni.
- **Education:** tutto, più le spiegazioni in italiano degli errori nel pannello Problemi, gli esempi commentati, i riferimenti rapidi e la guida «Primi passi».
- **Beginner:** interfaccia semplificata. Restano Cerca, Utili e Catalogo in basso; Funzioni, Cronologia, Problemi e Anteprima a destra; Git, sicurezza, snapshot, debugger e test sono nascosti. Ci sono la guida «Primi passi» (si apre la prima volta), gli esempi commentati (Python, JavaScript, C, C++, Java, C#, Rust, HTML), le spiegazioni degli errori e un suggerimento su cosa fare dopo (salva → esegui → guarda l'errore).
- **Nuovo progetto da modello** (per tutte le modalità): Python, Python con test, pagina web, C, C++, Java, Node.js, Rust (Cargo).

## Laboratorio didattico (punto 14 del Prompt Master)

Pannello a destra «Laboratorio» (anche in Beginner) e palette dei comandi «Laboratorio: …». Gli esercizi stanno in una **raccolta**, un file `.lclab.json` (testo, codice di partenza, suggerimenti, punti, casi di prova e, solo nel file del docente, la soluzione).
- **Studente:** «Crea la raccolta di esempio (Python)» oppure «Apri raccolta…»; scegli un esercizio, «Apri / inizia» crea il tuo file di lavoro (`<raccolta>/esN.py`, mai sovrascritto) con il codice di partenza; «Verifica» esegue davvero il programma una volta per ogni caso di prova (con il suo input) e confronta l'output: per ogni caso vedi input, atteso e ottenuto, l'errore spiegato in italiano, i suggerimenti del docente e quasi-errori come maiuscole o spazi. «Suggerimento» li mostra uno alla volta. Punti, casi superati e tentativi restano salvati nel progetto (`.lonecode/lab.json`); «Esporta risultati (CSV)» crea `risultati-<nome>-<data>.csv` (Excel/LibreOffice).
- **Docente:** «Nuova raccolta» / «Modifica (docente)»: esercizi con linguaggio (Python, C, C++, Java, JavaScript, C#, Rust, Go, Ruby, PHP, Lua, Pascal, Kotlin, TypeScript), testo, codice di partenza, suggerimenti, soluzione, punti e casi di prova (confronto esatto, «contiene», «solo i numeri» o «ignora maiuscole»). «Salva e prova le soluzioni» esegue ogni soluzione sui suoi casi e segnala i casi sbagliati. «Copia per gli studenti» crea `…-studenti.lclab.json` senza soluzioni.
- La verifica gira in locale, con i tuoi permessi, dopo una conferma; limiti: tempo per caso, 30 casi per esercizio, 200 esercizi, 2 MB per raccolta.
- **Collaborazione in rete:** non c'è. Il Prompt Master la chiede «solo se sicura»: condividere file ed eseguire codice altrui in rete richiede autenticazione e cifratura che LoneCode non ha ancora; le raccolte e i CSV si scambiano come file (chiavetta, e-mail, registro elettronico).

## Correttore intelligente (punto 15 del Prompt Master)

Mentre scrivi (dopo una breve pausa) LoneCode controlla il file da solo, senza compilatori e senza rete, e mette le segnalazioni nel pannello **Problemi** (origine «Correttore») e sottolineate nell'editor. Ogni segnalazione ha **Perché?** (spiegazione in italiano) e, quando possibile, **Correggi** (anteprima delle righe cambiate, poi Applica; Ctrl+Z annulla). **Ctrl+.** mostra le correzioni della riga del cursore; **Correggi tutto** applica insieme solo le correzioni sicure.
- **Tutti i linguaggi conosciuti** (Python, C, C++, Java, C#, JavaScript/TypeScript, Go, Rust, Kotlin, PHP, Swift, Dart, Scala, Ruby, Lua): parentesi non chiuse o in più, stringhe e commenti non chiusi, righe ripetute.
- **Python:** «:» mancanti, rientri (manca il blocco, rientro inatteso, TAB e spazi mescolati), «=» al posto di «==» nelle condizioni, print senza parentesi, true/false/null, && e ||, refusi (pritn, imput, rnage…), «== None», import non usati, codice dopo return/break, default [] o {}, «except:».
- **C e C++:** «;» mancante, «=» nelle condizioni, «if (...);», scanf senza «&», numero di %… diverso dai valori in printf/scanf, #include <stdio.h> o <iostream> mancanti, «using namespace std;», «void main».
- **Java, C#, JavaScript:** System.out e println scritti male, nome della classe diverso dal file, string/String, Console.WriteLine, console.log, .lenght, «==» al posto di «===».
- Il correttore propone e spiega; non cambia mai niente da solo. Si spegne con la casella nel pannello Problemi o nelle Impostazioni. I controlli del compilatore vero («Controlla il file aperto») restano e si sommano.

## Debugger visuale e diagrammi di flusso (punto 16 del Prompt Master)

- **Diagramma di flusso** (pannello a destra «Flusso», anche in Beginner): disegna il file aperto mentre scrivi, un diagramma per il programma principale e uno per ogni funzione (scelta dall'elenco). Rettangoli: istruzioni; parallelogrammi: input/output; rombi: domande (Sì/No) e cicli; ovali verdi: return. Clic su un blocco = vai alla riga. «Salva come immagine SVG» crea un file nuovo accanto al sorgente. Linguaggi: Python, C, C++, Java, C#, JavaScript/TypeScript, Go, Rust, Kotlin, PHP, Swift, Dart, Scala.
- **Debugger visuale** (Python; pannello Debug → «Debugger visuale…», pannello Flusso o palette): scrivi l'eventuale input, LoneCode esegue il programma una volta registrando ogni passo, poi lo rivedi **avanti e indietro** (frecce ← →, Home/End, cursore): riga in esecuzione, quante volte ogni riga viene eseguita, funzioni in corso con le loro variabili (quelle nuove o cambiate sono evidenziate), valore restituito, output che compare passo per passo, errore finale spiegato in italiano. «Diagramma» mostra il diagramma di flusso con il blocco in esecuzione evidenziato; clic su una riga o su un blocco = salta al prossimo passo lì.
- Limiti: fino a 5000 passi e 20 secondi; il programma gira davvero con i tuoi permessi (lo chiede prima). Per C, C++ e Rust resta il debugger normale (gdb) con breakpoint, Watch e call stack, ma senza passo indietro.

## Documentazione (punto 17 del Prompt Master)

- **Manuale di LoneCode** (F1 o palette «Aiuto: manuale»): 19 capitoli in italiano, dai primi passi ai limiti noti, con ricerca; il capitolo «Scorciatoie» elenca quelle in uso in quel momento. È lo stesso file `docs/MANUALE.md` del progetto, incluso nel programma (funziona senza rete). Le scorciatoie e i limiti in breve restano in «Aiuto: scorciatoie e limiti noti».
- **Documenta la funzione** (Ctrl+Alt+D): commento di documentazione per la funzione sotto il cursore, nello stile del linguaggio (docstring Python, JSDoc, Javadoc/Doxygen, XML di C#, rustdoc, Go), con parametri e valore restituito già elencati; anteprima prima di applicarlo. Se la funzione è già documentata lo dice e non cambia nulla.
- **Genera la documentazione del progetto**: Markdown o pagina HTML con indice, firma e descrizione di ogni funzione e percentuale di funzioni documentate; l'elenco di quelle senza documentazione porta alla riga. Crea sempre un file nuovo (`DOCUMENTAZIONE.md`, poi `DOCUMENTAZIONE-2.md`…), non sovrascrive.
- **Crea README.md**: README di partenza (requisiti con i linguaggi trovati, come si avvia, struttura, autore dalle impostazioni di Git); se README.md esiste lo apre senza cambiarlo.

## Prestazioni (punto 18 del Prompt Master)

Misurate prima e dopo, con lo stesso computer e gli stessi file (Chromium senza schermo, quindi numeri indicativi; su Windows con WebView2 possono cambiare):

| Prova | Prima (v.0.1.32) | Dopo (v.0.1.33) |
|---|---|---|
| File di 2.100 righe: reazione a un tasto | ~110 ms | ~35 ms |
| File di 21.000 righe (550 KB): un tasto | ~390 ms, senza colori | ~45–80 ms, con colori |
| File di 105.000 righe (2,8 MB): aprire | ~2,6 s | ~0,1–1,2 s |
| File di 105.000 righe: un tasto | ~785 ms, senza colori | ~150–215 ms, con colori |
| Disegno dell'editor (file grandi) | 105–215 ms | 3–7 ms |
| Programma che stampa 200.000 righe | LoneCode si bloccava (oltre 150 s senza finire) | 3,3 s, LoneCode resta usabile |

- **Editor:** nei file lunghi (oltre 600 righe) colori, evidenziazioni e numeri di riga vengono disegnati solo per le righe vicine allo schermo; scorrendo si aggiornano. Così anche i file oltre 200 KB hanno di nuovo i colori. Il numero di riga si calcola con un indice (non più contando le righe a ogni movimento del cursore) e le regioni da ripiegare si ricalcolano poco dopo l'ultima modifica, non a ogni tasto.
- **Terminale:** l'output arriva a blocchi (un solo aggiornamento della pagina per volta), le righe vicine vengono unite e restano mostrate al massimo ~40.000 pezzi: le più vecchie spariscono dallo schermo ma il programma continua. **Errore corretto:** con risposte lunghe il controllo dell'output poteva fermarsi da solo e il programma sembrava bloccato per sempre; ora il controllo si ferma solo quando nessun processo è più in esecuzione.
- **Misure nel programma:** «Aiuto: diagnostica interna» mostra tempo di disegno e di reazione ai tasti (media e caso peggiore), righe disegnate del file aperto, memoria dell'interfaccia e del programma, numero e tempo medio delle richieste e le più lente. Tutto resta sul computer.
- Avvio del server e prima pagina: circa 40 ms (pagina di 0,5 MB); memoria del programma a riposo circa 5 MB. Ricerca in 54 MB e 1.200 file: circa 0,1–0,2 s.
- **Limite che resta:** nei file enormi (centinaia di migliaia di righe) gran parte del tempo per tasto è della casella di testo del browser stesso; per scendere ancora servirebbe un editor scritto da zero.

## Sicurezza di LoneCode (punto 19 del Prompt Master)

Controllo di sicurezza di LoneCode stesso (server locale, file, comandi, impostazioni). Il server era già protetto (solo 127.0.0.1, token di 64 caratteri, controllo di Host e Origin, anteprima isolata). Problemi trovati e corretti:
- **Indirizzo con il token nella cartella temporanea comune** (`lonecode-url.txt`): su Linux e Mac altri utenti del computer potevano leggerlo e comandare LoneCode. Ora l'indirizzo sta in `indirizzo.txt` nella cartella delle impostazioni, leggibile solo da te; il vecchio file viene tolto all'avvio.
- **Cartelle temporanee con nome prevedibile** (compilazione ed esecuzione, Crea programma, laboratorio, debugger visuale): un altro utente poteva prepararle prima e cambiare il programma compilato. Ora hanno un nome casuale, vengono create solo se non esistono e sono private.
- **Cartella delle impostazioni** su Linux e Mac: ora solo tua (permessi 700). Anche il profilo della finestra non sta più nella cartella temporanea comune.
- **File riservati** (.env, chiavi .pem/.key/.pfx, id_rsa, credentials.json, .netrc, database di password…): LoneCode non ne tiene più copie nella cronologia locale né nelle bozze di recupero (prima le teneva, in chiaro). All'apertura compare un avviso.
- **Configurazione di esecuzione del progetto** (che può arrivare da una repository clonata): ora la conferma di Esegui mostra argomenti, cartella e variabili, e segnala in rosso le variabili che fanno caricare altro codice (LD_PRELOAD, PYTHONSTARTUP, NODE_OPTIONS, PATH…). Se la configurazione cambia, la conferma viene richiesta di nuovo.
- **Comandi .cmd di Windows** (npm, npx…): non passano più da «cmd.exe /C» e rifiutano parametri con & | < > ^ % ! ", che un nome di file preparato apposta poteva usare per far partire altri comandi.

**Sicurezza → LoneCode → «Verifica la sicurezza di LoneCode»**: 11 controlli veri su questo computer (server, accesso, permessi della cartella delle impostazioni, password o token salvati per sbaglio nelle impostazioni con i valori nascosti, copie di file riservati rimaste da versioni vecchie, vecchio file con il token, cartelle temporanee, rete e aggiornamenti automatici, esecuzione di codice, registro sicurezza). Le copie riservate rimaste si cancellano solo con il pulsante e dopo conferma; i file del progetto non vengono mai toccati.

## Aggiornamenti automatici (punto 20 del Prompt Master)

L'Auto-Updater c'era già (Utili → Aggiornamenti…: GitHub Releases, verifica SHA-256, copia di sicurezza, ritorno automatico alla versione precedente, nessuna rete senza un clic). Problemi trovati e corretti, più le parti nuove:
- **LoneCode installato con LoneCode-Setup o in Programmi:** prima l'aggiornamento non poteva funzionare (cartella non scrivibile). Ora LoneCode lo riconosce, scarica `LoneCode-Setup.exe` dalla release, ne controlla l'SHA-256 e che sia davvero un programma di Windows, e dopo la tua conferma lo avvia e si chiude. L'installatore aggiorna i file nella stessa cartella e tiene giusto l'elenco per il disinstallatore.
- **`LoneCode.exe`** (creato da `crea-LoneCode-exe.bat`) prima non veniva aggiornato, e il pacchetto che lo conteneva veniva rifiutato. Ora è lo stesso programma di `LoneCode-App.exe` e si aggiorna insieme (anche il ripristino).
- **Correzione v.0.1.36:** per Windows `LoneCode.exe` e `lonecode.exe` (riga di comando) sono lo stesso nome. `crea-LoneCode-exe.bat` sovrascriveva il secondo: ora mette `LoneCode.exe` nella cartella `LoneCode-exe`. `crea-pacchetto-aggiornamento.bat` legge la versione da `Cargo.toml` (prima avviava `lonecode.exe`) e si ferma se `lonecode.exe` è la finestra; l'aggiornamento non scrive mai `lonecode.exe` sopra `LoneCode.exe`.
- **Controllo del riavvio:** prima bastava che il programma partisse; se partiva ancora quello vecchio, l'aggiornamento risultava riuscito. Ora deve dire il numero di versione nuovo, altrimenti si torna alla precedente. Se il pacchetto non contiene il programma che stai usando, non viene installato.
- **Salta questa versione:** il controllo all'avvio non la segnala più; la successiva sì.
- **Novità:** al primo avvio della versione nuova compaiono le note della release, una sola volta.
- **Pacchetto:** `crea-pacchetto-aggiornamento.bat` prepara anche `LoneCode-Setup.exe` con il suo `.sha256` e include `lonecode-terminale.bat` e la guida. La versione va solo avanti (dopo 0.x.50 viene 0.(x+1).0). Guida aggiornata: [GUIDA-AGGIORNAMENTI.md](GUIDA-AGGIORNAMENTI.md).

## Compilatori: installazione con un clic e LoneCode completo (punto 21 del Prompt Master)

LoneCode non contiene i compilatori: usa quelli del computer. Per non doverli cercare uno a uno:
- **Utili → Installa compilatori…** (anche dalla palette dei comandi, e alla fine dell'installatore con «Avvia LoneCode e installa i compilatori»): copre tutti i 90 linguaggi del catalogo. Per 60 ci sono 54 installazioni (alcune valgono per più linguaggi: C/C++ anche per il Fortran, .NET per C#, F# e Visual Basic, Git per Windows per Bash e AWK…); per gli altri 30 la finestra spiega perché non serve niente o non si può da qui (HTML, JSON, Markdown… non hanno compilatore; Batch e VBScript sono già in Windows; Zsh, Fish, Nix e Mojo esistono solo con WSL; SAS e Stata sono a pagamento). Una casella per installazione: quelle già presenti hanno ✓ e vengono saltate; per le altre si vedono il modo d'installazione e lo spazio indicativo. Swift, Crystal, Clang, Wolfram e Docker non sono spuntati in partenza (grandi, o vogliono Visual Studio, WSL o un account). Niente parte senza la casella di conferma. Si installano uno alla volta, con l'avanzamento, l'esito di ognuno (i dettagli degli errori sotto la riga) e un riepilogo; si può fermare dopo quello in corso.
- **Con winget** (Windows 10/11): Python 3.13, C/C++ (WinLibs GCC), Node.js LTS, Go, Java (Temurin 25), C#/.NET 10, PHP 8.4, Ruby 3.4, Dart, Zig, Lua, Perl, R, Julia, Elixir, Erlang, Deno, Swift, PowerShell 7, Scala (Scala CLI), OCaml (opam), Nim, Crystal, Groovy, Racket, SBCL (Common Lisp), Free Pascal, Ada (Alire), NASM, D (DMD), Clang/LLVM (Objective-C), GHDL (VHDL), Git per Windows (Bash, AWK), Raku, Tcl, SQLite, AutoHotkey, Wolfram Engine, MiKTeX (LaTeX), protoc, Terraform, Docker Desktop. Gli ID sono stati controllati il 6/12/2026 sul registro ufficiale di winget. Dopo l'installazione LoneCode rilegge il PATH di Windows: il compilatore nuovo si vede subito, senza riaprire LoneCode. Git per Windows, AutoHotkey e Racket non entrano nel PATH di Windows: LoneCode trova da solo le loro cartelle e le aggiunge in fondo al PATH dei programmi che avvia.
- **In versione portatile** (Rust in versione GNU, che funziona senza Visual Studio; Kotlin; WABT per WebAssembly; con npm TypeScript, Sass, Less e CoffeeScript; con pip Jupyter in un ambiente suo): LoneCode scarica dal sito ufficiale, controlla l'impronta SHA-256/SHA-512 pubblicata (npm e pip controllano da soli i pacchetti) e mette tutto in una cartella `compilatori` (accanto a LoneCode se non è installato, altrimenti in `%LOCALAPPDATA%\LoneCode\compilatori`). Niente viene installato in Windows: LoneCode mette queste cartelle nel PATH solo dei programmi che avvia lui (Esegui, terminale, compila) e di `lonecode-terminale.bat`. Lo script che scarica (`scarica-compilatori.ps1`) è dentro LoneCode.
- **A mano** (con il link e il perché): Haskell (GHCup), Clojure, GnuCOBOL e Odin. **Swift**, **Crystal** e **Odin** su Windows vogliono anche Visual Studio Build Tools di Microsoft; OCaml e Ada chiedono un comando in più dopo l'installazione (scritto nella nota).
- **LoneCode completo** (per chi non ha internet): `crea-pacchetto-completo.bat`, dopo `build-windows.bat`, scarica le versioni portatili di C/C++/Fortran, Rust, Python, Node.js, TypeScript, Sass, Less, CoffeeScript, Go, Java, Kotlin, .NET, PHP, Perl, Zig, Deno, Julia, Dart, WABT e Jupyter, ognuna controllata con l'impronta ufficiale, e crea `LoneCode-completo-parte1.zip`, `parte2.zip`… (ognuno sotto i 2 GB, il limite di GitHub) con i loro `.sha256`. Si estraggono tutte nella stessa cartella e si avvia `LoneCode-App.exe`. Gli altri (Swift, Ruby, Lua, R, Elixir, Erlang, Scala, Nim, D, Pascal, LaTeX…) non esistono in una versione portatile adatta: si installano dalla finestra «Installa compilatori».
- **Disinstallare:** `Uninstall.exe` chiede se togliere anche i compilatori portatili scaricati da LoneCode (cartella con `percorsi.txt`); `uninstalla-lonecode.bat` ha la scelta 5. I compilatori installati con winget restano: si tolgono da Impostazioni → App. L'installatore ora installa anche `lonecode-terminale.bat`.
- `lonecode compilatori` (riga di comando) mostra le cartelle dei compilatori portatili e cosa è stato ignorato. In `percorsi.txt` sono accettati solo percorsi dentro la cartella `compilatori` e quattro variabili (`RUSTUP_HOME`, `CARGO_HOME`, `JAVA_HOME`, `DOTNET_ROOT`): le righe diverse vengono ignorate e segnalate.

## Crea programma (da distribuire)

Apri il file principale del programma e scegli **Utili → Crea programma…** (oppure nella palette dei comandi: «crea programma»). LoneCode compila in versione Release con i compilatori installati e crea la cartella `dist\Nome` accanto al progetto. Dentro ci sono il programma, le DLL che gli servono (tranne quelle di Windows) e `pacchetto-info.txt`, che spiega come avviarlo e cosa eventualmente manca. Per distribuirlo copia tutta la cartella; a richiesta viene creato anche un .zip. Linguaggi: C, C++, Rust, Go, Zig, Haskell, Dart, Swift, Pascal, Ada, Fortran, COBOL, D, Nim, Crystal, Odin, OCaml (programmi nativi, con le DLL necessarie); Java, Kotlin, Scala (con jpackage, Java incluso); C#, Visual Basic, F# (.NET incluso); Python (PyInstaller), JavaScript (Node.js incluso), TypeScript (Deno), Ruby (OCRAN), Perl (PAR::Packer), Lua, PHP, PowerShell, Racket. Per gli altri linguaggi (per esempio R, Julia, script .sh) LoneCode spiega perché non si può e cosa fare.

**Per Linux e Mac (anche da Windows):** nella finestra scegli il «Sistema di destinazione» (Windows, Linux x64/ARM64, Mac Intel/Apple). Funziona con Go, Zig, C/C++ (con Zig), Rust verso Linux (con cargo-zigbuild), C#/VB/F# (.NET incluso, con le sue librerie .so/.dylib) e TypeScript (Deno). Per Java, Kotlin e Scala crea un .jar con avviatore (serve Java sul PC di arrivo). Per Linux il programma è statico, cioè non ha bisogno di librerie esterne. Il resoconto dice quali librerie usa il programma. Il .zip conserva il permesso di esecuzione richiesto da Linux e Mac. Per Python e gli altri linguaggi, il programma per Linux o Mac va creato su quel sistema; per Linux va bene anche WSL. Se manca uno strumento, LoneCode lo dice e indica come installarlo.

## Aggiornamenti (Auto-Updater)

Scheda **Utili → Aggiornamenti…**: scrivi una volta la repository GitHub delle release (`proprietario/nome`) e premi **Controlla aggiornamenti**. Nessuna connessione avviene se non lo chiedi (il controllo all'avvio è spento di default). Il pacchetto si installa solo se il suo SHA-256 coincide con quello pubblicato, dopo una copia di sicurezza; se la nuova versione non parte, LoneCode torna da solo alla precedente. I progetti e le impostazioni non vengono toccati. Come pubblicare una release: [GUIDA-AGGIORNAMENTI.md](GUIDA-AGGIORNAMENTI.md) e `crea-pacchetto-aggiornamento.bat`.

## Installare (come tutti i programmi di Windows)

1. Esegui `build-windows.bat` (compila anche `LoneCode-Setup.exe`).
2. Doppio clic su **`LoneCode-Setup.exe`**: scegli **Installa in C:\Program Files\LoneCode** (Windows chiede l'autorizzazione di amministratore) oppure **Scegli un'altra cartella o un altro disco…** (per esempio `D:\`: viene creata `D:\LoneCode`).
3. Rispondi se vuoi «Apri con LoneCode» per i file di codice e il collegamento sul desktop. Il collegamento nel menu Start viene creato sempre.

L'installatore scrive nella cartella di installazione **`file_installati.txt`**, l'elenco di ogni file copiato, collegamento e chiave del registro creati (l'elenco si aggiorna prima di ogni copia, quindi anche un'installazione interrotta si può togliere). Reinstallare sopra una versione già installata aggiorna i file senza doppioni.

## Disinstallare un LoneCode installato

- **Pannello di controllo → Programmi → Disinstalla un programma → LoneCode**, oppure da Impostazioni → App, oppure doppio clic su **`Uninstall.exe`** nella cartella di installazione.
- Compare «**Vuoi disinstallare LoneCode?**» con **SI** e **ANNULLA**: con ANNULLA non succede nulla.
- Con SI vengono cancellati SOLO le voci di `file_installati.txt` che superano i controlli (file del pacchetto dentro la cartella di installazione, `LoneCode.lnk`, chiavi del registro di LoneCode); alla fine viene cancellato anche `file_installati.txt` e, se vuota, la cartella. Un file tuo messo nella cartella di installazione resta. Le impostazioni (`%APPDATA%\LoneCode`, `%LOCALAPPDATA%\LoneCode`) e i progetti non vengono toccati.
- `Uninstall.exe` è un programma (non un file .bat), quindi funziona anche se l'associazione dei file .bat è stata cambiata.

## Disinstallare (cartella compilata, senza installazione)

LoneCode non si installa nel sistema (niente collegamenti; il registro viene toccato solo se usi `apri-con-lonecode.bat`). Per toglierlo fai doppio clic su `uninstalla-lonecode.bat`: elenca cosa può togliere (impostazioni in `%APPDATA%\LoneCode`, dati della finestra, programma, o tutto), chiede conferma scrivendo SI e non tocca mai i tuoi progetti, Rust, Git né i compilatori installati con winget o a mano. La scelta 5 toglie i compilatori portatili scaricati da LoneCode.

Snapshot e cartelle grandi: dalla v.0.1.16 (fase 1) LoneCode rifiuta snapshot, scansione e ricerca su dischi interi e cartelle di sistema, non crea snapshot della cartella personale (es. `C:\Users\Nome`) e chiede conferma prima di copiare cartelle molto grandi (oltre 20.000 file o 500 MB). Se in passato è stata creata una cartella `.lonecode-snapshots` direttamente nella cartella personale, può essere molto grande: controllane la dimensione e, se non ti serve, eliminala a mano (LoneCode non la cancella da solo).

## Aprire un file con LoneCode

Prima fai doppio clic su `apri-con-lonecode.bat` e scegli 1: aggiunge «Apri con LoneCode» per tutti i linguaggi del catalogo (solo per il tuo utente, senza amministratore; si toglie con la scelta 2 o con il disinstallatore). Poi: tasto destro su un file → «Apri con» → «Scegli un'altra app» → `LoneCode-App.exe` (spunta «Usa sempre questa app» per i `.py`). Funziona anche trascinando il file sull'exe, o da terminale: `LoneCode-App.exe file.py altro.rs` (anche più file, percorsi con spazi o lettere accentate, oppure una cartella). **Una sola finestra**: se LoneCode è già aperto, i file aperti dopo (anche più file selezionati insieme in Esplora file) vanno nella finestra esistente, che torna in primo piano; i file non vengono mai eseguiti, solo aperti nell'editor, e quelli inesistenti vengono segnalati. La scelta 1 registra anche il tipo di file «File di codice (LoneCode)» (ProgID `LoneCode.File`, con icona) così LoneCode compare tra le app proposte; la scelta 3 mostra quale `LoneCode-App.exe` è registrato (utile se hai più cartelle di versioni diverse: rifai la scelta 1 da quella giusta). Windows non lascia ai programmi la scelta dell'app predefinita: la fai tu con «Usa sempre questa app».

## Modalità portatile

Crea un file vuoto chiamato `portable.txt` accanto a `LoneCode-App.exe`: da quel momento impostazioni, cronologia, registri e dati degli aggiornamenti stanno nella cartella `dati` accanto al programma, invece che in `%APPDATA%\LoneCode` (anche i dati della finestra WebView2 stanno già accanto all'exe). Così puoi usare LoneCode da una chiavetta o tenere separata una versione di prova senza toccare quella principale. Per tornare normale, togli `portable.txt`. Il disinstallatore riconosce la modalità portatile. «Aiuto: diagnostica interna» mostra la modalità in uso.
