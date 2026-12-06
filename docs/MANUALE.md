# Manuale di LoneCode

LoneCode è un ambiente di sviluppo (IDE) per scrivere, eseguire, controllare e distribuire programmi in molti linguaggi. È pensato sia per chi programma già sia per chi sta imparando. Funziona senza internet: la rete si usa solo quando lo chiedi tu (per esempio per clonare un repository o cercare aggiornamenti).

Questo manuale si apre con **F1** o dalla palette dei comandi («Aiuto: manuale»). In alto c'è la ricerca: scrivi una parola (per esempio «breakpoint» o «zip») e restano solo i capitoli che la contengono.

Autore del progetto: Clessio Barone.

## Primi passi

1. **Scegli la cartella di lavoro.** In alto a sinistra scrivi il percorso della cartella del tuo progetto e premi **Vai** (o Invio). Puoi anche usare «Progetto: nuovo…» dalla palette, che crea la cartella e, se vuoi, i file di partenza da un modello (Python, Python con test, pagina web, C, C++, Java, Node.js, Rust).
2. **Crea un file.** Premi **+ Nuovo file**, scegli il linguaggio e il nome: l'estensione giusta (.py, .c, .java…) viene aggiunta da sola.
3. **Scrivi il codice.** Mentre scrivi compaiono i suggerimenti (Ctrl+Spazio per chiamarli) e, dopo «(», i parametri della funzione. Il **Correttore** sottolinea gli errori più comuni e spiega perché.
4. **Salva** con **Ctrl+S** (pulsante Salva in alto).
5. **Esegui** con **F5** (pulsante Esegui in alto). Si apre il terminale in basso: vedi l'output, scrivi l'input quando il programma lo chiede, e puoi fermarlo con Stop.
6. Se c'è un errore, guarda il pannello **Problemi** a destra: clic sull'errore per andare alla riga; in modalità Education e Beginner c'è anche la spiegazione in italiano.

Se è la prima volta, la guida «Primi passi» (palette: «Aiuto: Primi passi») ti accompagna con pulsanti che fanno davvero le cose.

## L'interfaccia

- **Barra in alto:** logo e versione, etichetta della modalità (Developer / Education / Beginner: clic per cambiarla), messaggi, **Comandi** (palette), **Esegui**, **Salva**, **Esci**.
- **Barra laterale a sinistra:** cartella di lavoro, + Nuovo file, + Cartella, Rinomina, **Pulisci codice** (svuota l'editor con conferma, si annulla), Apri file…, elenco dei file aperti e delle cartelle recenti.
- **Editor al centro:** schede dei file aperti (si riordinano trascinandole), numeri di riga, segni nel margine (errori, segnalibri, breakpoint, ripiegamento).
- **Pannello a destra** (pulsante **Pannello** in alto, tra Comandi ed Esegui, oppure Ctrl+B): Funzioni, Cronologia, Problemi, Test, Attività, Debug, Anteprima, Laboratorio, Flusso, Estensioni.
- **Schede in basso:** Sicurezza, Cerca, Confronta, CodeFlow, Snapshot, Catalogo, e il terminale di Esegui.
- **Barra di stato in fondo:** percorso del file, riga e colonna, linguaggio (clic per cambiarlo), codifica e fine riga (clic per cambiarli), stato di Git.
- **Palette dei comandi** (Ctrl+Maiusc+P o pulsante Comandi): tutti i comandi di LoneCode con la loro scorciatoia. Scrivi una parola per trovarli.

## Le tre modalità

Il programma è sempre lo stesso: cambiano solo cosa si vede e quanto aiuto arriva. I file e le impostazioni restano uguali.

- **Developer** (predefinita): tutto visibile. Le spiegazioni degli errori si possono accendere nelle Impostazioni.
- **Education:** tutto visibile, più le spiegazioni in italiano degli errori, gli esempi commentati, i riferimenti rapidi e la guida Primi passi.
- **Beginner:** interfaccia semplificata. Restano Cerca, CodeFlow e Catalogo in basso; Funzioni, Cronologia, Problemi, Anteprima, Laboratorio e Flusso a destra. Git, sicurezza, snapshot e debugger avanzato sono nascosti. Dopo ogni passo compare un suggerimento su cosa fare dopo (salva → esegui → guarda l'errore).

## Scrivere codice

- **Suggerimenti:** Ctrl+Spazio; i parametri della funzione compaiono dopo «(», con quello corrente in grassetto.
- **Selezione multipla:** Ctrl+D aggiunge la prossima occorrenza della parola, Ctrl+Maiusc+L le seleziona tutte; Esc per uscire. Modalità colonna con Alt+Maiusc+frecce o Alt+trascina.
- **Righe:** Alt+↑/↓ sposta la riga, Ctrl+] e Ctrl+[ cambiano il rientro, Ctrl+J unisce le righe, palette «Righe: …» per ordinare, togliere doppioni, righe vuote e spazi finali; Ctrl+Maiusc+U maiuscole, Ctrl+U minuscole.
- **Ripiegare il codice:** Ctrl+Maiusc+[ e Ctrl+Maiusc+], oppure clic sul triangolo nel margine.
- **Segnalibri:** Ctrl+F2 mette o toglie, Alt+F2 successivo, Alt+Maiusc+F2 precedente.
- **Formatta documento** (Alt+Maiusc+F): usa il formattatore vero del linguaggio se installato (ruff/black, rustfmt, gofmt, clang-format, prettier), sempre con anteprima delle modifiche.
- **Vista:** zoom con Ctrl++ / Ctrl+- / Ctrl+0; vista divisa con Ctrl+\; mostra spazi e tabulazioni dalla palette; temi scuri dalle Impostazioni o «Vista: cambia tema».
- **Minimappa:** a destra dell'editor, la forma del file (2 pixel per riga; i commenti più chiari) con la zona visibile in un riquadro arancione e la riga ferma del debugger in giallo. Clic o trascina per scorrere; la rotellina scorre l'editor. Si toglie dalle Impostazioni («Minimappa a destra dell'editor») o con «Vista: mostra/nascondi la minimappa». In modalità Beginner non c'è.
- **Vista divisa modificabile:** nella vista divisa (Ctrl+\) puoi scrivere: è lo stesso testo della scheda, quindi le modifiche compaiono subito anche nell'editor principale (e viceversa). Va bene per due parti dello stesso file o per un secondo file. Ctrl+S nella vista divisa salva il file della vista divisa. Ctrl+Z e Ctrl+Y annullano e ripetono insieme all'editor principale quando il file è lo stesso; con un altro file usano l'annulla della vista divisa. Se il file ha blocchi ripiegati, la vista divisa è in sola lettura finché non li espandi.
- **Cronologia degli appunti:** Ctrl+Maiusc+V (o «Modifica: incolla dalla cronologia degli appunti…») mostra gli ultimi 20 testi copiati o tagliati nell'editor; clic per incollarne uno. La cronologia resta solo in memoria, non va mai sul disco (potrebbe contenere password) e si svuota chiudendo LoneCode o con «Svuota».
- **Formatta la selezione:** seleziona delle righe e scegli «Formatta la selezione (server dei linguaggi)». Usa il server del linguaggio (vedi sopra), con anteprima prima di applicare. Se il server non sa formattare solo una parte del file (per esempio pyright) lo dice; per tutto il file resta «Formatta il documento».
- **Modelli di codice (live templates):** scrivi l'abbreviazione e premi **Tab**: per esempio `fori` in Python diventa `for i in range(n):` con il cursore su `i`. Tab passa al punto successivo da compilare; se lo stesso punto compare più volte (come `i` nel `for` di C, Java o JavaScript) il testo si copia da solo. Ci sono modelli pronti per Python, JavaScript/TypeScript, Rust, Go, C, C++, Java e C#; Ctrl+Alt+J mostra l'elenco del linguaggio del file. Da «Modelli di codice (live templates)…» (palette o Impostazioni) aggiungi, cambi o togli i tuoi; restano nel profilo delle impostazioni. Se l'abbreviazione non è un modello, Tab rientra come sempre. Si spengono nelle Impostazioni.
- **Formatta al salvataggio:** nelle Impostazioni (sezione Editor) o con «Formatta al salvataggio: accendi/spegni». Con Ctrl+S il file viene prima formattato con il formatter vero del linguaggio (lo stesso di «Formatta documento»), poi salvato; Ctrl+Z torna al testo di prima. Puoi limitarlo ad alcuni tipi di file (per esempio `py, rs, go`). Se il formatter non è installato il file si salva com'è e la barra di stato lo dice. Il salvataggio automatico non formatta.
- **Macro:** palette «Macro: registra», poi «ferma» e Ctrl+Maiusc+M per riprodurla.
- **Annulla e ripeti:** Ctrl+Z e Ctrl+Y valgono anche per le correzioni, la formattazione e Pulisci codice.
- **Salvataggio automatico:** spento di default; si accende nelle Impostazioni. Non sovrascrive mai un file cambiato da un altro programma.

## Trovare e navigare

- **Nel file:** Ctrl+F cerca, Ctrl+H sostituisce (anche con espressioni regolari e $1, $2…).
- **Nei file del progetto:** scheda **Cerca** in basso (Ctrl+Maiusc+F): maiuscole, parola intera, espressione regolare, filtri come `*.py, src/`. «Sostituisci nei file trovati» mostra prima l'anteprima.
- **Vai al file:** Ctrl+P, anche scrivendo lettere sparse del nome.
- **Vai al simbolo:** Ctrl+Maiusc+O nel file, Ctrl+T in tutti i file aperti.
- **Definizione e riferimenti:** F12 vai alla definizione, Ctrl+F12 alla dichiarazione, Alt+← e Alt+→ per tornare indietro e avanti.
- **Informazioni sul simbolo:** Ctrl+Alt+I.
- **Percorso nel codice (breadcrumbs):** la riga sopra l'editor mostra dove sei: progetto › cartelle › file › classe › metodo. Clic sul file: la struttura del file; clic su una classe o funzione: gli elementi allo stesso livello, per saltarci; clic sul progetto: Vai al file. Si nasconde dalle Impostazioni o con «Vista: mostra/nascondi il percorso nel codice».
- **Cerca simbolo nel progetto** (Ctrl+Alt+O): classi, funzioni, metodi, struct, interfacce, costanti di **tutti** i file del progetto, non solo di quelli aperti. Accetta parti del nome e iniziali (`gUN` trova `getUserName`, `gun` trova `get_user_name`). Se il server dei linguaggi del file aperto è acceso, aggiunge anche i suoi risultati.
- **Vai all'implementazione** (Ctrl+Alt+B): da una classe, interfaccia o trait porta alle classi che la estendono o la implementano; da un metodo, alle versioni dello stesso metodo nelle classi derivate. Usa prima il server dei linguaggi (se è acceso e lo sa fare, per esempio rust-analyzer o typescript-language-server); altrimenti l'indice dei simboli del progetto.
- **Gerarchia del tipo** (Ctrl+Maiusc+H): con il cursore su una classe (o dentro) mostra da chi eredita e tutti i tipi che ne derivano, anche indirettamente; clic per aprire. I tipi che non sono nel progetto (librerie) compaiono come «esterno».
- **Gerarchia delle chiamate** (Ctrl+Alt+H): con il server dei linguaggi, «Chi la chiama» e «Chi chiama lei» per la funzione sotto il cursore; ▸ espande il livello successivo, anche in altri file. Senza server lo dice e propone «Trova tutti i riferimenti».
- **Indice dei simboli:** cerca simbolo, implementazioni, gerarchia del tipo e percorso nel codice usano un indice che LoneCode costruisce leggendo i sorgenti (Python, JavaScript/TypeScript, Rust, Go, Java, C#, Kotlin, C/C++, PHP, Ruby, Lua, Swift, Dart, Scala). Rilegge solo i file cambiati e salta le cartelle generate (node_modules, target, build…). È un'analisi del testo, non un compilatore: non risolve import, alias e tipi; due classi con lo stesso nome in moduli diversi si confondono; i membri scritti sulla stessa riga della `{` del tipo non vengono elencati.

### Server dei linguaggi (LSP)

Per i linguaggi che ne hanno uno, LoneCode usa il **server dei linguaggi ufficiale** installato sul computer: definizione, riferimenti, informazioni, completamento, firma della funzione, rinomina, azioni rapide e diagnostica diventano precisi (capiscono tipi e import). Il server parte solo dopo la tua conferma, gira con i tuoi permessi e si chiude quando esci. Senza server resta tutto quello che LoneCode fa da solo (ricerca testuale, correttore, correzioni rapide).

- **Elenco dei server:** palette «Server dei linguaggi (LSP): elenco, stato e installazione…». Per ogni server: i linguaggi, se è installato e dove, se è acceso, l'ultimo errore (con il messaggio del server), i messaggi che scrive mentre lavora, «Ferma» (si riavvia, con la tua conferma, alla prossima richiesta) e «Come installarlo».
- **Server previsti:** pyright (Python), rust-analyzer (Rust), gopls (Go), typescript-language-server (JavaScript, TypeScript), clangd (C, C++), jdtls (Java), intelephense (PHP), lua-language-server (Lua), bash-language-server (Bash), csharp-ls (C#), kotlin-language-server (Kotlin), zls (Zig), solargraph (Ruby), dart (Dart). Quelli con «non ancora provato da LoneCode» LoneCode li sa avviare, ma non sono stati verificati con test automatici.
- **Azioni rapide del server:** Ctrl+. (Correzioni rapide) mostra in cima le azioni proposte dal server per la riga o la selezione (correzioni, estrai, riscrivi…; ★ = quella consigliata). Se il server è spento c'è la voce per avviarlo. Anche dalla palette: «Azioni del server dei linguaggi (LSP)…».
- **Organizza gli import con il server:** palette «Organizza gli import con il server dei linguaggi (LSP)». Se il server non lo offre (per esempio pyright, la versione libera) lo dice; resta «Organizza gli import» di LoneCode in Ctrl+.
- **Sempre con anteprima:** rinomina e azioni del server mostrano le differenze di ogni file prima di applicare. Le modifiche vanno nell'editor e non vengono salvate (Ctrl+Z annulla, file per file). Se il server chiede di creare, rinominare o cancellare file, LoneCode non lo fa e lo dice.

## Eseguire e compilare

- **Esegui (F5):** salva, chiede conferma e avvia il file nel terminale in basso. Output in tempo reale, errori in rosso, input da tastiera, «Fine input», **Stop** (ferma anche i processi figli), **↻ Riesegui** e **Cronologia** delle esecuzioni.
- **Configurazione di esecuzione** (palette «Esegui: configurazione…»): argomenti, cartella di lavoro, variabili d'ambiente per quel file; si salva nel progetto.
- **Compila (Debug / Release)** per C, C++, Rust e Go (Ctrl+Maiusc+B per Debug): il programma va in `build\debug` o `build\release`. Gli errori finiscono nel pannello Problemi.
- **Compilatori e interpreti** (palette): mostra cosa è installato e, con la tua conferma, installa quello che manca.
- **Installa compilatori** (CodeFlow, o la palette): una casella per ogni linguaggio. Quelli che ci sono già hanno ✓. Scegli, spunta la conferma e premi **Installa**: i linguaggi arrivano uno alla volta (con winget, oppure in versione portatile dal sito ufficiale, controllata con SHA-256) e alla fine vedi cosa è andato bene. Le versioni portatili stanno nella cartella `compilatori` e LoneCode le usa senza installarle in Windows.
- **Crea programma** (CodeFlow → Crea programma…): prepara la cartella `dist\Nome` con il programma e le librerie che gli servono, da copiare su un altro PC; anche per Linux e Mac quando il linguaggio lo permette. Il file `pacchetto-info.txt` spiega come avviarlo e cosa manca.
- **Anteprima HTML** (pannello Anteprima): la pagina si aggiorna mentre scrivi; gira isolata e non può leggere i tuoi file.

## Trovare e correggere gli errori

- **Correttore** (mentre scrivi, senza compilatori né rete): parentesi, virgolette e commenti non chiusi; in Python «:» mancanti, rientri, `=` al posto di `==`, print senza parentesi, true/false, refusi come `pritn`; in C e C++ «;» mancanti, scanf senza `&`, #include mancanti; in Java, C# e JavaScript System.out, console.log e altri errori di battitura. Ogni segnalazione ha **Perché?** e, quando possibile, **Correggi** (con anteprima).
- **Correggi tutto:** applica insieme solo le correzioni sicure (quelle che non cambiano quello che volevi scrivere).
- **Controlla il file aperto** (pannello Problemi): usa anche il controllo del compilatore o interprete vero e il server dei linguaggi, se installati.
- **Errori nell'editor:** onda rossa (errore) o gialla (avviso) e segno nel margine; F8 porta al problema successivo, Maiusc+F8 al precedente.
- **Correzioni rapide** (Ctrl+.): le correzioni della riga del cursore, più organizza import, estrai variabile o funzione, rinomina.
- **Spiegazioni in italiano** degli errori più comuni (circa 40 messaggi di Python, JavaScript, C/C++, Java, C#, Rust, Go): in Education e Beginner, oppure accendendole nelle Impostazioni.

## Debug, debugger visuale e diagrammi di flusso

- **Debugger normale** (pannello Debug, F6): Python con pdb; JavaScript con Node.js; C, C++ e Rust con gdb. Breakpoint con F9 o clic sul numero di riga; Continua, Passo (entra / sopra), Esci dalla funzione, Ferma; variabili locali, call stack cliccabile, **Watch** (espressioni osservate) e console del debugger.
- **Breakpoint con condizione o conteggio:** nel pannello Debug, accanto a ogni breakpoint, «Condizione…» (o palette «Debug: condizione del breakpoint sulla riga corrente…»). Scrivi un'espressione del linguaggio del file (per esempio `i == 3`): il programma si ferma solo quando è vera. «Fermati alla volta numero» salta i primi passaggi (conta solo quelli in cui la condizione è vera). Il pallino vuoto nel margine indica un breakpoint con condizione. Condizioni e breakpoint restano salvati nel progetto (`.lonecode/project.json`).
- **Cambiare il valore di una variabile:** con il programma fermo, «Cambia valore…» nel pannello Debug (o palette «Debug: cambia il valore di una variabile…»): scegli la variabile, scrivi il nuovo valore come espressione del linguaggio e il programma continua con quello. Python (pdb) e C/C++/Rust (gdb, `set var`) cambiano davvero la variabile; per JavaScript c'è un limite di Node.js: il nuovo valore viene usato di sicuro per le variabili globali, del modulo e per quelle usate anche da funzioni interne, mentre per una semplice variabile locale V8 può mostrarlo ma continuare a usare quello vecchio (LoneCode lo scrive nella finestra e nella console del debugger).
- **Valori accanto alla riga:** quando il programma è fermo, a destra della riga evidenziata compaiono i valori delle variabili scritte in quella riga.
- **Eccezioni:** per C++ («lancia un'eccezione»), Rust («va in panic») e JavaScript («eccezione non gestita») c'è la casella «Fermati quando il programma…» nella finestra di avvio. Se il programma si ferma dentro una libreria, LoneCode sceglie da solo il primo livello del call stack che è nel tuo codice. Con Python, se c'è un'eccezione non gestita, pdb resta fermo sulla riga dell'errore e il pannello mostra il messaggio (Continua fa ripartire il programma dall'inizio). In C un crash ferma comunque il programma sulla riga dell'errore.
- **JavaScript (Node.js):** il programma parte con l'ispettore di Node, che ascolta solo su questo computer (127.0.0.1) e su una porta scelta a caso; LoneCode lo comanda con il protocollo di Node (lo stesso di VS Code e Chrome). Si ferma sulla prima istruzione; nel call stack compaiono solo i livelli del tuo programma, non quelli interni di Node. Per ora solo file `.js`, `.mjs` e `.cjs` (TypeScript no).
- **Debugger visuale** (Python; pannello Debug → «Debugger visuale…», pannello Flusso o palette): scrivi l'eventuale input del programma, LoneCode lo esegue una volta registrando ogni passo, poi lo rivedi con calma **avanti e indietro** (frecce ← →, Home, End o il cursore). Vedi la riga in esecuzione, quante volte ogni riga viene eseguita, le funzioni in corso con le variabili (nuove e cambiate evidenziate), il valore restituito, l'output passo per passo e l'eventuale errore spiegato. Limiti: 5000 passi e 20 secondi.
- **Diagramma di flusso** (pannello Flusso): disegna il programma principale e ogni funzione del file aperto. Rettangoli = istruzioni, parallelogrammi = input/output, rombi = domande Sì/No e cicli, ovali verdi = return. Clic su un blocco per andare alla riga; «Salva come immagine SVG». Nel debugger visuale il pulsante «Diagramma» mostra il blocco in esecuzione.

## Test e profiler

- **Test Explorer** (pannello Test): trova i test di Python (pytest/unittest), Rust, Go e JavaScript e li esegue; «↻ Falliti» riesegue solo quelli falliti. I test falliti finiscono anche in Problemi.
- **Profiler** (palette «Esegui con il profiler»): per Python usa cProfile e mostra le funzioni che prendono più tempo.

## CodeFlow: codice, versioni e repository

La scheda **CodeFlow** in basso (prima si chiamava Utili) raccoglie tutto quello che riguarda il codice del progetto e le sue versioni. Il motore è **Git**: ogni operazione è un comando git vero, niente è simulato.

- **Codice → Converti codice…** (anche dalla palette: «CodeFlow: Converti codice…»): vedi sotto.
- **Repository:** Clona (GitHub, GitLab, Bitbucket o altro server), Repository recenti, Apri repository locale; se la cartella non è ancora un repository, **Inizializza repository**.
- **Stato del progetto:** ramo, file cambiati (elenco a destra, con il significato di ogni lettera passandoci sopra), commit da inviare e da ricevere, conflitti. Da qui: **Attività…** (commit, snapshot ed esecuzioni del progetto in ordine di tempo), **Messe da parte…** e **Snapshot…**.
- **Elenco a destra:** per ogni file **Diff**, **+ Stage**, **− Unstage**, **Annulla modifiche** (il file torna come nell'ultimo commit: chiede conferma e propone prima uno snapshot di sicurezza; i file nuovi non vengono mai cancellati), e per i conflitti **Tieni la mia** / **Tieni la loro**. In fondo: **Stage di tutto** e **Metti da parte tutto…**.
- **Messe da parte (stash):** salva le modifiche, anche i file nuovi, e riporta i file all'ultimo commit; poi **Riprendi** (e togli dall'elenco), **Applica e tieni** o **Elimina** (con conferma). Utile per cambiare ramo o fare un pull senza perdere il lavoro a metà.
- **Commit e cronologia:** messaggio, autore, **Commit di ciò che è in stage**; **Cronologia dei commit…** (le modifiche di ogni commit e le differenze con l'ultimo); **Versioni di un file…** (confronta due versioni del file aperto, anche quella dell'editor, e rimette una versione vecchia nell'editor: la salvi tu, Ctrl+Z annulla).
- **Rami e merge:** cambia ramo (anche un ramo del server), Nuovo ramo, Elimina ramo (mai quello attuale, mai sul server), **Unisci un ramo in questo…** con snapshot di sicurezza proposto; durante un merge **Concludi merge** o **Annulla merge**.
- **Sincronizzazione:** server remoti (collega, togli), **Fetch**, **Pull** (con snapshot di sicurezza proposto) e **Push…** (mostra cosa verrà inviato), sempre con il comando visibile e la conferma. Password e token non vengono salvati.
- **Altri strumenti** (in fondo): strumenti per sviluppatori, dipendenze, installa compilatori, crea programma, aggiornamenti.
- Anche nel pannello destro, **Cronologia** del file: ogni commit si può confrontare con l'editor e rimettere nell'editor.


### Converti codice (Universal Code Converter)

Riscrive il programma aperto nell'editor in un altro linguaggio. Non sostituisce le parole chiave: il programma viene **analizzato** (struttura, funzioni, classi, tipi dei valori, librerie), trasformato in una rappresentazione intermedia e **riscritto** con le regole del nuovo linguaggio; poi il risultato viene **controllato con il compilatore vero**.

1. Apri (o scrivi) il programma nell'editor e premi **CodeFlow → Codice → Converti codice…**.
2. Nella finestra **Converti il tuo codice** vedi il linguaggio rilevato (dal Catalogo), il file e la sua estensione. Scegli il linguaggio di destinazione: compaiono **solo** i linguaggi che il convertitore sa convertire davvero. Il nuovo file prende l'estensione giusta; se un file con quel nome esiste già, ne viene scelto un altro (non si sovrascrive mai niente).
3. **OK**: il nuovo programma si apre in una nuova scheda (con colori, Esegui e server dei linguaggi del nuovo linguaggio), **non ancora salvato**: salvalo con Ctrl+S. Il programma originale resta aperto e non viene toccato.
4. Il **resoconto** mostra: linguaggi e file, elementi convertiti, librerie sostituite, dipendenze mancanti, modifiche fatte, cose da controllare a mano, risultato del compilatore, verifica del comportamento e limiti del nuovo linguaggio. Lo stato è **CONVERSIONE RIUSCITA** (superate le verifiche eseguite), **CONVERSIONE CON AVVISI** (ci sono cose da controllare, oppure il compilatore non è installato e il codice non è stato controllato) o **CONVERSIONE NON COMPLETATA** (niente file, o il codice non ha superato le verifiche). Le righe indicate sono quelle del programma originale.

**Opzioni avanzate:** mantenere i nomi originali (o adattarli alle convenzioni: `somma_totale` → `sommaTotale`), mantenere commenti e documentazione, scrivere in testa al nuovo file cosa è cambiato, mostrare le differenze tra i due programmi, **verificare il comportamento** (esegue il programma originale e quello convertito con lo stesso input e confronta l'output: con i tuoi permessi, in una cartella temporanea, 15 secondi al massimo; non si fa se il programma usa numeri casuali) e il numero di tentativi di **correzione automatica** degli errori del compilatore (le correzioni sono elencate nel resoconto e non cambiano la logica).

**Conversioni disponibili:** Python → JavaScript (Node.js) e Python → Java. Il comportamento di Python viene mantenuto dove l'altro linguaggio è diverso: divisione intera e resto con i negativi, numeri decimali stampati come in Python (2.0), True/False/None, liste e dizionari stampati come in Python, errori ValueError, ZeroDivisionError, IndexError, KeyError, input da tastiera. Per Java i tipi vengono dedotti (int → long, float → double, list → ArrayList, dict → LinkedHashMap); se una variabile cambia tipo, la conversione si ferma e lo dice. Librerie: `math`, `random` e `sys.exit` hanno un equivalente; le altre (numpy, os, json…) vengono segnalate, mai inventate.

**Cosa non si converte ancora** (viene segnalato con la riga): progetti con più file, `with` e file, lambda, generatori, `async`, decoratori, set, `match`, ereditarietà multipla, funzioni passate come valori. Limiti dei linguaggi: in JavaScript gli interi sono esatti fino a 2^53, in Java fino a 2^63 (oltre, errore invece di un risultato sbagliato).
## Sicurezza, snapshot e cronologia

- **Sicurezza** (scheda in basso): scansione del progetto (credenziali esposte, sempre oscurate; codice rischioso per linguaggio), dipendenze, sandbox, controllo dei file sensibili, registro sicurezza. Non modifica né cancella mai file.
- **Snapshot:** copia del progetto con nome e descrizione; si confronta e si ripristina (prima viene fatto uno snapshot di sicurezza).
- **Cronologia del file** (pannello Cronologia): le versioni salvate, gli snapshot e i commit di Git del file, ciascuno confrontabile con l'editor.
- **Confronta** (scheda in basso): due file, due schede, scheda e disco, snapshot e file.
- **Protezione dei dati:** salvataggio sicuro (il file non resta mai a metà), copia nella cronologia prima di ogni sovrascrittura, bozze di recupero dopo una chiusura improvvisa, avviso se un altro programma ha cambiato il file.

## Strumenti

**CodeFlow → Altri strumenti → Strumenti** (o palette): calcolatrice, convertitore di unità, JSON (controlla, formatta, CSV), XML, SQL, codifiche (Base64, URL, HTML, hash, UUID, date), generatore di classi e strutture, riferimenti rapidi di Python, JavaScript, C, Rust, Git, SQL ed espressioni regolari. «Prendi dall'editor» e «Inserisci nell'editor» lavorano sul testo selezionato. Tutto funziona senza rete e senza eseguire codice.

Altri strumenti: **Dipendenze del progetto** (elenco, installa, aggiorna, aggiungi con il gestore ufficiale), **Catalogo linguaggi** (scheda in basso: oltre 70 linguaggi, per ciascuno la scheda con cosa serve e cosa manca).

## Laboratorio didattico

Pannello **Laboratorio** a destra. Gli esercizi stanno in una raccolta (file `.lclab.json`).

- **Studente:** apri una raccolta (o crea quella di esempio), scegli l'esercizio, **Apri / inizia** crea il tuo file con il codice di partenza, **Verifica** esegue davvero il programma con gli input del docente e confronta l'output caso per caso, con errori spiegati. **Suggerimento** mostra gli aiuti uno alla volta. Punti e tentativi restano salvati; **Esporta risultati (CSV)** crea un file per Excel o LibreOffice.
- **Docente:** **Nuova raccolta** o **Modifica**: esercizi in 14 linguaggi, testo, codice di partenza, suggerimenti, soluzione, punti e casi di prova (confronto esatto, contiene, solo numeri, ignora maiuscole). **Salva e prova le soluzioni** controlla che i casi di prova siano giusti; **Copia per gli studenti** toglie le soluzioni.

## Documentare il codice

- **Documenta la funzione** (palette «Documentazione: documenta la funzione sotto il cursore»): aggiunge il commento di documentazione nello stile del linguaggio, con i parametri e il valore restituito già elencati: docstring in Python, JSDoc in JavaScript, Javadoc/Doxygen in Java, C, C++ e Kotlin, commenti XML in C#, `///` in Rust, `//` in Go. Vedi l'anteprima prima di applicarlo; poi sostituisci le frasi «Descrivi…» con le tue.
- **Genera la documentazione del progetto** (palette «Documentazione: genera…»): legge tutti i file del progetto e crea un documento nuovo (Markdown `.md` o pagina web `.html`) con indice, firma e descrizione di ogni funzione, e quante funzioni sono documentate. L'elenco delle funzioni senza documentazione porta direttamente alla riga, per aggiungerla. Il file non sovrascrive mai un file esistente.
- **README del progetto** (palette «Documentazione: crea README.md»): un README di partenza con requisiti, come si avvia, struttura delle cartelle e autore, da completare.
- Cosa conta come documentazione: la docstring sotto `def` in Python; il commento subito sopra la funzione negli altri linguaggi (`/** … */`, `///`, `//`), anche se tra commento e funzione ci sono annotazioni come `@Override` o `#[test]`.

## Impostazioni, profili e scorciatoie

- **Impostazioni** (Ctrl+,): Profilo, Editor, Aspetto, Esecuzione, Linguaggi, Comportamento generale, Aggiornamenti, Scorciatoie; c'è la ricerca tra le impostazioni.
- **Profili:** insiemi separati di impostazioni e scorciatoie (per esempio «Scuola» e «Lavoro»); si creano anche da modello.
- **Scorciatoie:** si cambiano nelle Impostazioni (i conflitti sono evidenziati, si ripristinano una per una o tutte). L'elenco completo è nel capitolo «Scorciatoie» qui sotto.
- **Impostazioni del progetto** (palette «Progetto: impostazioni…»): valgono solo per quella cartella e si salvano in `.lonecode/`.

## Installare, aggiornare e disinstallare

- **Installare:** `LoneCode-Setup.exe` installa in `C:\Program Files\LoneCode` o nella cartella che scegli, con collegamento nel menu Start e, se vuoi, sul desktop e «Apri con LoneCode» per i file di codice.
- **Aggiornamenti** (CodeFlow → Aggiornamenti…): controllo solo quando lo chiedi (o all'avvio, se lo accendi); il pacchetto si installa solo se la sua impronta SHA-256 è corretta, dopo una copia di sicurezza, e se la nuova versione non parte LoneCode torna alla precedente. Se LoneCode è installato con l'installatore (o in Programmi), l'aggiornamento scarica e verifica l'installatore nuovo e lo avvia dopo la tua conferma. «Salta questa versione» evita l'avviso per quella versione; al primo avvio della versione nuova compaiono le novità. Progetti e impostazioni non vengono toccati.
- **Modalità portatile:** un file vuoto `portable.txt` accanto al programma fa salvare impostazioni e dati nella cartella `dati` accanto all'exe (per esempio su una chiavetta).
- **Disinstallare:** Pannello di controllo → Programmi → LoneCode, oppure `Uninstall.exe`. Vengono tolti solo i file installati; i tuoi progetti e le impostazioni restano. Se LoneCode ha scaricato compilatori portatili, ti chiede se togliere anche quelli. I compilatori installati con winget si tolgono da Impostazioni → App.
- **LoneCode completo:** la versione in più parti (`LoneCode-completo-parte1.zip`, `parte2.zip`…) contiene già i compilatori portatili: estrai tutte le parti nella stessa cartella e avvia `LoneCode-App.exe`.
- **Aprire file da Esplora file:** «Apri con LoneCode»; se LoneCode è già aperto il file va nella stessa finestra. I file vengono solo aperti, mai eseguiti.

## Privacy e sicurezza

- Nessuna telemetria: LoneCode non manda dati a nessuno.
- La rete è spenta di default: si usa solo per azioni che chiedi tu (clonare, Fetch/Pull/Push, controllare aggiornamenti, installare compilatori o dipendenze, verificare vulnerabilità note).
- Ogni azione che esegue codice (Esegui, test, Verifica del laboratorio, debugger visuale) chiede conferma; il codice gira con i tuoi permessi, quindi esegui solo programmi di cui ti fidi.
- Le credenziali trovate dalla scansione di sicurezza sono sempre mostrate oscurate.
- File riservati (.env, chiavi, file di credenziali): LoneCode non ne tiene copie nella cronologia né nelle bozze; quando ne apri uno compare un avviso.
- Prima di Esegui vedi anche la configurazione di esecuzione salvata nel progetto; le variabili che fanno caricare altro codice (per esempio LD_PRELOAD o NODE_OPTIONS) sono segnalate in rosso.
- **Sicurezza → LoneCode → «Verifica la sicurezza di LoneCode»** controlla LoneCode stesso su questo computer (accesso, permessi, password salvate per sbaglio, copie di file riservati, cartelle temporanee, rete).
- Niente viene cancellato senza conferma; le correzioni automatiche mostrano sempre l'anteprima e si annullano con Ctrl+Z.

## Limiti noti

- Il terminale non è un vero terminale (PTY): programmi a schermo intero come vim o top non funzionano.
- Il debugger visuale funziona con Python; per JavaScript (Node.js), C, C++ e Rust c'è il debugger normale, senza passo indietro. TypeScript, Go, Java, C# e PHP non hanno ancora un debugger integrato.
- Il Correttore e i diagrammi di flusso guardano un file alla volta: non vedono gli errori che dipendono da altri file (per quelli usa «Controlla il file aperto»).
- Le estensioni vengono elencate e verificate, ma non ancora eseguite.
- La collaborazione in rete non c'è: raccolte di esercizi, risultati e documentazione si scambiano come file.
- File molto grandi (oltre 100.000 righe) si aprono e si colorano, ma la scrittura è più lenta: per questi file conviene il Cerca e il Vai alla riga. «Aiuto: diagnostica interna» mostra i tempi misurati.
- Alcune funzioni hanno bisogno di programmi esterni (compilatori, git, gdb, formattatori): la scheda del Catalogo dice cosa manca e come installarlo.

## Scorciatoie

L'elenco qui sotto viene preso dalle scorciatoie in uso in questo momento (anche quelle cambiate da te).
