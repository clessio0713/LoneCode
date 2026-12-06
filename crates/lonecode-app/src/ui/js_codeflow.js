/* ===================== CodeFlow: gestione del codice e delle versioni =====================
   CodeFlow è la scheda in basso (ex «Utili»). Git resta il motore: ogni operazione è un comando git vero
   (lonecode-git), con conferma per quelle che possono far perdere lavoro e, prima di quelle rischiose,
   la proposta di uno snapshot di sicurezza del progetto. */
function cfHeader(f) {
  f.appendChild(el("div", {className: "note", textContent: "CodeFlow: codice, versioni e repository. Il motore è Git: ogni operazione è un comando git vero."}));
  cfCodeGroup(f);
}
/* gruppo «Codice»: strumenti che lavorano sul documento aperto nell'editor */
function cfCodeGroup(f) {
  f.appendChild(el("div", {className: "grp", textContent: "Codice", style: "margin:2px 0"}));
  f.appendChild(el("button", {className: "btn primary", textContent: "Converti codice…", title: "Riscrive il programma aperto nell'editor in un altro linguaggio (Universal Code Converter): l'originale resta com'è, il risultato si apre in una nuova scheda", onclick: () => convertCode()}));
}
function cfStatusWord(e) {
  if (e.conflict) return "in conflitto";
  const w = {M: "modificato", A: "nuovo (in stage)", D: "cancellato", R: "rinominato", C: "copiato", "?": "nuovo, non ancora in Git"};
  const parts = [];
  if (e.i !== " " && e.i !== "?") parts.push("in stage: " + (w[e.i] || e.i));
  if (e.w !== " ") parts.push(e.i === "?" ? w["?"] : "non in stage: " + (w[e.w] || e.w));
  return parts.join(" · ");
}

/* snapshot di sicurezza del progetto prima di un'operazione rischiosa (pull, merge, annulla modifiche) */
async function cfSafety(label) {
  if (!cwd) return true;
  const id = "prima-di-" + label.replace(/[^\w.-]+/g, "-").toLowerCase() + "-" + new Date().toISOString().replace(/[-:T]/g, "").slice(0, 14);
  showOut("Creo lo snapshot di sicurezza…", false);
  let r = await api("snap_create", {dir: cwd, id});
  if (!r.ok && isBig(r.error)) { if (!(await askBig(r.error))) { showOut("Snapshot di sicurezza non creato: operazione annullata.", false); return false; } r = await api("snap_create", {dir: cwd, id, confirm_big: "1"}); }
  if (!r.ok) { const go = await confirmBox("Snapshot non riuscito", "Non riesco a creare lo snapshot di sicurezza:\n" + r.error + "\n\nContinuare senza?", "Continua senza", true); return go; }
  try { await call("snap_meta", {dir: cwd, id, name: "Prima di: " + label, desc: "Creato da CodeFlow"}); } catch (e) { /* resta l'id */ }
  showOut("Snapshot di sicurezza creato (scheda Snapshot): «" + id + "».", false);
  return true;
}
/* casella «crea prima uno snapshot» per le finestre di conferma */
function cfSafetyBox() {
  const [c, l] = chk("Crea prima uno snapshot di sicurezza del progetto (consigliato: lo trovi nella scheda Snapshot)");
  c.checked = true;
  return [c, l];
}

/* ---------- annulla le modifiche locali di un file ---------- */
async function cfDiscard(dir, st, paths, f) {
  const open = tabs.filter((t) => paths.some((p) => samePath(t.path, join(st.root, p))));
  const [snap, snapL] = cfSafetyBox();
  const kids = [el("p", {textContent: "I file torneranno come nell'ultimo commit (" + st.branch + "):"}), el("pre", {textContent: paths.join("\n")}),
    el("div", {className: "note", style: "color:var(--err2)", textContent: "Le modifiche fatte dopo l'ultimo commit andranno perse." + (open.some(isDirty) ? " Anche quelle non salvate nell'editor." : "") + " Se vuoi tenerle per dopo, usa «Metti da parte» (stash)."}), snapL];
  const v = await dialog("Annulla modifiche", kids, [{label: "Lascia com'è", value: null}, {label: "Annulla le modifiche", cls: "danger", value: true}]);
  if (!v) return;
  if (snap.checked && !(await cfSafety("annulla-modifiche"))) return;
  try {
    toast(await call("git_discard", {dir, paths: paths.join("\n"), confirm: "1"}));
    for (const t of open) await reloadTab(t, true);
  } catch (e) { showMsg(e.message); }
  formGit(f);
}

