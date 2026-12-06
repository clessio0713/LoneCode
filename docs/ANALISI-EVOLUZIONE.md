# LoneCode — Analisi per l'evoluzione professionale (FASE 1 e FASE 2)

Autore del progetto: Clessio Barone. Data: 6 dicembre 2026. Base: LoneCode v.0.1.39 (v.0.1.38 pubblicata + CodeFlow, ancora da pubblicare).

Codice analizzato: 33.500 righe (Rust: server locale, motore di esecuzione, Git, sicurezza, snapshot, installatore; HTML/JS: interfaccia in WebView2). Nessun file modificato durante questa analisi.

Legenda dello **stato reale**: ✅ funziona ed è verificato da test o da prove · 🟡 funziona ma è limitato · ❌ non c'è.
**Difficoltà**: B bassa · M media · A alta. **Priorità**: 1 subito · 2 dopo · 3 più avanti.

## FASE 1 — Tabella delle funzionalità

### 2. IntelliSense e analisi del codice

| Funzionalità | Stato reale | Problemi individuati | Miglioramento necessario | Diff. | Prior. |
|---|---|---|---|---|---|
| Client LSP (pyright, rust-analyzer, gopls, typescript-language-server, clangd) | ✅ (v.0.1.40: 14 server, elenco con stato, ferma/riavvia, ultimo errore e messaggi del server, come installarli) — prima 🟡 | 5 server; completamento, definizione, hover, riferimenti, rinomina, firma, diagnostica. Avvio e arresto ci sono, ma senza pannello di stato né riavvio dopo un crash | Gestione server: stato, avvio/arresto/riavvio, errori, server mancanti con «Installa»; più server (jdtls, csharp-ls/OmniSharp, intelephense, lua-language-server…) | M | 1 |
| Completamento senza LSP | 🟡 | Parole del file e snippet: non conosce tipi né import | Resta come ripiego; dire chiaramente quando c'è l'LSP | B | 2 |
| Azioni rapide dal server (code actions) | ✅ (v.0.1.40, con anteprima; resolve, comandi e applyEdit gestiti) — prima ❌ | Ctrl+. mostra solo le correzioni del Correttore | `textDocument/codeAction` con anteprima | M | 1 |
| Errori semantici evidenziati | 🟡 | Diagnostica LSP nel pannello Problemi e sottolineata | Aggiornamento mentre scrivi più affidabile; mostrare la fonte | B | 2 |

