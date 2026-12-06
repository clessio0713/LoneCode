# Guida agli aggiornamenti di LoneCode (GitHub Releases)

Questa guida spiega, passo per passo, come pubblicare una nuova versione di LoneCode
su GitHub in modo che l'Auto-Updater (scheda **CodeFlow → Aggiornamenti…**) la trovi,
la scarichi, la verifichi e la installi.

## Come funziona, in breve

1. Tu pubblichi una **release** su GitHub con quattro file: il pacchetto
   `LoneCode-windows-x64.zip` con la sua impronta `LoneCode-windows-x64.zip.sha256`,
   e l'installatore `LoneCode-Setup.exe` con `LoneCode-Setup.exe.sha256`
   (li prepara tutti `crea-pacchetto-aggiornamento.bat`).
2. In LoneCode, chi usa il programma scrive una volta la repository
   (`proprietario/nome`) e preme **Controlla aggiornamenti**.
3. LoneCode chiede a GitHub solo l'ultima release (nessun dato personale inviato),
   confronta la versione, e se è più recente mostra le note di rilascio.
4. Con **Scarica e verifica** scarica il pacchetto, calcola l'SHA-256 e lo confronta con
   quello pubblicato: se non coincide, si ferma e non installa nulla.
5. Con **Installa**:
   - **LoneCode in una tua cartella**: sostituisce i programmi accanto all'eseguibile
     (anche `LoneCode.exe`, che è lo stesso programma di `LoneCode-App.exe`), dopo averne
     fatto una copia di sicurezza. Con **Riavvia e aggiorna** avvia la nuova versione: se
     non parte entro 30 secondi, o parte ancora la versione vecchia, LoneCode ripristina
     da solo la precedente.
   - **LoneCode installato con LoneCode-Setup** (c'è `file_installati.txt`) **o in una
     cartella protetta come Programmi**: scarica l'installatore nuovo, ne controlla
     l'SHA-256 e, dopo la tua conferma, lo avvia e si chiude. L'installatore aggiorna i
     file nella stessa cartella (Windows chiede il permesso di amministratore se serve) e
     tiene aggiornato l'elenco per il disinstallatore.
6. Al primo avvio della versione nuova compaiono le **novità** (le note della release).
7. **Salta questa versione**: il controllo all'avvio non la segnala più (la successiva sì).

Nessun controllo avviene se non lo chiedi. Il «controllo all'avvio» è spento di default.

## 1. Preparare la repository GitHub (una volta sola)

1. Vai su <https://github.com>, accedi e premi **New repository**.
2. Nome, per esempio `lonecode`. Scegli **Public**: l'Auto-Updater non usa password né
   token, quindi con una repository privata non può scaricare (vedi «Limiti»).
3. Carica il codice: dalla cartella di LoneCode, nella scheda **CodeFlow** di LoneCode
   (Gestione Git) oppure da terminale:
   ```
   git remote add origin https://github.com/TUO-NOME/lonecode.git
   git push -u origin main
   ```

## 2. Preparare una nuova versione

1. Cambia la versione in **un solo punto**: `Cargo.toml` nella radice, riga
   `version = "0.1.17"` (sezione `[workspace.package]`) e la stessa in
   `window/Cargo.toml`. Regola dei numeri: dopo `0.1.50` viene `0.2.1`.
2. Esegui `build-windows.bat`.
3. Esegui `crea-pacchetto-aggiornamento.bat`. Nella cartella `pacchetto-release`
   trovi i due file da pubblicare. Il pacchetto contiene un file `VERSION`
   (versione e piattaforma) che LoneCode controlla prima di installare.

## 3. Creare la release su GitHub

1. Nella pagina della repository: **Releases → Draft a new release**.
2. **Choose a tag**: scrivi `v.0.1.17` (deve essere la stessa versione del pacchetto;
   sono accettati anche `v0.1.17` e `0.1.17`) e premi **Create new tag**.
3. **Release title**: `LoneCode v.0.1.17`.
4. Nella descrizione scrivi le note di rilascio (cosa è cambiato): LoneCode le mostra
   prima di scaricare.
5. Trascina nella zona «Attach binaries» i quattro file della cartella `pacchetto-release`:
   `LoneCode-windows-x64.zip`, `LoneCode-windows-x64.zip.sha256`,
   `LoneCode-Setup.exe` e `LoneCode-Setup.exe.sha256`.
   I nomi devono essere esattamente questi.
6. Lascia **non** spuntato «Set as a pre-release» e premi **Publish release**.
   LoneCode legge solo l'ultima release pubblicata (`releases/latest`).

## 4. Collegare LoneCode alla repository

1. Apri LoneCode → scheda **CodeFlow** → **Aggiornamenti…**
2. In «Repository GitHub delle release» scrivi `TUO-NOME/lonecode`
   (va bene anche incollare `https://github.com/TUO-NOME/lonecode`) e premi
   **Salva impostazioni**.
3. Se vuoi, spunta «Controlla all'avvio» (al massimo una volta al giorno).

## 5. Provare l'aggiornamento

1. Tieni una copia della cartella di LoneCode con la versione vecchia (es. 0.1.16).
2. Pubblica la release 0.1.17 come sopra.
3. Avvia la versione vecchia → **Aggiornamenti… → Controlla aggiornamenti**: deve
   comparire «Aggiornamento disponibile: v.0.1.17» con le tue note.
4. **Scarica e verifica** → **Installa** → **Riavvia e aggiorna**.
5. In alto a sinistra deve comparire `v.0.1.17`.

Per provare il ripristino: modifica un byte del file `.sha256` in una release di prova:
LoneCode deve rifiutare il pacchetto con «VERIFICA FALLITA».

## Dove finiscono i file

- Programmi: nella cartella di `LoneCode-App.exe` (solo i file elencati nel pacchetto).
- Copie di sicurezza: `%APPDATA%\LoneCode\update\backup\<versione precedente>\`.
- Registro degli aggiornamenti: `%APPDATA%\LoneCode\update\update.log`
  (solo esito ed errori: nessuna credenziale, nessun percorso dei tuoi progetti).
- Progetti, impostazioni, cronologia: **non vengono toccati**.

## Annullare un aggiornamento

Se la nuova versione non parte, LoneCode ripristina la precedente da solo.
Se un aggiornamento viene interrotto (es. il PC si spegne), al successivo avvio
LoneCode lo riconosce dal file `journal.txt` e ripristina la versione precedente.
In ogni caso le copie sono in `%APPDATA%\LoneCode\update\backup\`.

## Limiti attuali (detti chiaramente)

- **Solo repository pubbliche**: non viene usato nessun token GitHub.
- **Nessuna firma digitale**: la verifica è con SHA-256 pubblicato nella stessa
  release. Protegge da download corrotti o incompleti e da file sostituiti durante
  il trasferimento, **non** da chi controllasse il tuo account GitHub. Proteggi
  l'account con l'autenticazione a due fattori.
- Serve `curl.exe` e `tar.exe`, presenti in Windows 10 (1803 o successivo) e 11.
- Se LoneCode è in una cartella protetta (es. `C:\Program Files`) l'aggiornamento passa
  dall'installatore: la release deve contenere `LoneCode-Setup.exe` e il suo `.sha256`.
- La versione va solo avanti: una release con numero uguale o più basso non viene mai
  proposta (dopo 0.x.50 viene 0.(x+1).0).
- Solo Windows x64 (`platform=windows-x64`).
- Il flusso completo (download reale da GitHub e riavvio su Windows) è stato
  provato con pacchetti finti e programmi di prova, non ancora su un PC Windows
  con una release vera: fai la prova del punto 5 prima di distribuirlo.