/* ---------- stash: metti da parte / riprendi ---------- */
async function cfStashPush(dir, f) {
  const a = await gitAuthor(); if (!a) return;
  if (isAnyDirty() && !(await confirmBox("Metti da parte", "Ci sono file non salvati nell'editor: le modifiche non salvate non vengono messe da parte. Salvale prima se vuoi includerle.\n\nContinuare?", "Continua"))) return;
  const m = await askText("Metti da parte le modifiche", "Una descrizione per ritrovarle (facoltativa)", "");
  if (m === null) return;
  try { toast(await call("git_stash_push", {dir, message: m, author: a.name, email: a.email})); await reloadClean(); } catch (e) { showMsg(e.message); }
  formGit(f);
}
async function cfStashDialog(dir, f, st) {
  let l; try { l = await callJ("git_stash_list", {dir}); } catch (e) { showMsg(e.message); return; }
  const box = el("div", {className: "plist"});
  if (!l.length) box.appendChild(el("div", {className: "note", textContent: "Nessuna modifica messa da parte."}));
  const act = (s, op) => async () => {
    if (op === "drop" && !(await confirmBox("Elimina", "Le modifiche messe da parte «" + s.desc + "» andranno perse.", "Elimina", true))) return;
    if (op !== "drop" && isAnyDirty() && !(await confirmBox("Riprendi", "Ci sono file non salvati nell'editor: salvali prima, riprendere le modifiche cambia i file su disco.\n\nContinuare?", "Continua"))) return;
    try {
      const r = op === "drop" ? await call("git_stash_drop", {dir, index: String(s.index), confirm: "1"}) : await call("git_stash_apply", {dir, index: String(s.index), drop: op === "pop" ? "1" : ""});
      toast(r); await reloadClean();
    } catch (e) { await showText("Modifiche messe da parte", e.message, false); }
    if (closeModal) closeModal(null); formGit(f);
  };
  l.forEach((s) => box.appendChild(el("div", {className: "row2"}, [
    el("span", {className: "path", textContent: fmtTime(s.time * 1000) + "  ·  " + s.desc}),
    el("button", {className: "btn sm primary", textContent: "Riprendi", title: "Rimette le modifiche nei file e le toglie dall'elenco", onclick: act(s, "pop")}),
    el("button", {className: "btn sm", textContent: "Applica e tieni", title: "Rimette le modifiche nei file e le lascia anche nell'elenco", onclick: act(s, "apply")}),
    el("button", {className: "btn sm danger", textContent: "Elimina", onclick: act(s, "drop")})])));
  const v = await dialog("Modifiche messe da parte (stash)", [box, el("div", {className: "note", textContent: "Mettere da parte salva le modifiche (anche i file nuovi) e riporta i file all'ultimo commit: utile per cambiare ramo o fare un pull senza perdere il lavoro a metà."})],
    [{label: "Chiudi", value: null}].concat(st.entries.length ? [{label: "Metti da parte le modifiche attuali…", cls: "primary", value: "push"}] : []), {wide: true});
  if (v === "push") cfStashPush(dir, f);
}

