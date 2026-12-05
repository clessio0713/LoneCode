/* ===================== Punto 9: strumenti in stile Visual Studio ===================== */

/* ---------- Dipendenze del progetto: elenco dai manifesti e comandi ufficiali (con conferma) ---------- */
async function depsDialog() {
  if (!cwd) { showMsg("Imposta prima la cartella del progetto."); return; }
  let ms; try { ms = await callJ("deps_list", {dir: cwd}); } catch (e) { showMsg(e.message); return; }
  if (!ms.length) { showMsg("Nessun file di dipendenze trovato in «" + cwd + "» (Cargo.toml, package.json, requirements.txt, pyproject.toml, go.mod, .csproj)."); return; }
  const sep = cwd.includes("\\") ? "\\" : "/";
  const run = async (m, cmd, what) => {
    cmd = cmd.replace(/^python /, (typeof PY !== "undefined" ? PY : "python") + " ");
    const dir = m.sub ? cwd.replace(/[\\/]$/, "") + sep + m.sub.split("/").join(sep) : cwd;
    if (!(await confirmBox(what, "Comando: " + cmd + "\n\nCartella: " + dir + "\n\nIl gestore dei pacchetti di solito usa internet per scaricare. Gira con i tuoi permessi; l'output compare nel terminale in basso.", "Esegui"))) return;
    closeModal && closeModal(null);
    try { addProc(await callJ("task_start", {dir, cmd, name: "Dipendenze", confirm: "1", secs: "0"})); } catch (e) { showMsg(e.message); }
  };
  const body = el("div", {});
  ms.forEach((m) => {
    body.appendChild(el("div", {className: "grp", textContent: m.rel + " — " + m.eco + " (" + m.deps.length + ")", style: "margin-top:8px"}));
    const tb = el("div", {className: "plist", style: "max-height:200px;overflow:auto"});
    if (!m.deps.length) tb.appendChild(el("div", {className: "note", textContent: "Nessuna dipendenza dichiarata."}));
    m.deps.forEach((d) => tb.appendChild(el("div", {}, [el("span", {textContent: d.name}), el("small", {textContent: (d.version || "qualsiasi versione") + (d.kind !== "normale" ? " · " + d.kind : "")})])));
    body.appendChild(tb);
    body.appendChild(el("div", {className: "row", style: "margin-top:4px"}, [
      el("button", {className: "btn sm", textContent: "Installa", title: m.install, onclick: () => run(m, m.install, "Installare le dipendenze?")}),
      el("button", {className: "btn sm", textContent: "Aggiorna", title: m.update, onclick: () => run(m, m.update, "Aggiornare le dipendenze?")}),
      el("button", {className: "btn sm", textContent: "Aggiungi…", onclick: async () => {
        const n = await askText("Aggiungi una dipendenza", "Nome del pacchetto (" + m.eco + ")", "", "Esempio: " + m.add.replace("{}", "nome"));
        if (!n) return;
        if (!/^[A-Za-z0-9._@\/:+=<>~^-]{1,200}$/.test(n.trim())) { showMsg("Nome non valido: usa solo lettere, cifre e . _ @ / : + = < > ~ ^ -"); return; }
        run(m, m.add.replace("{}", n.trim()), "Aggiungere «" + n.trim() + "»?");
      }})]));
  });
  body.appendChild(el("div", {className: "note", style: "margin-top:8px", textContent: "Nulla parte senza la tua conferma. Per i problemi delle dipendenze (versioni non fissate, sorgenti insicure) e le vulnerabilità note: scheda Sicurezza → Dipendenze."}));
  await dialog("Dipendenze del progetto", [body], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}

/* ---------- Profiler: Python con cProfile (tempo per funzione), nel terminale ---------- */
async function profileRun() {
  const t = curTab();
  if (!t || !t.path) { showMsg("Apri il file Python da analizzare."); return; }
  if (t.ext !== "py") { showMsg("Il profiler integrato funziona con Python (cProfile, incluso in Python): mostra quante volte viene chiamata ogni funzione e quanto tempo richiede. Per gli altri linguaggi usa gli strumenti del loro ecosistema (per esempio «cargo flamegraph», «go test -cpuprofile», gli strumenti di Visual Studio per .NET)."); return; }
  if (isDirty(t)) { if (!(await confirmBox("Modifiche non salvate", "Salvare «" + baseName(t.path) + "» prima di analizzarlo?", "Salva e analizza"))) return; await saveTab(t); if (isDirty(t)) return; }
  const cmd = (typeof PY !== "undefined" ? PY : "python") + " -m cProfile -s cumulative " + JSON.stringify(t.path);
  if (!(await confirmBox("Analizzare le prestazioni?", "Il programma viene eseguito con il profiler di Python:\n\n" + cmd + "\n\nAlla fine, nel terminale, trovi la tabella delle funzioni ordinate per tempo totale (cumtime): le prime righe sono quelle che pesano di più. Gira con i tuoi permessi.", "Esegui con il profiler"))) return;
  try { addProc(await callJ("task_start", {dir: dirOf(t.path), cmd, name: "Profiler", confirm: "1", secs: String(SET().runSecs || 0)})); } catch (e) { showMsg(e.message); }
}

/* ---------- Git: elimina un ramo locale (con conferma; mai quello attuale, mai sul server) ---------- */
async function gitBranchDelete(dir, names, done) {
  const sel = el("select", {}, names.map((n) => el("option", {value: n, textContent: n})));
  const v = await dialog("Elimina ramo", [labelOf("Ramo da eliminare ", sel), el("div", {className: "note", textContent: "Si elimina solo il ramo sul tuo computer. Se contiene commit che non sono in nessun altro ramo, Git rifiuta e te lo chiedo di nuovo."})], [{label: "Annulla", value: null}, {label: "Elimina", cls: "danger", value: true}]);
  if (!v) return;
  const n = sel.value;
  let r = await api("git_branch_delete", {dir, name: n, confirm: "1"});
  if (!r.ok && /li perderesti|not fully merged/.test(r.error)) {
    if (await confirmBox("Il ramo ha commit non uniti", "«" + n + "» contiene commit che non sono in nessun altro ramo:\n\n" + r.error + "\n\nEliminandolo li perdi (restano recuperabili solo per un po' con «git reflog»). Eliminarlo comunque?", "Elimina comunque", true)) r = await api("git_branch_delete", {dir, name: n, confirm: "1", force: "1"});
    else { showOut("Ramo «" + n + "» non eliminato.", false); return; }
  }
  showOut(r.ok ? r.text : r.error, !r.ok);
  if (done) done();
}
