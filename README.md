<p align="center"><img src="assets/logo.webp" alt="Logo di LoneCode" width="200"></p>

# LoneCode

Ambiente di sviluppo open source scritto in Rust. Progetto di Clessio.

Stato, architettura e limiti noti: vedi [ARCHITETTURA.md](ARCHITETTURA.md).

```
cargo test
cargo run -p lonecode-cli -- toolchains
```

Strumenti a riga di comando: `toolchains`, `scan`, `search`, `diff`, `snapshot`, `git`, `sandbox` (vedi `lonecode` senza argomenti).

Identità visiva: nuovo logo poligonale (verde, ciano, viola su nero). File: `assets/logo.webp`.

## Come si usa (interfaccia)

- **Esegui** è solo nella barra in alto (F5): salva, chiede conferma e avvia il file in un terminale interattivo (input da tastiera, Stop, «Fine input»).
- **Barra laterale**: cartella di lavoro, *Nuovo file* (sceglie il linguaggio e mette l'estensione giusta), *+ Cartella*, *Rinomina*, **Pulisci codice** (svuota solo l'editor, con conferma e Annulla), *Apri file…*. Non c'è un albero di file.
- **Schede in basso**: Sicurezza, Cerca, Confronta, Git, Snapshot, Catalogo (90 linguaggi, categorie personali).
- **Ctrl+Maiusc+P**: palette dei comandi (compilatori e interpreti, impostazioni, profili, scorciatoie, attività, workspace…).
- Pannello destro (Ctrl+B): Funzioni, Cronologia locale + Git del file, Attività, Debug (Python/pdb), Estensioni (solo elenco).
- Protezione dati: salvataggio atomico che conserva codifica e fine riga, cronologia locale prima di ogni sovrascrittura, bozze di recupero, controllo modifiche esterne, ripristino snapshot con confronto e snapshot di sicurezza automatico.

Altro: ripiegamento codice, vista divisa, macro, modifica a colonna, vai alla definizione/riferimenti/rinomina, correzioni rapide (Ctrl+.), Problemi, Test Explorer, debug con variabili e call stack, workspace multi-cartella, profili con modelli, temi scuri.

Rete spenta di default, nessuna telemetria. Limiti noti e parti incomplete: vedi ARCHITETTURA.md §9.

## Disinstallare

LoneCode non si installa nel sistema (niente collegamenti; il registro viene toccato solo se usi `apri-con-lonecode.bat`). Per toglierlo fai doppio clic su `uninstalla-lonecode.bat`: elenca cosa può togliere (impostazioni in `%APPDATA%\LoneCode`, dati della finestra, programma, o tutto), chiede conferma scrivendo SI e non tocca mai i tuoi progetti, Rust, Git né i compilatori.

## Aprire un file con LoneCode

Prima fai doppio clic su `apri-con-lonecode.bat` e scegli 1: aggiunge «Apri con LoneCode» per tutti i linguaggi del catalogo (solo per il tuo utente, senza amministratore; si toglie con la scelta 2 o con il disinstallatore). Poi: tasto destro su un file → «Apri con» → «Scegli un'altra app» → `LoneCode-App.exe` (spunta «Usa sempre questa app» per i `.py`). Funziona anche trascinando il file sull'exe, o da terminale: `LoneCode-App.exe file.py` (si può passare anche una cartella). Ogni avvio apre una finestra nuova.