/* ---------- versioni di un file: confronto tra due commit e ripristino nell'editor ---------- */
async function cfFileVersions() {
  const t = curTab(); if (!t || !t.path) { toast("Apri il file di cui vuoi vedere le versioni."); return; }
  let g; try { g = await callJ("git_filelog", {path: t.path}); } catch (e) { showMsg("«" + baseName(t.path) + "»: " + e.message); return; }
  if (!g.length) { toast("«" + baseName(t.path) + "» non ha ancora commit."); return; }
  const opt = (v) => [el("option", {value: "", textContent: "Editor adesso (anche non salvato)"})].concat(g.map((c) => el("option", {value: c.hash, textContent: c.hash.slice(0, 8) + " · " + fmtTime(c.ts * 1000) + " · " + c.subject.slice(0, 50)})));
  const a = el("select", {}, opt()), b = el("select", {}, opt());
  a.value = g[0].hash; b.value = "";
  const out = el("div", {});
  const text = async (h) => h ? (await callJ("git_show", {path: t.path, hash: h})).text : t.text;
  const show = async () => {
    out.textContent = "";
    try { const d = await call("diff_text", {a: await text(a.value), b: await text(b.value)}); out.appendChild(el("p", {className: "note", textContent: "«−» = prima versione, «+» = seconda."})); out.appendChild(diffNode(d)); } catch (e) { out.appendChild(el("div", {className: "note", textContent: e.message})); }
  };
  a.onchange = show; b.onchange = show; await show();
  const v = await dialog("Versioni di «" + baseName(t.path) + "»", [labelOf("Prima versione", a), labelOf("Seconda versione", b), out],
    [{label: "Chiudi", value: null}, {label: "Rimetti la prima versione nell'editor", cls: "primary", value: "r"}], {wide: true});
  if (v === "r") { if (!a.value) { toast("La prima versione è già quella dell'editor."); return; } try { await restoreVersion(t, await text(a.value)); } catch (e) { showMsg(e.message); } }
}

/* ---------- attività del progetto: commit, snapshot ed esecuzioni in ordine di tempo ---------- */
async function cfActivity(dir) {
  const ev = [];
  try { (await callJ("git_log", {dir, max: "100"})).forEach((c) => ev.push({ms: c.time * 1000, k: "Commit", t: c.hash.slice(0, 8) + "  " + c.subject + "  ·  " + c.author})); } catch (e) { /* nessun commit */ }
  try { (await callJ("snap_list", {dir: cwd})).forEach((s) => ev.push({ms: s.ms || 0, k: "Snapshot", t: (s.name || s.id) + (s.desc ? "  ·  " + s.desc : "")})); } catch (e) { /* nessuno snapshot */ }
  try { const root = GIT.state && GIT.state.root || cwd; (await callJ("run_history")).filter((r) => r.file && samePath(r.file.slice(0, root.length), root)).forEach((r) => ev.push({ms: r.ms, k: "Esecuzione", t: baseName(r.file) + " (" + r.lang + ") · " + ({ok: "completata", error: "errore", stopped: "interrotta", timeout: "tempo scaduto"}[r.outcome] || r.outcome)})); } catch (e) { /* nessuna esecuzione */ }
  ev.sort((x, y) => y.ms - x.ms);
  const kinds = ["Tutto", "Commit", "Snapshot", "Esecuzione"], filt = el("select", {}, kinds.map((k) => el("option", {value: k, textContent: k})));
  const box = el("div", {className: "plist"});
  const draw = () => {
    box.textContent = "";
    const l = ev.filter((e) => filt.value === "Tutto" || e.k === filt.value).slice(0, 300);
    if (!l.length) box.appendChild(el("div", {className: "note", textContent: "Niente da mostrare."}));
    l.forEach((e) => box.appendChild(el("div", {}, [el("span", {textContent: (e.ms ? fmtTime(e.ms) : "—") + "  ·  " + e.k + "  ·  " + e.t})])));
  };
  filt.onchange = draw; draw();
  await dialog("Attività del progetto", [labelOf("Mostra", filt), box, el("div", {className: "note", textContent: "Commit di Git, snapshot del progetto ed esecuzioni (cronologia di Esegui) dei file di questo progetto. Solo lettura."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