### 3. Refactoring

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Rinomina simbolo | 🟡 | Via LSP (se c'è il server); senza server solo cerca/sostituisci | Anteprima delle modifiche su più file, annulla tutto in un colpo | M | 1 |
| Trova riferimenti / occorrenze | ✅ (LSP) / ✅ (testo) | — | Elenco raggruppato per file | B | 2 |
| Estrai funzione, organizza import | ✅ (v.0.1.40: dal server con le code actions, se il server li offre; pyright libero no) — prima 🟡 | «Organizza import» per alcuni linguaggi a regole; estrai funzione no | Code actions LSP (`refactor.extract`, `source.organizeImports`) | M | 1 |
| Codice inutilizzato | 🟡 | Dagli avvisi del compilatore/LSP | Filtro dedicato nel pannello Problemi | B | 3 |

### 4. Debugger

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Python (pdb), C/C++/Rust (gdb) | ✅ | Breakpoint, continua, Step Into/Over/Out, variabili, watch, stack | — | — | — |
| Breakpoint condizionali e con conteggio | ✅ (v.0.1.41) — prima ❌ | | `break file:riga if cond` (pdb e gdb) e `ignore` (gdb) / contatore (pdb) | B | 1 |
| Eccezioni (fermarsi quando avviene) | ✅ (v.0.1.41: C++ throw, panic di Rust, Node; Python post-mortem mostrato) — prima 🟡 | pdb si ferma alla fine; gdb no `catch throw` | `catch throw` (gdb), post-mortem Python | B | 2 |
| Valori durante l'esecuzione (in linea) | ✅ (v.0.1.41, sulla riga ferma) — prima ❌ | | Valori delle variabili accanto alle righe quando il programma è fermo | M | 2 |
| Debugger per JavaScript/TypeScript, Go, Java, C#, PHP | 🟡 (v.0.1.41: JavaScript con Node.js; TypeScript, Go, Java, C#, PHP ancora no) — prima ❌ | Non dichiarato | Uno alla volta, con DAP (Debug Adapter Protocol): Node (inspector), Go (delve), Java (jdb/java-debug), C# (netcoredbg), PHP (Xdebug). Prima Node.js e Go | A | 2 |

### 5. Progetti e configurazioni

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Configurazioni di esecuzione per file (argomenti, cartella, variabili) | ✅ | Salvate in `.lonecode/project.json` | Più configurazioni con nome, Debug/Release per progetto, avvio di più configurazioni insieme | M | 2 |
| Workspace | 🟡 | C'è il workspace di più cartelle | Configurazioni per progetto nel workspace | M | 3 |
| Attività personalizzate | ✅ | `.lonecode/tasks.json` | Attività che dipendono da altre | B | 3 |

### 6. Test

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Pannello Test: pytest/unittest, cargo test, go test, npm test | ✅ | Tutti, uno, ripeti i falliti, dettagli | Gruppi (file/classe), JUnit (Maven/Gradle), `dotnet test`, PHPUnit | M | 2 |
| Copertura del codice | ❌ | | `coverage.py`, `cargo llvm-cov`, `go test -cover`: percentuale per file e righe non coperte | M | 2 |

### 7. Estensioni

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Elenco e verifica del manifesto | 🟡 | Le estensioni **non vengono eseguite** | Primo passo sicuro: estensioni **dichiarative** (temi, linguaggi, snippet, formattatori/analizzatori come comandi esterni) con permessi dichiarati e confermati. Poi codice in sandbox | A | 2 |
| Catalogo, installazione, aggiornamento, dipendenze, compatibilità | ❌ | Non c'è un registro | Catalogo come repository GitHub con indice firmato | A | 3 |

### 8. Assistente AI

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Chat, spiegazioni, generazione, modifiche con anteprima | ❌ | Il Correttore spiega gli errori senza AI | Pannello «Assistente»: provider a scelta (modello **locale** con Ollama come predefinito, oppure API come Anthropic/OpenAI con la tua chiave), **niente parte senza il tuo clic**, si vede sempre cosa viene inviato, modifiche come anteprima/diff da approvare, chiave API cifrata con DPAPI di Windows | A | 1 |

### 9. Editor

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Selezione multipla e a colonna, regex, macro, formattazione, anteprima Markdown, confronto, file grandi, sessioni | ✅ | Verificate dalla prova dell'interfaccia | — | — | — |
| Minimap | ✅ (v.0.1.42) — prima ❌ | | Colonna a destra con la forma del file e la zona visibile | M | 2 |
| Editor diviso (due file affiancati) | ✅ (v.0.1.42: la vista divisa, prima in sola lettura, ora si modifica; non ha ancora il completamento e il resto dell'editor principale) — prima 🟡 (l'analisi diceva ❌: c'era già la vista divisa in sola lettura) | | Due pannelli affiancati, ognuno con le sue schede | A | 2 |
| Cronologia degli appunti | ✅ (v.0.1.42) — prima ❌ | | Ultimi 20 testi copiati, solo in memoria (non su disco: possono contenere password) | B | 3 |
| Formattazione della sola selezione | ✅ (v.0.1.42, con il server del linguaggio se lo sa fare) — prima 🟡 | Formatta il file intero | `textDocument/rangeFormatting` | B | 3 |

### 10. Git e GitHub (CodeFlow)

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Stato, stage, commit, rami, merge, conflitti, stash, pull/push, cronologia, versioni dei file | ✅ (v.0.1.39) | | — | — | — |
| Grafico dei commit | ❌ | | Grafico dei rami nella Cronologia | M | 2 |
| Risoluzione visuale dei conflitti | 🟡 | Solo «tieni la mia/la loro» per file intero | Vista a tre colonne, scelta blocco per blocco | M | 2 |
| Commit selettivi (parti di file) | ❌ | Stage per file intero | Stage per blocco (hunk) | M | 2 |
| Worktree | ❌ | | Elenco, crea, apri, togli | B | 3 |
| Integrazione GitHub (issue, pull request) | ❌ | | Con `gh` o API GitHub con token cifrato | M | 3 |

### 11. Profiler e diagnostica

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Profiler | 🟡 | Solo Python (cProfile), risultato come testo | Tabella ordinabile; memoria (tracemalloc), tempi e memoria di picco di ogni Esegui per tutti i linguaggi | M | 2 |
| Diagnostica interna di LoneCode | ✅ | Tempi delle richieste, memoria | — | — | — |

### 12. Personalizzazione

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Modalità Developer/Education/Beginner, temi, scorciatoie, profili | ✅ | | Temi importabili da file, esporta/importa tutto il profilo, pannelli nascondibili e ordinabili | M | 3 |

### 13. Compilazione ed esecuzione

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Esegui, Stop, input, Debug/Release, errori nel pannello, compilatori | ✅ | Verificato con Python, C, Java, JS, Rust; l'interfaccia non si blocca (processi su thread separati) | Compilazione incrementale per progetti C/C++ (CMake/Make se presenti) | M | 3 |

### 14. Sicurezza

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Aggiornamenti verificati | 🟡 | **Il controllo SHA-256 usa un'impronta pubblicata nella stessa release**: protegge da download rovinati, **non** da un account GitHub compromesso | **Firma Ed25519**: chiave pubblica dentro LoneCode, chiave privata solo sul tuo PC (cifrata); ogni release porta `.sig`; LoneCode rifiuta un aggiornamento senza firma valida | M | 1 |
| Download dei compilatori | 🟡 | Impronta dal sito ufficiale (stessa fonte del file) | Accettabile per fonti ufficiali; documentarlo così | B | 3 |
| Chiavi API (per l'AI) | ❌ | | DPAPI di Windows, mai in chiaro, mai nei log | B | 1 (con l'AI) |
| Programmi eseguiti | 🟡 | Girano con i tuoi permessi | Job Object di Windows: limite di memoria e tempo, chiusura di tutti i processi figli | M | 2 |

### 15–17. Prestazioni, interfaccia, documentazione

| Funzionalità | Stato reale | Problemi | Miglioramento | Diff. | Prior. |
|---|---|---|---|---|---|
| Prestazioni (punto 18 precedente) | ✅ | Disegno solo delle righe visibili, terminale a blocchi | Misure di avvio e RAM su Windows nel rapporto | B | 3 |
| Command Palette | ✅ | 152 comandi, tutti provati | Ogni funzione nuova deve avere il suo comando | B | sempre |
| Documentazione | 🟡 | Manca la documentazione per sviluppatori di estensioni | La si scrive insieme alle estensioni | B | con le estensioni |

## FASE 2 — Architettura: come aggiungere senza rompere

- **Nessun cambio di architettura.** Server locale in Rust + interfaccia JS in WebView2 restano. Ogni gruppo aggiunge un modulo Rust (come `compilers.rs`, `visual.rs`) e un file JS (come `js_codeflow.js`), con le sue API in `api2.rs`.
- **Niente dipendenze pesanti:** il progetto è in Rust senza librerie esterne. Per la firma Ed25519 serve una piccola implementazione verificata (o la crate `ed25519-dalek`, che però richiede la rete per compilare la prima volta: da decidere). L'AI usa HTTP verso il provider tramite il client già usato dall'aggiornamento.
- **LSP e DAP** sono protocolli simili (JSON su stdin/stdout): il client LSP esistente diventa la base anche per il debugger multi-linguaggio.
- **Sicurezza prima di tutto:** l'AI e le estensioni non hanno accesso ai file da sole: passano dalle stesse conferme e anteprime già usate per Applica correzione, Annulla modifiche e Rinomina.
- **Verifica su Windows a ogni gruppo:** compilazione sul PC, `verifica-installazione.bat` e una prova del gruppo nuovo.

## Gruppi di lavoro proposti (in ordine)

1. **Sicurezza degli aggiornamenti:** firma Ed25519 delle release. Priorità 1, perché è un rischio vero oggi.
2. **IntelliSense e refactoring:** gestione dei server LSP, code actions (correzioni rapide, estrai funzione, organizza import), rinomina con anteprima su più file, nuovi server (Java, C#, PHP, Lua).
3. **Debugger:** breakpoint condizionali e con conteggio, eccezioni, valori in linea; poi Node.js e Go con DAP.
4. **Assistente AI** (locale con Ollama o API con chiave cifrata), con anteprima e approvazione di ogni modifica.
5. **Editor:** minimap, editor diviso, cronologia degli appunti, formattazione della selezione.
6. **CodeFlow:** grafico dei commit, conflitti blocco per blocco, stage per blocco, worktree.
7. **Test e profiler:** copertura, JUnit/dotnet/PHPUnit, profiler con tabelle e memoria.
8. **Estensioni dichiarative** sicure, poi catalogo.
9. **Progetti e personalizzazione:** configurazioni con nome, Debug/Release per progetto, avvio multiplo, temi importabili, layout.

Dopo ogni gruppo: compilazione Debug e Release, test automatici (con test nuovi), prova dell'interfaccia, prova su Windows, nuova versione.

## Domande prima di iniziare

- **Firma degli aggiornamenti:** la chiave privata deve restare solo sul tuo PC e firmare ogni release. Va bene che `crea-pacchetto-aggiornamento.bat` firmi con una chiave salvata cifrata sul tuo PC (la password la scrivi tu ogni volta)?
- **Assistente AI:** quale provider vuoi per primo: un modello locale gratuito (Ollama, niente esce dal PC) o un servizio online con la tua chiave API (Anthropic, OpenAI…)?
