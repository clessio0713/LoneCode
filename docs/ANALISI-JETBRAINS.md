# LoneCode — Analisi «livello JetBrains» e avanzamento

Autore del progetto: Clessio Barone. Data: 6 dicembre 2026. Base analizzata: LoneCode v.0.1.43 (circa 36.000 righe: Rust per server locale, esecuzione, Git, LSP, debugger, sicurezza; HTML/JS per l'interfaccia in WebView2).

I prodotti JetBrains sono solo un riferimento per le funzioni. Non viene copiato codice, architettura proprietaria, nome o grafica.

Legenda: ✅ funziona ed è verificato da test · 🟡 c'è ma è limitato · ❌ non c'è.

## 1. Stato iniziale per area (v.0.1.43)

| # | Area | Stato | Cosa c'è | Cosa manca o è limitato |
|---|---|---|---|---|
| 1 | Architettura | ✅ | Workspace Rust (12 crate, solo libreria standard), server HTTP locale con token, interfaccia JS concatenata in una pagina, API per nome | Nessun limite bloccante |
| 2 | Linguaggi supportati | ✅ | 90 linguaggi nel Catalogo, esecuzione reale per quelli con strumenti installati | — |
| 3 | Catalogo linguaggi | 🟡 | Scheda per linguaggio: compilatore, interprete, server LSP, formatter, stato installato | Manca una riga unica «cosa funziona davvero» (debug, test, profiler) per linguaggio → Fase 2 |
| 4 | CodeFlow | ✅ | Codice, versioni, Git, repository, Converti codice | — |
| 5 | Editor | ✅ | Schede, multi-cursore, colonna, vista divisa modificabile, minimappa, ripiegamento, macro, segnalibri, appunti | Mancavano percorso nel codice (breadcrumbs) e modelli di codice |
| 6 | Compilazione | ✅ | Debug/Release per C, C++, Rust, Go; Crea programma; cross-compilazione dove possibile | Profili di build per altri ecosistemi → Fase 5 |
| 7 | Esecuzione | ✅ | Terminale, input, stop dell'albero dei processi, configurazioni per file, cronologia | — |
| 8 | Terminale | 🟡 | Comandi e programmi con input | Non è un PTY (vim, top no) |
| 9 | Progetti | ✅ | Workspace multi-cartella, impostazioni di progetto, nuovo progetto da modello | — |
| 10 | File | ✅ | Salvataggio protetto, codifiche, fine riga, bozze di recupero, cronologia locale, snapshot | — |
| 11 | Evidenziazione | ✅ | Regole per ~90 linguaggi | Nessuna analisi semantica dei colori |
| 12 | IntelliSense | 🟡→✅ | Completamento LSP (14 server) e locale, firme, informazioni | Senza server: parole e simboli del file (dichiarato) |
| 13 | Diagnostica | ✅ | Correttore mentre scrivi, compilatore reale, LSP, pannello Problemi, F8 | — |
| 14 | Errori | ✅ | Spiegazioni in italiano dei messaggi più comuni | — |
| 15 | Git | ✅ | Stato, stage, commit, branch, merge con conflitti, stash, remote, push/pull con anteprima, cronologia file | Mancano blame, cherry-pick, rebase → Fase 3 |
| 16 | Impostazioni | ✅ | Profili, scorciatoie personalizzabili, temi, modalità Developer/Education/Beginner | — |
| 17 | Interfaccia | ✅ | Palette comandi, pannelli, stato | — |
| 18 | Plugin | 🟡 | Manifesto e permessi verificati (crate `lonecode-plugins`) | Nessun runtime che li esegua → Fase 5 |
| 19 | AI | ❌ | Nessuna funzione AI | Fase 4: richiede un servizio esterno, quindi il consenso esplicito dell'utente e una chiave salvata in modo sicuro |
| 20 | Test automatici | ✅ | 373 test Rust + prove dell'interfaccia con Playwright | — |

### Fase 1 dettagliata (punto 2 del piano)

| Funzione | Prima | Dopo v.0.1.44 |
|---|---|---|
| IntelliSense, firme, informazioni | ✅ LSP + locale | invariato |
| Analisi in tempo reale, problemi con riga, gravità, correzione | ✅ | invariato |
| Vai a definizione / dichiarazione / riferimenti / indietro-avanti | ✅ | invariato |
| **Vai all'implementazione** | ❌ | ✅ LSP + indice del progetto |
| **Ricerca simboli in tutto il progetto** | 🟡 solo file aperti | ✅ indice del progetto + LSP `workspace/symbol` |
| **Gerarchia delle classi** | ❌ | ✅ indice del progetto (basi e derivate, anche indirette) |
| **Gerarchia delle chiamate** | ❌ | ✅ LSP (chi la chiama / chi chiama lei, espandibile) |
| **Percorso nel codice (breadcrumbs)** | ❌ | ✅ |
| Rinomina, estrai variabile/funzione, organizza import, azioni LSP, anteprima, annulla | ✅ | invariato |
| Estrai costante, cambia firma | 🟡 solo se il server LSP li offre (azioni Ctrl+.) | invariato |
| Debugger: breakpoint (anche condizionali), passi, stack, watch, console, eccezioni | ✅ | invariato |
| **Debugger: cambiare il valore di una variabile** | ❌ | ✅ pdb, gdb; 🟡 Node.js (limite di V8 sulle variabili locali semplici, dichiarato) |
| Formatter reali per linguaggio, documento e selezione | ✅ | invariato |
| **Formatta al salvataggio, per tipo di file** | ❌ | ✅ |
| **Modelli di codice (live templates)** | ❌ | ✅ 8 linguaggi + modelli dell'utente |
| Test Explorer (pytest/unittest, cargo, go, npm), rieseguire i falliti | ✅ | invariato |

## 2. Piano delle fasi

1. **Fase 1 – IDE professionale**: completata con v.0.1.44 per le parti mancanti elencate sopra. Restano fuori: estrai costante e cambia firma senza server LSP.
2. **Fase 2 – Language Services**: scheda unica per linguaggio con le capacità reali (riconosciuto, evidenziato, IntelliSense, esecuzione, debug, test, formatter); DAP per Go (delve) e altri debugger; Test Explorer per JUnit e dotnet test.
3. **Fase 3 – Strumenti professionali**: Git blame, cherry-pick, rebase guidato; Database Manager solo per database con integrazione reale (SQLite per primo); analisi di qualità del progetto con regole spiegabili; profiler oltre Python.
4. **Fase 4 – AI**: solo con il consenso esplicito e trasparente dell'utente (il codice esce dal computer), chiave non salvata in chiaro; LoneCode deve funzionare uguale senza AI.
5. **Fase 5 – Ecosistema**: runtime dei plugin isolato, attività di progetto, build e sviluppo remoto/container opzionali.

## 3. Avanzamento v.0.1.44 (Fase 1)

### Implementato e verificato
- Indice dei simboli del progetto (`symbols.rs`): Python, JavaScript/TypeScript, Rust, Go, Java, C#, Kotlin, C/C++, PHP, Ruby, Lua (Swift, Dart e Scala con le stesse regole delle graffe). Contenitori, righe di inizio e fine, classi base; memoria per file con rilettura dei soli file cambiati. Test su sorgenti di esempio di ogni linguaggio e sui sorgenti di LoneCode stesso.
- API `sym_project`, `sym_hierarchy`, `sym_impls`, `sym_file`.
- LSP: `implementation`, `workspace_symbol`, gerarchia delle chiamate (`prepareCallHierarchy`, `incomingCalls`, `outgoingCalls`); i server che non sanno fare una cosa lo dicono in una frase chiara. Test reale con pyright.
- Interfaccia: percorso nel codice, Cerca simbolo nel progetto (Ctrl+Alt+O), Vai all'implementazione (Ctrl+Alt+B), Gerarchia del tipo (Ctrl+Maiusc+H), Gerarchia delle chiamate (Ctrl+Alt+H), modelli di codice (Tab, Ctrl+Alt+J, gestione), Formatta al salvataggio, Cambia valore nel debugger.
- Node.js: `Debugger.setVariableValue` con rilettura dei valori dopo la modifica (test reale).

### Implementato ma non completamente verificato
- Implementazioni tramite rust-analyzer e typescript-language-server: il codice usa la richiesta standard LSP, ma nel test automatico è stato provato solo pyright (che risponde «non sa»; si passa all'indice).

### Limiti dichiarati
- L'indice è un'analisi del testo: niente risoluzione di import, alias e tipi generici.
- Node.js/V8: il cambio di una semplice variabile locale può non essere usato dal programma.
