
/* ===================== LoneCode: terminale, Esegui, debugger, schede in basso ===================== */
const PR = {list: [], sel: 0, timer: 0, okRun: new Set()};
const MAXOUT = 400000;

function showTerm(on) { $("term").hidden = !on; $("app").style.gridTemplateRows = "48px 1fr " + (on ? "270px" : "270px") + " 26px"; }
function procOf(id) { return PR.list.find((p) => p.id === id); }
function addProc(info, o) {
  const p = {id: info.id, label: info.label, kind: info.kind, from: 0, chunks: [], size: 0, running: true, exit: null, note: "", loc: "", hidden: !!(o && o.hidden)};
  PR.list.push(p);
  if (p.hidden) { startPolling(); return p; }
  PR.sel = p.id; renderPTabs(); renderOut(); showTerm(true);
  startPolling(); $("tinp").focus();
  return p;
}
function sys(p, text) { p.chunks.push([2, text]); p.size += text.length; if (p.id === PR.sel) appendChunk([2, text]); }
function renderPTabs() {
  const bar = $("tbar"); bar.textContent = "";
  PR.list.filter((p) => !p.hidden).forEach((p) => {
    const d = el("div", {className: "st" + (p.id === PR.sel ? " on" : ""), title: p.label});
    d.appendChild(el("span", {className: "ind" + (p.running ? " run" : (p.exit ? " bad" : ""))}));
    d.appendChild(el("span", {textContent: p.label.length > 30 ? p.label.slice(0, 29) + "…" : p.label}));
    const x = el("span", {className: "x", textContent: "×", title: "Chiudi (ferma il programma se è in esecuzione)"});
    x.onclick = (e) => { e.stopPropagation(); closeProc(p); };
    d.appendChild(x); d.onclick = () => { PR.sel = p.id; renderPTabs(); renderOut(); }; bar.appendChild(d);
  });
  bar.appendChild(el("span", {className: "sp"}));
  const act = el("div", {className: "act"});
  const sel = procOf(PR.sel);
  if (sel) act.appendChild(el("span", {className: "pstate" + (sel.running ? " run" : sel.exit === 0 ? " ok" : " bad"), textContent: procState(sel), title: "Stato del processo selezionato"}));
  if (sel && sel.kind === "run" && sel.file && !sel.running) act.appendChild(el("button", {className: "btn sm", textContent: "↻ Riesegui", title: "Esegui di nuovo lo stesso file", onclick: () => runPath(sel.file)}));
  act.appendChild(el("button", {className: "btn sm", textContent: "Cronologia", title: "Cronologia delle esecuzioni", onclick: runHistoryDialog}));
  act.appendChild(el("button", {className: "btn sm danger", textContent: "■ Stop", disabled: !(sel && sel.running), title: "Ferma il programma (e tutti i suoi processi figli)", onclick: () => stopProc(sel)}));
  act.appendChild(el("button", {className: "btn sm", textContent: "Fine input (Ctrl+D)", disabled: !(sel && sel.running), title: "Chiude lo standard input: il programma riceve «fine file»", onclick: () => { api("proc_eof", {id: sel.id}); }}));
  act.appendChild(el("button", {className: "btn sm", textContent: "Pulisci output", onclick: () => { if (sel) { sel.chunks = []; sel.size = 0; renderOut(); } }}));
  act.appendChild(el("button", {className: "btn sm", textContent: "+ Terminale", onclick: newTerminal}));
  act.appendChild(el("button", {className: "btn sm", textContent: "Nascondi", onclick: () => showTerm(false)}));
  bar.appendChild(act);
  const run = PR.list.filter((p) => p.running && !p.hidden).length;
  $("proc").textContent = run ? "▶ " + run + " in esecuzione" : "";
  $("tin").style.display = sel && sel.running ? "flex" : "none";
}
/* output nel terminale: a blocchi (un solo ricalcolo della pagina per volta) e con un tetto ai nodi,
   così anche un programma che stampa centinaia di migliaia di righe non blocca LoneCode */
const TERM_MAX_NODES = 40000;
const LOC_RE = /((?:[A-Za-z]:)?[\w.\\/~-]*[\w-]\.[A-Za-z]{1,6}):(\d+)(?::(\d+))?/g;
function chunkNodes(c, o) {
  const cls = c[0] === 1 ? "err" : c[0] === 2 ? "sys" : "";
  LOC_RE.lastIndex = 0;
  if (cls === "sys" || !LOC_RE.test(c[1])) { o.appendChild(el("span", {className: cls, textContent: c[1]})); return; }
  c[1].split(/(\n)/).forEach((line) => {
    if (line === "\n") { o.appendChild(document.createTextNode("\n")); return; }
    if (!line) return;
    const re = new RegExp(LOC_RE.source, "g");
    let last = 0, m;
    while ((m = re.exec(line))) {
      if (m.index > last) o.appendChild(el("span", {className: cls, textContent: line.slice(last, m.index)}));
      const f = m[1], ln = parseInt(m[2], 10);
      o.appendChild(el("span", {className: "loc", textContent: m[0], title: "Apri il file a questa riga", style: "cursor:pointer;text-decoration:underline", onclick: () => openLoc(f, ln)}));
      last = m.index + m[0].length;
    }
    o.appendChild(el("span", {className: cls, textContent: line.slice(last)}));
  });
}
function appendChunks(list) {
  if (!list.length) return;
  const o = $("tout"), stick = o.scrollTop + o.clientHeight >= o.scrollHeight - 30, f = document.createDocumentFragment();
  // un blocco enorme: si mostra solo la parte finale (come fa la memoria del terminale)
  let total = 0, from = list.length; while (from > 0 && total < MAXOUT) total += list[--from][1].length;
  if (from > 0) { o.textContent = ""; f.appendChild(el("span", {className: "sys", textContent: "[… output molto lungo: sono mostrate le ultime righe …]\n"})); list = list.slice(from); }
  list.forEach((c) => chunkNodes(c, f));
  o.appendChild(f);
  if (o.childNodes.length > TERM_MAX_NODES) {
    const r = document.createRange(); r.setStart(o, 0); r.setEnd(o, o.childNodes.length - Math.floor(TERM_MAX_NODES * 0.7)); r.deleteContents();
    o.insertBefore(el("span", {className: "sys", textContent: "[… le righe più vecchie non sono più mostrate qui: il programma continua normalmente …]\n"}), o.firstChild);
  }
  if (stick) o.scrollTop = o.scrollHeight;
}
function appendChunk(c) { appendChunks([c]); }
async function openLoc(f, ln) {
  const cands = /^([A-Za-z]:)?[\\/]/.test(f) ? [f] : [join(cwd, f), join(dirOf((curTab() || {}).path || cwd), f)];
  for (const c of cands) {
    const st = await callJ("stat_many", {paths: c}).catch(() => [null]);
    if (st[0]) { openFile(c, ln); return; }
  }
  toast("Non trovo il file «" + f + "».");
}
function renderOut() {
  const o = $("tout"); o.textContent = "";
  const p = procOf(PR.sel);
  if (!p) { o.appendChild(el("span", {className: "sys", textContent: "Nessun processo. Premi «Esegui» (F5) oppure «+ Terminale».\n"})); renderPTabs(); return; }
  appendChunks(p.chunks); o.scrollTop = o.scrollHeight;
  $("tin").style.display = p.running ? "flex" : "none";
}
function startPolling() { if (!PR.timer) PR.timer = setInterval(pollAll, 120); }
async function pollAll() {
  // il controllo si ferma solo quando nessun processo è più in esecuzione
  // (prima si fermava anche quando l'unico processo stava ancora ricevendo una risposta lunga)
  if (!PR.list.some((p) => p.running)) { clearInterval(PR.timer); PR.timer = 0; return; }
  const live = PR.list.filter((p) => p.running && !p.busy);
  if (!live.length) return;
  for (const p of live) {
    p.busy = true;
    try {
      const r = await callJ("proc_poll", {id: p.id, from: p.from});
      p.from = r.next;
      // i pezzi consecutivi dello stesso tipo diventano uno solo (un programma può mandare una riga per pezzo)
      const got = [];
      for (const c of r.chunks) { const l = got[got.length - 1]; if (l && l[0] === c[0] && l[1].length < 16384) l[1] += c[1]; else got.push([c[0], c[1]]); }
      got.forEach((c) => { p.chunks.push(c); p.size += c[1].length; if (p.kind === "debug") dbgParse(p, c[1]); });
      if (p.id === PR.sel) appendChunks(got);
      // tetto alla memoria: si tolgono i pezzi più vecchi tutti insieme (non uno alla volta)
      const lim = p.hidden ? MAXOUT * 2 : MAXOUT;
      if (p.size > lim) { let k = 0, cut = 0; while (p.size - cut > lim && k < p.chunks.length - 1) cut += p.chunks[k++][1].length; p.chunks.splice(0, k); p.size -= cut; }
      if (r.truncated) sys(p, "\n[Output molto lungo: la parte iniziale è stata scartata]\n");
      if (!r.running) {
        p.running = false; p.exit = r.exit; p.stopped = r.stopped; p.timedOut = r.timed_out;
        sys(p, "\n" + (r.timed_out ? "[Fermato: superato il tempo massimo]" : r.stopped ? "[Fermato da te]" : "[Terminato con codice " + (r.exit == null ? "?" : r.exit) + " in " + (r.ms / 1000).toFixed(1) + " s]") + "\n");
        renderPTabs(); if (p.kind === "debug" && p.id === DBG.id) dbgEnd();
        if (p.kind === "run" && p.file && !r.stopped && !r.timed_out) probFromRun(p.file, p.chunks.filter((c) => c[0] === 1).map((c) => c[1]).join(""), r.exit === 0);
        if (p.onDone) { try { p.onDone(r); } catch (e) { /* callback */ } }
        setMsg(r.exit === 0 ? "Esecuzione finita senza errori." : r.stopped ? "Programma fermato." : "Il programma è finito con un errore: guarda il terminale.");
      }
    } catch (e) { p.running = false; sys(p, "\n[Connessione persa con il processo: " + e.message + "]\n"); renderPTabs(); }
    p.busy = false;
  }
}
async function stopProc(p) { if (!p) return; try { await call("proc_stop", {id: p.id}); } catch (e) { toast(e.message); } }
async function closeProc(p) {
  if (p.running && !(await confirmBox("Chiudere?", "«" + p.label + "» è ancora in esecuzione: la scheda chiusa lo ferma.", "Ferma e chiudi", true))) return;
  try { await call("proc_close", {id: p.id}); } catch (e) { /* già chiuso */ }
  PR.list = PR.list.filter((x) => x !== p);
  if (PR.sel === p.id) PR.sel = PR.list.length ? PR.list[PR.list.length - 1].id : 0;
  if (!PR.list.length) showTerm(false);
  renderPTabs(); renderOut();
}
async function sendInput() {
  const p = procOf(PR.sel), i = $("tinp"); if (!p || !p.running) return;
  const text = i.value; i.value = "";
  if (p.id === DBG.id) { p.chunks.push([3, text + "\n"]); appendLocal(text + "\n"); dbgSend(text, (seg) => { if (/^> .+\(\d+\)/m.test(seg)) dbgStopped(seg); }); return; }
  sys(p, ""); p.chunks.push([3, text + "\n"]); appendLocal(text + "\n");
  try { await call("proc_input", {id: p.id, text: text + "\n"}); } catch (e) { sys(p, "[Non riesco a inviare: " + e.message + "]\n"); }
}
function appendLocal(t) { const o = $("tout"); o.appendChild(el("span", {textContent: t, style: "color:var(--silver)"})); o.scrollTop = o.scrollHeight; }
async function newTerminal() {
  const dir = cwd || (curTab() ? dirOf(curTab().path) : "");
  if (!dir) { toast("Imposta prima una cartella di lavoro."); return; }
  const ok = await confirmBox("Aprire un terminale?", "Il terminale esegue i comandi che scrivi con i tuoi permessi, come una finestra di terminale normale (non è isolato).\n\nCartella: " + dir + "\n\nNon è un terminale completo: programmi che ridisegnano lo schermo (vim, top…) non funzionano.", "Apri terminale");
  if (!ok) return;
  try { addProc(await callJ("term_start", {cwd: dir, confirm: "1"})); } catch (e) { showMsg(e.message); }
}

/* ---------- Esegui (solo nella barra in alto) ---------- */
// Configurazioni di esecuzione per progetto (.lonecode/project.json → runConfigs[file relativo]).
const relOf = (p) => (cwd && p.startsWith(cwd) ? p.slice(cwd.length).replace(/^[\\/]/, "").replace(/\\/g, "/") : p);
async function runCfgAll() { if (!cwd) return {}; try { const p = (await callJ("proj_get", {dir: cwd, name: "project"})) || {}; return p.runConfigs || {}; } catch (e) { return {}; } }
async function runCfgGet(path) { return (await runCfgAll())[relOf(path)] || null; }
async function runCfgSet(path, cfg) {
  if (!cwd) { toast("Imposta una cartella di lavoro per salvare la configurazione nel progetto."); return false; }
  try {
    const cur = (await callJ("proj_get", {dir: cwd, name: "project"})) || {};
    cur.runConfigs = cur.runConfigs || {};
    if (cfg) cur.runConfigs[relOf(path)] = cfg; else delete cur.runConfigs[relOf(path)];
    await call("proj_set", {dir: cwd, name: "project", data: JSON.stringify(cur)}); return true;
  } catch (e) { showMsg(e.message); return false; }
}
async function runConfigDialog() {
  const t = curTab(); if (!t) { toast("Apri il file da configurare."); return; }
  const c = (await runCfgGet(t.path)) || {args: "", cwd: "", env: ""};
  const args = txt("es. input.txt --verbose", c.args), dir = txt("(cartella del file)", c.cwd);
  const env = el("textarea", {spellcheck: false, placeholder: "NOME=valore (uno per riga)", value: c.env || "", style: "min-height:70px"});
  const v = await dialog("Configurazione di esecuzione — " + baseName(t.path), [
    labelOf("Argomenti del programma", args), labelOf("Cartella di lavoro", dir), labelOf("Variabili d'ambiente aggiuntive", env),
    el("div", {className: "note", textContent: "Gli argomenti vengono passati così come sono, senza shell: ; | & > non avviano altri comandi. PATH e le variabili di sistema non si possono cambiare. La configurazione resta salvata nel progetto (.lonecode/project.json) per questo file. Non scrivere password qui: il file è leggibile da chiunque abbia il progetto."})
  ], [{label: "Annulla", value: null}, {label: "Rimuovi", value: "del"}, {label: "Salva", cls: "primary", value: "save"}], {wide: true});
  if (v === "del") { if (await runCfgSet(t.path, null)) toast("Configurazione rimossa: si esegue con i valori predefiniti."); }
  else if (v === "save") { if (await runCfgSet(t.path, {args: args.value.trim(), cwd: dir.value.trim(), env: env.value})) toast("Configurazione salvata."); }
}
/* variabili d'ambiente che fanno eseguire altro codice (librerie precaricate, script d'avvio, opzioni) */
function runEnvRisky(env) {
  const RISKY = /^(LD_PRELOAD|LD_LIBRARY_PATH|LD_AUDIT|DYLD_[A-Z_]+|PYTHONSTARTUP|PYTHONPATH|PYTHONHOME|NODE_OPTIONS|NODE_PATH|PERL5OPT|PERL5LIB|RUBYOPT|RUBYLIB|JAVA_TOOL_OPTIONS|_JAVA_OPTIONS|JDK_JAVA_OPTIONS|CLASSPATH|PATH|PATHEXT|COMSPEC|BASH_ENV|ENV|PROMPT_COMMAND|GIT_[A-Z_]+|RUSTFLAGS|RUSTC_WRAPPER|CC|CXX)$/i;
  return env.split("\n").map((l) => l.split("=")[0].trim()).filter((k) => k && RISKY.test(k));
}
async function runCurrent() {
  const t = curTab(); if (!t) { toast("Apri o crea un file da eseguire."); return; }
  return runPath(t.path);
}
async function runPath(path) {
  const t = tabs.find((x) => x.path === path);
  if (t && isDirty(t)) {
    const v = await dialog("Salvare prima di eseguire?", [el("p", {textContent: "«" + baseName(path) + "» ha modifiche non salvate. Esegui esegue il file salvato sul disco."})], [{label: "Annulla", value: null}, {label: "Salva ed esegui", cls: "primary", value: true}]);
    if (!v || !(await saveTab(t))) return;
  }
  const same = PR.list.find((p) => p.kind === "run" && p.running && p.file === path);
  if (same) {
    const v = await dialog("Già in esecuzione", [el("p", {textContent: "«" + baseName(path) + "» è già in esecuzione."})], [{label: "Annulla", value: null}, {label: "Avvia un'altra istanza", value: "more"}, {label: "Ferma e riavvia", cls: "primary", value: "restart"}]);
    if (!v) return;
    if (v === "restart") { await stopProc(same); }
  }
  // la configurazione di esecuzione sta nel progetto (.lonecode/project.json): può arrivare da una repository
  // clonata, quindi si mostra sempre e le variabili che fanno caricare altro codice vengono segnalate
  const cfg0 = (await runCfgGet(path)) || {}, cfgKey = path + "\n" + JSON.stringify(cfg0);
  const cfgBox = [];
  if (cfg0.args || cfg0.cwd || cfg0.env) {
    cfgBox.push(el("div", {className: "grp", textContent: "Configurazione di esecuzione salvata nel progetto"}));
    if (cfg0.args) cfgBox.push(el("div", {className: "pv", textContent: "Argomenti: " + cfg0.args}));
    if (cfg0.cwd) cfgBox.push(el("div", {className: "pv", textContent: "Cartella di lavoro: " + cfg0.cwd}));
    if (cfg0.env) cfgBox.push(el("pre", {textContent: "Variabili d'ambiente:\n" + cfg0.env, style: "white-space:pre-wrap;margin:2px 0"}));
    const risky = runEnvRisky(cfg0.env || "");
    if (risky.length) cfgBox.push(el("div", {style: "color:var(--err2)", textContent: "⚠ " + risky.join(", ") + ": queste variabili fanno caricare altro codice prima del programma. Se il progetto non l'hai preparato tu, annulla e controlla «Esegui: configurazione…»."}));
  }
  if (!PR.okRun.has(cfgKey)) {
    const [rem, remL] = chk("Non chiedermelo più per questo file (finché non chiudi LoneCode)");
    const v = await dialog("Eseguire il file?", [el("p", {textContent: "«" + baseName(path) + "» sta per essere eseguito con i tuoi permessi, come se lo lanciassi tu da un terminale. Non è isolato."}), ...cfgBox, el("p", {className: "note", textContent: "Se serve un compilatore o un interprete che non hai, LoneCode non lo installa da solo: te lo segnala (vedi Catalogo)."}), remL], [{label: "Annulla", value: null}, {label: "Esegui", cls: "primary", value: true}]);
    if (!v) return;
    if (rem.checked) PR.okRun.add(cfgKey);
  }
  const cfg = (await runCfgGet(path)) || {};
  PR.lastRun = path;
  setMsg("Avvio di " + baseName(path) + " (compilazione se serve)…");
  try {
    const info = await callJ("run_start", {path, confirm: "1", secs: String(SET().runSecs || 0), args: cfg.args || "", cwd: cfg.cwd || "", env: cfg.env || ""});
    const p = addProc(info); p.file = path; renderPTabs();
    setMsg("In esecuzione: " + baseName(path) + (cfg.args ? " " + cfg.args : "") + ".");
  } catch (e) {
    showTerm(true);
    const fake = {id: -Date.now(), label: "Errore " + baseName(path), kind: "run", file: path, from: 0, chunks: [[1, e.message + "\n"]], size: 0, running: false, exit: 1, failedStart: true};
    PR.list.push(fake); PR.sel = fake.id; renderPTabs(); renderOut(); setMsg("Non riesco a eseguire il file: " + e.message.split("\n")[0]);
    if (/compilazione non riuscita/.test(e.message)) probFromRun(path, e.message, false);
  }
}
function procState(p) {
  if (!p) return "";
  if (p.running) return "In esecuzione";
  if (p.failedStart) return "Errore all'avvio";
  if (p.timedOut) return "Interrotto (tempo massimo)";
  if (p.stopped) return "Interrotto";
  if (p.exit === 0) return "Completato";
  return p.exit == null ? "Terminato" : "Errore (codice " + p.exit + ")";
}
async function runHistoryDialog() {
  let h = []; try { h = await callJ("run_history"); } catch (e) { showMsg(e.message); return; }
  const lab = {ok: "completato", error: "errore", stopped: "interrotto", timeout: "tempo scaduto"};
  const box = el("div", {className: "plist"});
  if (!h.length) box.appendChild(el("div", {textContent: "Nessuna esecuzione registrata."}));
  h.slice(0, 200).forEach((r) => {
    const row = el("div", {title: r.err || ""}, [el("span", {textContent: fmtTime(r.ms) + " · " + baseName(r.file) + " (" + r.lang + ")"}), el("small", {textContent: lab[r.outcome] + (r.exit != null ? " · codice " + r.exit : "") + " · " + (r.dur / 1000).toFixed(1) + " s" + (r.err ? " · " + r.err : "")})]);
    row.onclick = () => { closeModal && closeModal(null); openFile(r.file); };
    box.appendChild(row);
  });
  const v = await dialog("Cronologia delle esecuzioni", [box, el("div", {className: "note", textContent: "Salvata solo su questo PC (massimo 300 voci). Le variabili d'ambiente non vengono registrate e i segreti nei messaggi sono oscurati. Clic su una voce per aprire il file."})],
    [{label: "Cancella cronologia", cls: "danger", value: "clear"}, {label: "Chiudi", cls: "primary", value: null}], {wide: true});
  if (v === "clear" && await confirmBox("Cancellare la cronologia?", "Tutte le voci della cronologia delle esecuzioni verranno eliminate.", "Cancella", true)) {
    try { await call("run_history_clear", {confirm: "1"}); toast("Cronologia cancellata."); } catch (e) { showMsg(e.message); }
  }
}

/* ---------- debugger Python (pdb reale) ---------- */
const DBG = {id: 0, path: "", line: 0};
function dbgMark(g, t) {
  if (DBG.id && DBG.path === t.path && DBG.line) g.appendChild(el("div", {className: "arrow", textContent: "▶", style: "top:" + (E.padT + Math.max(0, lineToRow(t, DBG.line)) * E.lh) + "px"}));
  const d = $("dbgline");
  if (DBG.id && DBG.path === t.path && DBG.line && t === curTab()) {
    d.style.display = "block"; d.style.height = E.lh + "px"; d.style.top = (E.padT + Math.max(0, lineToRow(t, DBG.line)) * E.lh - t.ta.scrollTop) + "px";
    const iv = dbgInline(t); d.textContent = ""; if (iv) d.appendChild(el("span", {className: "inl", style: "line-height:" + E.lh + "px", textContent: iv}));
  } else d.style.display = "none";
}
function dbgParse(p, text) { if (p.id !== DBG.id || DBG.kind === "node") return; if (!DQ.q.length) dbgReset(); dbgFeed(text); }
function dbgEnd() { DBG.id = 0; DBG.line = 0; gutN = -1; schedulePaint(); renderRight(); }
async function debugStart() {
  const t = curTab(); if (!t) { toast("Apri un file Python (.py)."); return; }
  const kind = t.ext === "py" ? "pdb" : (["c", "cpp", "cc", "cxx", "rs"].includes(t.ext) ? "gdb" : (["js", "mjs", "cjs"].includes(t.ext) ? "node" : ""));
  if (!kind) { showMsg("Il debugger integrato funziona con Python (pdb), JavaScript (Node.js) e con C, C++ e Rust (gdb).\nPer gli altri linguaggi non c'è ancora un debugger integrato."); return; }
  if (isDirty(t) && !(await saveTab(t))) return;
  const kids = [el("p", {textContent: "Il programma verrà eseguito con i tuoi permessi sotto " + (kind === "gdb" ? "gdb (compilato prima con le informazioni di debug)" : kind === "node" ? "il debugger di Node.js (l'ispettore ascolta solo su questo computer, 127.0.0.1)" : "pdb (il debugger standard di Python)") + ". Si ferma ai breakpoint che hai messo cliccando sui numeri di riga (quelli vuoti hanno una condizione)."})];
  const exKind = t.ext === "rs" ? "va in panic" : (["cpp", "cc", "cxx"].includes(t.ext) ? "lancia un'eccezione (throw)" : kind === "node" ? "lancia un'eccezione non gestita" : "");
  const [exc, excL] = chk("Fermati quando il programma " + exKind); exc.checked = DBG.exc !== false;
  if (exKind) kids.push(excL);
  kids.push(el("div", {className: "note", textContent: kind === "pdb" ? "Se il programma si ferma per un'eccezione non gestita, pdb resta fermo sulla riga dell'errore (post-mortem): vedi variabili e call stack." : (exKind ? "" : "In C un crash (per esempio un accesso alla memoria sbagliato) ferma comunque il programma sulla riga dell'errore.")}));
  if (!(await dialog("Avviare il debugger?", kids, [{label: "Annulla", value: false}, {label: "Avvia", cls: "primary", value: true}]))) return;
  if (exKind) DBG.exc = exc.checked;
  try {
    const info = await callJ("debug_start", {path: t.path, confirm: "1", exceptions: exKind && exc.checked ? "1" : "", bpx: JSON.stringify([...t.bps].sort((a, b) => a - b).map((l) => Object.assign({line: l}, t.bpc[l] || {})))});
    DBG.id = info.id; DBG.kind = kind; DBG.path = t.path; DBG.start = t.path; DBG.line = 0; dbgReset(); DQ.q = [{cb: (seg) => dbgStopped(seg)}]; addProc(info); renderRight();
    if (kind === "node") ndbgLoop(info.id);
  } catch (e) { showMsg(e.message); }
}
function dbgCmd(c) { dbgStep(c); }
function toggleBp(line) {
  const t = curTab(); if (!t) return;
  if (t.bps.has(line)) { t.bps.delete(line); delete t.bpc[line]; } else t.bps.add(line);
  gutN = -1; schedulePaint(); renderRight(); projectBpsSave();
  if (DBG.id && DBG.path === t.path) { if (DBG.kind === "node") api("ndbg_break", {id: DBG.id, path: t.path, line, remove: t.bps.has(line) ? "" : "1", bpx: JSON.stringify([Object.assign({line}, t.bpc[line] || {})])}); else if (t.bps.has(line)) dbgBreakLive(t, line); else dbgSend("clear " + t.path + ":" + line, null); }
}
function bpDesc(c) { return c ? (c.cond ? " · se " + c.cond : "") + (c.hits > 1 ? " · alla " + c.hits + "ª volta" : "") : ""; }
/* aggiunge (o rimette) un breakpoint mentre il debugger è attivo, con condizione e conteggio */
function dbgBreakLive(t, line) {
  const c = t.bpc[line] || {}, g = DBG.kind === "gdb";
  dbgSend("break " + t.path + ":" + line + (c.cond ? (g ? " if " : ", ") + c.cond : ""), (seg) => {
    const m = /Breakpoint (\d+)/.exec(seg);
    if (m && c.hits > 1) dbgSend("ignore " + m[1] + " " + (c.hits - 1), null);
  });
}
/* condizione e «fermati alla N-esima volta» di un breakpoint */
async function bpCondition(line) {
  const t = curTab(); if (!t || !t.ta) return;
  if (line == null) line = lineOf(t.ta.value, t.ta.selectionStart);
  const c = t.bpc[line] || {};
  const cond = txt(t.ext === "py" ? "es. i == 3 and nome != ''" : "es. i == 3 && x > 0", c.cond || "");
  const hits = el("input", {type: "number", min: "1", max: "1000000", value: String(c.hits || 1)});
  const v = await dialog("Breakpoint alla riga " + line, [labelOf("Fermati solo se questa condizione è vera (vuota = sempre)", cond), labelOf("Fermati alla volta numero (1 = la prima)", hits),
    el("div", {className: "note", textContent: "La condizione è un'espressione del linguaggio del file, calcolata dal debugger ogni volta che il programma passa da questa riga. Il numero conta solo i passaggi in cui la condizione è vera."})],
    [{label: "Annulla", value: null}].concat(t.bps.has(line) ? [{label: "Togli il breakpoint", cls: "danger", value: "del"}] : []).concat([{label: "Salva", cls: "primary", value: "ok"}]));
  if (!v) return;
  if (v === "del") { if (t.bps.has(line)) toggleBp(line); return; }
  const cv = cond.value.trim(), h = Math.max(1, Math.min(1000000, parseInt(hits.value, 10) || 1));
  if (/[\r\n]|;;/.test(cv)) { showMsg("La condizione deve stare su una riga e non può contenere «;;»."); return; }
  if (cv || h > 1) t.bpc[line] = {cond: cv, hits: h}; else delete t.bpc[line];
  const live = DBG.id && DBG.path === t.path;
  if (live && DBG.kind === "node") { t.bps.add(line); api("ndbg_break", {id: DBG.id, path: t.path, line, bpx: JSON.stringify([Object.assign({line}, t.bpc[line] || {})])}); }
  else {
    if (live && t.bps.has(line)) dbgSend("clear " + t.path + ":" + line, null);
    t.bps.add(line);
    if (live) dbgBreakLive(t, line);
  }
  gutN = -1; schedulePaint(); renderRight(); projectBpsSave();
}

/* ---------- schede in basso: Sicurezza, Cerca, Confronta, CodeFlow (ex Utili/Git: codice, versioni, repository), Snapshot, Catalogo ---------- */
const TOOLS = [
  {id: "scan", label: "Sicurezza"}, {id: "search", label: "Cerca"}, {id: "diff", label: "Confronta"},
  {id: "git", label: "CodeFlow"}, {id: "snap", label: "Snapshot"}, {id: "cat", label: "Catalogo"}
];
let tool = TOOLS[0];
function openTool(id) { const t = TOOLS.find((x) => x.id === id); if (!t) return; tool = t; buildTabs(); buildForm(); }
function buildTabs() {
  const bar = $("ttabs"); bar.textContent = "";
  TOOLS.filter((t) => typeof toolVisible !== "function" || toolVisible(t.id)).forEach((t) => bar.appendChild(el("div", {className: "tt" + (t === tool ? " on" : ""), textContent: t.label, onclick: () => { tool = t; buildTabs(); buildForm(); }})));
}
function buildForm() {
  const f = $("tform"); f.textContent = ""; $("out").classList.remove("secout");
  ({scan: formScan, search: formSearch, diff: formDiff, git: formGit, snap: formSnap, cat: formCat}[tool.id])(f);
}
function showOut(text, isErr) {
  const o = $("out"); o.textContent = ""; o.classList.remove("secout");
  text.split("\n").forEach((line, n, all) => {
    const s = document.createElement("span"), m = /^(.*):(\d+):(\d+)$/.exec(line);
    if (isErr) s.className = "err"; else if (m) { s.className = "hit"; s.onclick = () => openFile(m[1], parseInt(m[2], 10)); }
    s.textContent = line; o.appendChild(s);
    if (n < all.length - 1) o.appendChild(document.createTextNode("\n"));
  });
}
const labelOf = (txt, input) => el("label", {}, [txt, input]);
const txt = (ph, v) => el("input", {type: "text", spellcheck: false, placeholder: ph || "", value: v || ""});
const fileDefault = () => (curTab() ? curTab().path : "");
function needCwd() { if (!cwd) { showOut("Imposta prima una cartella di lavoro (campo in alto a sinistra, poi «Vai»).", true); return false; } return true; }

const SRCH = {q: "", inc: "", exc: "", ci: false, ww: false, re: false, running: false, at: 0, dirty: false};
function formSearch(f) {
  const q = txt("Testo da cercare", SRCH.q), d = txt("(cartella aperta)", cwd);
  const inc = txt("es. *.py, src/", SRCH.inc), exc = txt("es. tests/, *.min.js", SRCH.exc);
  const [ci, ciL] = chk("Ignora maiuscole"), [ww, wwL] = chk("Solo parola intera"), [re, reL] = chk("Espressione regolare");
  ci.checked = SRCH.ci; ww.checked = SRCH.ww; re.checked = SRCH.re;
  f.appendChild(labelOf("Cartella", d)); f.appendChild(labelOf("Testo da cercare", q));
  f.appendChild(el("div", {className: "row"}, [ciL, wwL, reL]));
  f.appendChild(el("details", {}, [el("summary", {textContent: "Filtri (file da includere/escludere)"}), labelOf("Includi solo", inc), labelOf("Escludi", exc),
    el("div", {className: "note", textContent: "Schemi separati da virgola: *.py (per nome), src/ (cartella), src/**/*.rs (percorso). Cartelle generate (target, node_modules, .git, __pycache__, .venv) sono sempre escluse."})]));
  const stop = el("button", {className: "btn", textContent: "Ferma", disabled: true, onclick: () => { call("search_cancel").catch(() => {}); }});
  const go = async () => {
    if (!q.value || SRCH.running) return; const dir = d.value.trim() || cwd; if (!dir) { showOut("Imposta una cartella.", true); return; }
    Object.assign(SRCH, {q: q.value, inc: inc.value, exc: exc.value, ci: ci.checked, ww: ww.checked, re: re.checked, running: true});
    showOut("Cerco…", false); stop.disabled = false;
    const dirs = dir === cwd && typeof WS !== "undefined" ? wsFolders() : [dir];
    const j = {total: 0, files: 0, shown: 0, scanned: 0, big: 0, binary: 0, unreadable: 0, legacy: 0, cancelled: false, results: []};
    try {
      for (const dd of dirs) {
        const prm = {dir: dd, q: q.value, ci: ci.checked ? "1" : "", ww: ww.checked ? "1" : "", re: re.checked ? "1" : "", inc: inc.value, exc: exc.value};
        let r = await api("search2", prm);
        if (!r.ok && isBig(r.error)) { if (!(await askBig(r.error))) { showOut("Ricerca annullata.", false); return; } showOut("Cerco…", false); r = await api("search2", Object.assign(prm, {confirm_big: "1"})); }
        if (!r.ok) { showOut(r.error, true); return; }
        const x = JSON.parse(r.text);
        ["total", "files", "shown", "scanned", "big", "binary", "unreadable", "legacy"].forEach((k) => { j[k] += x[k]; });
        j.results = j.results.concat(x.results); if (x.cancelled) { j.cancelled = true; break; }
      }
    } finally { SRCH.running = false; stop.disabled = true; }
    SRCH.at = Date.now(); SRCH.dirty = false; SRCH.last = {dir, j};
    renderSearch();
    setMsg(j.total + " risultati.");
  };
  q.onkeydown = (e) => { if (e.key === "Enter") go(); };
  if (SEARCH_PRESET) { q.value = SEARCH_PRESET.q; ww.checked = !!SEARCH_PRESET.ww; ci.checked = false; re.checked = false; SEARCH_PRESET = null; setTimeout(go, 0); }
  f.appendChild(el("div", {className: "row"}, [el("button", {className: "btn primary", textContent: "Cerca nei file", onclick: go}), stop, el("button", {className: "btn", textContent: "Sostituisci nei file trovati…", title: "Sostituisce il testo cercato in tutti i file trovati, con anteprima e conferma", onclick: () => replaceInFiles()})]));
  f.appendChild(el("div", {className: "note", textContent: "Clic su un risultato: apre il file a quella riga. Nel file aperto: Ctrl+F cerca, Ctrl+H sostituisce (annullabile con Ctrl+Z)."}));
  if (SRCH.last) renderSearch();
  setTimeout(() => q.focus(), 0);
}
function renderSearch() {
  const {dir, j} = SRCH.last, o = $("out"); o.textContent = ""; o.classList.remove("secout");
  const head = (j.total === 0 ? "Nessun risultato trovato." : j.total + " risultati in " + j.files + " file") + (j.shown < j.total ? " (mostro i primi " + j.shown + ")" : "") + (j.cancelled ? " — RICERCA FERMATA: risultati parziali" : "");
  o.appendChild(el("div", {className: "grp", textContent: head}));
  const skipped = [];
  if (j.big) skipped.push(j.big + " troppo grandi (>4 MB)"); if (j.binary) skipped.push(j.binary + " binari"); if (j.unreadable) skipped.push(j.unreadable + " non leggibili");
  o.appendChild(el("div", {className: "pv", textContent: j.scanned + " file letti" + (skipped.length ? "; saltati: " + skipped.join(", ") : "") + (j.legacy ? "; " + j.legacy + " non UTF-8 letti come Windows-1252" : "") + "."}));
  if (SRCH.dirty) o.appendChild(el("div", {className: "err", textContent: "Hai salvato dei file dopo la ricerca: i risultati potrebbero non essere aggiornati. Premi «Cerca nei file» per aggiornarli."}));
  let lastF = "";
  j.results.forEach((h) => {
    if (h.path !== lastF) { lastF = h.path; o.appendChild(el("div", {className: "grp", textContent: h.path.startsWith(dir) ? h.path.slice(dir.length).replace(/^[\\/]/, "") : h.path})); }
    const chars = Array.from(h.preview), a = h.col - 1, b = a + (h.len || 0);
    const pv = el("span", {className: "path hit", title: "Apri a riga " + h.line, onclick: () => openSearchHit(h)}, [
      document.createTextNode(chars.slice(0, a).join("").trimStart()), el("mark", {textContent: chars.slice(a, b).join("")}), document.createTextNode(chars.slice(b).join(""))]);
    o.appendChild(el("div", {className: "row2"}, [el("span", {className: "pv", textContent: h.line + ":" + h.col}), pv]));
  });
}
async function openSearchHit(h) {
  const t = await openFile(h.path, h.line);
  if (!t || h.len == null) return;
  const line = (t.text || "").split("\n")[h.line - 1] || "";
  const want = Array.from(h.preview).slice(h.col - 1, h.col - 1 + h.len).join("");
  if (want && !line.includes(want)) toast("Questo risultato non è più valido: il file è cambiato. Ripeti la ricerca.");
}
/* ---------- Confronta: affiancato, con statistiche e navigazione tra le differenze ---------- */
const CMP = {mode: "files", view: "side"};
function diffView(j, labels) {
  const box = el("div", {className: "dview"});
  const head = j.identical ? "Nessuna differenza: i contenuti sono uguali riga per riga." : "+" + j.added + " aggiunte · −" + j.deleted + " rimosse · ~" + j.changed + " modificate · " + j.equal + " uguali · " + j.hunks + " blocchi di differenze";
  box.appendChild(el("div", {className: "grp", textContent: head}));
  const notes = [];
  if (j.eol[0] && j.eol[1] && j.eol[0] !== j.eol[1]) notes.push("Terminazioni di riga diverse (" + j.eol[0] + " / " + j.eol[1] + "): non contano come differenze.");
  if (j.enc[0] !== j.enc[1] && j.enc[0] !== "testo" && j.enc[1] !== "testo") notes.push("Codifiche diverse (" + j.enc[0] + " / " + j.enc[1] + "): il testo è stato decodificato prima del confronto.");
  if (j.cut) notes.push("File molto lunghi: mostrate le prime 20.000 righe.");
  notes.forEach((n) => box.appendChild(el("div", {className: "pv", textContent: n})));
  if (j.identical) return box;
  const hunks = []; const tbl = el("div", {className: "dtbl" + (CMP.view === "side" ? " side" : " uni")});
  let prevEq = true;
  const cell = (c, cls) => el("div", {className: "dc " + cls}, [el("span", {className: "ln", textContent: c ? c[0] : ""}), el("span", {className: "tx", textContent: c ? c[1] : ""})]);
  j.rows.forEach((r) => {
    let rowEl;
    if (CMP.view === "side") {
      rowEl = el("div", {className: "dr k-" + r.k}, [cell(r.l, r.k === "insert" ? "empty" : "left"), cell(r.r, r.k === "delete" ? "empty" : "right")]);
      tbl.appendChild(rowEl);
    } else {
      if (r.k === "equal") { rowEl = el("div", {className: "dr k-equal"}, [cell(r.l, "left")]); tbl.appendChild(rowEl); }
      else {
        rowEl = null;
        if (r.l) { const x = el("div", {className: "dr k-delete"}, [cell(r.l, "left")]); tbl.appendChild(x); rowEl = rowEl || x; }
        if (r.r) { const x = el("div", {className: "dr k-insert"}, [cell(r.r, "right")]); tbl.appendChild(x); rowEl = rowEl || x; }
      }
    }
    if (r.k !== "equal" && prevEq) hunks.push(rowEl);
    prevEq = r.k === "equal";
  });
  let cur = -1;
  const pos = el("span", {className: "pv", textContent: ""});
  const go = (d) => { if (!hunks.length) return; cur = (cur + d + hunks.length) % hunks.length; hunks.forEach((h) => h.classList.remove("cur")); hunks[cur].classList.add("cur"); hunks[cur].scrollIntoView({block: "center"}); pos.textContent = "Differenza " + (cur + 1) + " di " + hunks.length; };
  const bar = el("div", {className: "row2"}, [
    el("button", {className: "btn sm", textContent: "◀ Precedente", onclick: () => go(-1)}), el("button", {className: "btn sm", textContent: "Successiva ▶", onclick: () => go(1)}), pos,
    el("button", {className: "btn sm", textContent: CMP.view === "side" ? "Vista unificata" : "Vista affiancata", onclick: () => { CMP.view = CMP.view === "side" ? "uni" : "side"; box.replaceWith(diffView(j, labels)); }})]);
  box.appendChild(bar);
  if (labels && CMP.view === "side") box.appendChild(el("div", {className: "dr hdr"}, [el("div", {className: "dc", textContent: labels[0]}), el("div", {className: "dc", textContent: labels[1]})]));
  box.appendChild(tbl);
  return box;
}
async function runDiff(params, labels) {
  const o = $("out"); o.textContent = ""; o.classList.add("secout"); o.appendChild(el("div", {className: "pv", textContent: "Confronto…"}));
  try { const j = await callJ("diff2", params); o.textContent = ""; o.appendChild(diffView(j, labels)); setMsg(j.identical ? "Nessuna differenza." : (j.added + j.deleted + j.changed) + " righe diverse."); }
  catch (e) { showOut(e.message, true); }
}
function tabSelect(def) {
  const s = el("select");
  tabs.forEach((t, i) => s.appendChild(el("option", {value: String(i), textContent: baseName(t.path) + (isDirty(t) ? " ●" : ""), selected: t === def})));
  return s;
}
async function formDiff(f) {
  const modes = [["files", "Due file"], ["tabs", "Due schede aperte"], ["disk", "Scheda ↔ disco"], ["snap", "Snapshot ↔ file attuale"]];
  const seg = el("div", {className: "seg"});
  modes.forEach(([id, label]) => seg.appendChild(el("button", {className: "btn sm" + (CMP.mode === id ? " on" : ""), textContent: label, onclick: () => { CMP.mode = id; buildForm(); }})));
  f.appendChild(seg);
  if (CMP.mode === "files") {
    const a = txt("File vecchio (percorso)"), b = txt("File nuovo (percorso)", fileDefault());
    f.appendChild(labelOf("File vecchio (percorso)", a)); f.appendChild(labelOf("File nuovo (percorso, vuoto = file aperto)", b));
    f.appendChild(el("button", {className: "btn primary", textContent: "Confronta", onclick: () => { const bb = b.value.trim() || fileDefault(); if (!a.value.trim() || !bb) { toast("Servono due percorsi."); return; } runDiff({a: a.value.trim(), b: bb}, [baseName(a.value.trim()), baseName(bb)]); }}));
  } else if (CMP.mode === "tabs") {
    if (tabs.length < 2) { f.appendChild(el("div", {className: "note", textContent: "Apri almeno due file nell'editor."})); return; }
    const a = tabSelect(tabs[0]), b = tabSelect(curTab() !== tabs[0] ? curTab() : tabs[1]);
    f.appendChild(labelOf("Sinistra", a)); f.appendChild(labelOf("Destra", b));
    f.appendChild(el("button", {className: "btn primary", textContent: "Confronta le schede", onclick: () => { const ta = tabs[+a.value], tb = tabs[+b.value]; if (!ta || !tb) return; runDiff({at: tabText(ta), bt: tabText(tb)}, [baseName(ta.path), baseName(tb.path)]); }}));
    f.appendChild(el("div", {className: "note", textContent: "Usa il contenuto attuale delle schede, anche se non salvato."}));
  } else if (CMP.mode === "disk") {
    const t = curTab();
    if (!t) { f.appendChild(el("div", {className: "note", textContent: "Apri un file nell'editor."})); return; }
    f.appendChild(el("div", {textContent: baseName(t.path) + (isDirty(t) ? " (modifiche non salvate)" : " (salvato)")}));
    f.appendChild(el("button", {className: "btn primary", textContent: "Disco ↔ editor", onclick: () => runDiff({a: t.path, bt: tabText(t)}, ["Sul disco", "Nell'editor"])}));
  } else {
    if (!cwd) { f.appendChild(el("div", {className: "note", textContent: "Imposta una cartella di lavoro."})); return; }
    let list = []; try { list = (await callJ("snap_list", {dir: cwd})).filter((s) => s.valid); } catch (e) { /* nessuno */ }
    if (tool.id !== "diff" || CMP.mode !== "snap") return;
    if (!list.length) { f.appendChild(el("div", {className: "note", textContent: "Nessuno snapshot valido in questo progetto (scheda Snapshot)."})); return; }
    const s = el("select"); list.slice().reverse().forEach((x) => s.appendChild(el("option", {value: x.id, textContent: (x.name || x.id) + (x.ms ? " · " + fmtTime(x.ms) : "")})));
    const t = curTab(); const rel = txt("percorso relativo, es. src/main.py", t && cwd && t.path.startsWith(cwd) ? t.path.slice(cwd.length).replace(/^[\\/]/, "").replace(/\\/g, "/") : "");
    f.appendChild(labelOf("Snapshot", s)); f.appendChild(labelOf("File", rel));
    f.appendChild(el("button", {className: "btn primary", textContent: "Confronta con il file attuale", onclick: async () => {
      try { const old = await callJ("snap_file", {dir: cwd, id: s.value, rel: rel.value.trim()}); const p = join(cwd, rel.value.trim().replace(/\//g, sepOf(cwd))); const open = tabs.find((x) => x.path === p);
        runDiff(open ? {at: old.text, bt: tabText(open)} : {at: old.text, b: p}, ["Snapshot «" + s.value + "»", open ? "Editor" : "Disco"]); } catch (e) { showOut(e.message, true); }
    }}));
  }
  f.appendChild(el("div", {className: "note", textContent: "Il confronto non modifica nessun file. Righe: verde = aggiunte, rosso = rimosse, giallo = modificate."}));
}
function tabText(t) { return t.ta ? t.ta.value : t.text; }

/* ---------- CodeFlow (ex Utili): gestione del codice e delle versioni, con Git come motore ---------- */
const GIT = {state: null};
async function formGit(f) {
  if (typeof modeNow === "function" && modeNow() === "beginner") { utiliBeginner(f); return; }
  const dir = cwd; f.textContent = "";
  cfHeader(f); utiliRepoGroup(f);
  if (!dir) { f.appendChild(el("div", {className: "note", textContent: "Imposta una cartella di lavoro per usare CodeFlow."})); return; }
  let st;
  try { st = await callJ("git_state", {dir}); } catch (e) { showOut(e.message, true); f.appendChild(el("div", {className: "note", textContent: e.message})); return; }
  if (tool.id !== "git") return;
  GIT.state = st; f.textContent = ""; cfHeader(f); utiliRepoGroup(f);
  if (!st.git) { f.appendChild(el("div", {className: "note", textContent: "Git non è installato (o non è nel PATH): CodeFlow lo usa come motore. Installalo da CodeFlow → Installa compilatori (Git per Windows) o dal Catalogo."})); $("gitb").textContent = ""; return; }
  if (!st.repo) {
    f.appendChild(el("div", {className: "note", textContent: "Questa cartella non è ancora un repository: CodeFlow può crearne uno (Git)."}));
    f.appendChild(el("button", {className: "btn primary", textContent: "Inizializza repository", onclick: async () => { try { await call("git_init", {dir, confirm: "1"}); formGit(f); } catch (e) { showOut(e.message, true); } }}));
    $("gitb").textContent = ""; showOut("Nessun repository qui.", false); return;
  }
  $("gitb").textContent = "⎇ " + st.branch;
  const S = SET();
  const grp = (t) => f.appendChild(el("div", {className: "grp", textContent: t, style: "margin:8px 0 2px"}));
  /* --- stato del progetto --- */
  grp("Stato del progetto");
  f.appendChild(el("div", {className: "note", textContent: "Ramo «" + st.branch + "» · " + (st.entries.length ? st.entries.length + (st.entries.length === 1 ? " file cambiato" : " file cambiati") + " (elenco a destra)" : "nessuna modifica") + (st.upstream ? " · " + st.ahead + " commit da inviare, " + st.behind + " da ricevere" : "")}));
  const conflicts = st.entries.filter((e) => e.conflict);
  if (conflicts.length) f.appendChild(el("div", {className: "note", style: "color:var(--err2)", textContent: "⚠ Conflitti da risolvere in: " + conflicts.map((c) => c.path).join(", ") + ". A destra: «Tieni la mia», «Tieni la loro», oppure apri il file e scegli le parti tra <<<<<<< e >>>>>>>, poi mettilo in stage."}));
  f.appendChild(el("div", {className: "row2"}, [
    el("button", {className: "btn", textContent: "Attività…", title: "Commit, snapshot ed esecuzioni del progetto, in ordine di tempo", onclick: () => cfActivity(dir)}),
    el("button", {className: "btn", textContent: "Messe da parte…", title: "Stash: metti da parte le modifiche e riprendile dopo", onclick: () => cfStashDialog(dir, f, st)}),
    el("button", {className: "btn", textContent: "Snapshot…", title: "Copie complete del progetto (scheda Snapshot)", onclick: () => openTool("snap")})]));
  /* --- commit e cronologia --- */
  grp("Commit e cronologia");
  const msg = el("textarea", {placeholder: "Messaggio del commit", rows: 2});
  const nm = txt("Il tuo nome", S.gitName), em = txt("La tua email", S.gitEmail);
  f.appendChild(msg); f.appendChild(labelOf("Autore (resta salvato nelle impostazioni)", nm)); f.appendChild(em);
  f.appendChild(el("button", {className: "btn primary", textContent: "Commit di ciò che è in stage", onclick: async () => {
    if (!msg.value.trim() || !nm.value.trim() || !em.value.trim()) { showOut("Servono messaggio, nome ed email.", true); return; }
    setSetting("gitName", nm.value.trim()); setSetting("gitEmail", em.value.trim());
    try { showOut(await call("git_commit", {dir, message: msg.value.trim(), name: nm.value.trim(), email: em.value.trim()}), false); } catch (e) { showOut(e.message, true); }
    formGit(f);
  }}));
  f.appendChild(el("div", {className: "row2"}, [
    el("button", {className: "btn", textContent: "Cronologia dei commit…", onclick: () => gitHistory(dir)}),
    el("button", {className: "btn", textContent: "Versioni di un file…", title: "Confronta due versioni di un file o rimettine una vecchia nell'editor", onclick: () => cfFileVersions()})]));
  /* --- rami e merge --- */
  grp("Rami e merge");
  const sel = el("select", {}, (st.branches.length ? st.branches : [st.branch]).map((b) => el("option", {value: b, textContent: b}))); sel.value = st.branch;
  (st.remote_branches || []).map((r) => r.slice(r.indexOf("/") + 1)).filter((n, i, a) => a.indexOf(n) === i && !st.branches.includes(n)).forEach((n) => sel.appendChild(el("option", {value: n, textContent: "↓ " + n + " (dal server)"})));
  sel.value = st.branch;
  sel.onchange = async () => { if (isAnyDirty() && !(await confirmBox("Cambio ramo", "Ci sono file con modifiche non salvate nell'editor: salvale prima, altrimenti Git potrebbe rifiutare o ricaricare i file.\n\nContinuare comunque?", "Continua"))) { sel.value = st.branch; return; } try { showOut(await call("git_checkout", {dir, name: sel.value}), false); await reloadClean(); } catch (e) { showOut(e.message, true); } formGit(f); };
  f.appendChild(labelOf("Ramo attuale", sel));
  const others = st.branches.filter((b) => b !== st.branch);
  f.appendChild(el("div", {className: "row2"}, [
    el("button", {className: "btn", textContent: "Nuovo ramo…", onclick: async () => { const n = await askText("Nuovo ramo", "Nome del ramo", ""); if (!n) return; try { showOut(await call("git_branch_new", {dir, name: n}), false); } catch (e) { showOut(e.message, true); } formGit(f); }})]
    .concat(others.length ? [el("button", {className: "btn", textContent: "Elimina ramo…", title: "Elimina un ramo locale (mai quello attuale); i rami sul server non vengono toccati", onclick: () => gitBranchDelete(dir, others, () => formGit(f))})] : [])));
  gitMergeBlock(f, st, dir);
  /* --- sincronizzazione --- */
  grp("Sincronizzazione");
  gitExtras(f, st, dir);
  // elenco file a destra
  const o = $("out"); o.textContent = "";
  o.appendChild(el("div", {className: "grp", textContent: "Ramo " + st.branch + " — " + (st.entries.length ? st.entries.length + " file cambiati" : "tutto pulito")}));
  st.entries.forEach((e) => {
    const staged = e.i !== " " && e.i !== "?", dirty = e.w !== " ";
    const row = el("div", {className: "row2"});
    row.appendChild(el("span", {className: "pv", textContent: (e.i + e.w).replace(/ /g, "·"), style: "font-family:monospace;min-width:24px", title: cfStatusWord(e)}));
    row.appendChild(el("span", {className: "path", textContent: (e.conflict ? "⚠ " : "") + e.path, title: "Apri", onclick: () => openFile(join(st.root, e.path))}));
    row.appendChild(el("button", {className: "btn sm", textContent: "Diff", onclick: async () => { try { const d = await call("git_diff", {dir, path: e.path, staged: staged && !dirty ? "1" : ""}); await dialog("Diff: " + e.path, [diffNode(d)], [{label: "Chiudi", cls: "primary", value: true}], {wide: true}); } catch (er) { showMsg(er.message); } }}));
    if (dirty || e.i === "?") row.appendChild(el("button", {className: "btn sm", textContent: "+ Stage", onclick: async () => { try { await call("git_stage", {dir, paths: e.path}); } catch (er) { showMsg(er.message); } formGit(f); }}));
    if (e.conflict) gitConflictButtons(row, dir, e.path, st, f);
    if (staged) row.appendChild(el("button", {className: "btn sm", textContent: "− Unstage", onclick: async () => { try { await call("git_unstage", {dir, paths: e.path}); } catch (er) { showMsg(er.message); } formGit(f); }}));
    if (!e.conflict && e.i !== "?" && e.i !== "A") row.appendChild(el("button", {className: "btn sm danger", textContent: "Annulla modifiche", title: "Riporta il file com'era nell'ultimo commit", onclick: () => cfDiscard(dir, st, [e.path], f)}));
    o.appendChild(row);
  });
  if (st.entries.length) o.appendChild(el("div", {className: "row2"}, [el("button", {className: "btn sm", textContent: "Stage di tutto", onclick: async () => { try { await call("git_stage", {dir, paths: st.entries.filter((e) => !e.conflict).map((e) => e.path).join("\n")}); } catch (er) { showMsg(er.message); } formGit(f); }}), el("button", {className: "btn sm", textContent: "Metti da parte tutto…", title: "Stash: le modifiche vanno da parte e i file tornano come nell'ultimo commit", onclick: () => cfStashPush(dir, f)}), el("button", {className: "btn sm", textContent: "Aggiorna", onclick: () => formGit(f)})]));
}
const isAnyDirty = () => tabs.some(isDirty);
async function reloadClean() { for (const t of tabs) if (!isDirty(t)) await reloadTab(t, true); }
async function reloadTab(t, silent) {
  try {
    const o = await callJ("open", {path: t.path});
    if (o.text === t.text && o.mtime === t.mtime) return;
    t.ta.focus(); t.ta.setSelectionRange(0, t.ta.value.length);
    t.ta.value = o.text; t.text = o.text; t.saved = o.text; t.enc = o.enc; t.eol = o.eol; t.mtime = o.mtime; t.asked = o.mtime; t.metaDirty = false; t.missing = false;
    t.words = new Set(o.text.match(/[A-Za-z_$][A-Za-z0-9_$]{2,}/g) || []);
    renderTabs(); schedulePaint(); status();
    if (!silent) toast("«" + baseName(t.path) + "» ricaricato dal disco.");
  } catch (e) { /* file sparito o illeggibile: lo gestisce il controllo esterno */ }
}

/* ---------- Snapshot ---------- */
const SNAPUI = {q: "", sort: "new"};
const relToPath = (rel) => join(cwd, rel.replace(/\//g, sepOf(cwd)));
async function formSnap(f) {
  f.textContent = "";
  if (!cwd) { f.appendChild(el("div", {className: "note", textContent: "Imposta una cartella di lavoro."})); return; }
  const name = txt("Nome (es. prima-del-refactoring)"), desc = txt("Descrizione (facoltativa)");
  f.appendChild(labelOf("Nuovo snapshot del progetto", name)); f.appendChild(desc);
  f.appendChild(el("button", {className: "btn primary", textContent: "Crea snapshot", onclick: async () => {
    const label = name.value.trim();
    const id = (label.replace(/[^\w.-]+/g, "-").replace(/^[-.]+|-+$/g, "").slice(0, 60) || "snap") + "-" + new Date().toISOString().replace(/[-:T]/g, "").slice(0, 14);
    showOut("Creo lo snapshot…", false);
    let r = await api("snap_create", {dir: cwd, id});
    if (!r.ok && isBig(r.error)) { if (!(await askBig(r.error))) { showOut("Snapshot annullato.", false); return; } showOut("Creo lo snapshot…", false); r = await api("snap_create", {dir: cwd, id, confirm_big: "1"}); }
    doneMsg(r);
    if (r.ok && (label || desc.value.trim())) { try { await call("snap_meta", {dir: cwd, id, name: label, desc: desc.value.trim()}); } catch (e) { /* il nome resta l'id */ } }
    showOut(r.ok ? "Snapshot creato: " + (label || id) : r.error, !r.ok); if (r.ok) formSnap(f);
  }}));
  const q = txt("Cerca per nome o descrizione", SNAPUI.q);
  const sort = el("select", {}, [["new", "Più recenti prima"], ["old", "Più vecchi prima"], ["name", "Per nome"], ["size", "Per dimensione"]].map(([v, l]) => el("option", {value: v, textContent: l, selected: SNAPUI.sort === v})));
  f.appendChild(labelOf("Elenco", q)); f.appendChild(sort);
  f.appendChild(el("div", {className: "note", textContent: "Gli snapshot stanno in .lonecode-snapshots dentro il progetto. Ripristinare chiede conferma e salva prima lo stato attuale in uno snapshot di sicurezza; se qualcosa va storto a metà, LoneCode rimette i file com'erano. Nessuno snapshot viene eliminato automaticamente."}));
  let list = [];
  try { list = await callJ("snap_list", {dir: cwd}); } catch (e) { showOut(e.message, true); return; }
  if (tool.id !== "snap") return;
  const draw = () => {
    SNAPUI.q = q.value; SNAPUI.sort = sort.value;
    const needle = q.value.trim().toLowerCase();
    let l = list.filter((s) => !needle || (s.id + " " + s.name + " " + s.desc).toLowerCase().includes(needle));
    const by = {new: (a, b) => b.ms - a.ms, old: (a, b) => a.ms - b.ms, name: (a, b) => (a.name || a.id).localeCompare(b.name || b.id), size: (a, b) => b.bytes - a.bytes}[sort.value];
    l.sort(by);
    const o = $("out"); o.textContent = ""; o.classList.add("secout");
    const total = list.reduce((n, s) => n + s.bytes, 0);
    o.appendChild(el("div", {className: "grp", textContent: list.length ? list.length + " snapshot · spazio occupato " + fmtSize(total) : "Nessuno snapshot: creane uno a sinistra."}));
    l.forEach((s) => o.appendChild(snapRow(s, list, f)));
  };
  q.oninput = draw; sort.onchange = draw; draw();
}
function snapRow(s, list, f) {
  const card = el("div", {className: "secissue"});
  if (!s.valid) {
    card.appendChild(el("div", {className: "row2"}, [el("span", {className: "sev sev-High", textContent: "non valido"}), el("b", {textContent: s.id}), el("span", {className: "pv", textContent: fmtSize(s.bytes)})]));
    card.appendChild(el("div", {textContent: "Snapshot interrotto o danneggiato (manca o è illeggibile l'elenco dei file): non si può usare per ripristinare."}));
    card.appendChild(el("button", {className: "btn sm danger", textContent: "Elimina…", onclick: () => snapDelete(s, f)}));
    return card;
  }
  card.appendChild(el("div", {className: "row2"}, [el("b", {textContent: s.name || s.id}), el("span", {className: "pv", textContent: (s.ms ? fmtTime(s.ms) + " · " : "") + s.files + " file · " + fmtSize(s.bytes) + (s.name ? " · id " + s.id : "")})]));
  if (s.desc) card.appendChild(el("div", {className: "pv", textContent: s.desc}));
  const others = list.filter((x) => x.valid && x.id !== s.id);
  const btns = el("div", {className: "row"}, [
    el("button", {className: "btn sm", textContent: "Dettagli / confronta con ora", onclick: () => snapCompare(s.id)}),
    others.length ? el("button", {className: "btn sm", textContent: "Confronta con altro snapshot…", onclick: () => snapCompareTwo(s, others)}) : "",
    el("button", {className: "btn sm", textContent: "Rinomina…", onclick: () => snapRename(s, f)}),
    el("button", {className: "btn sm", textContent: "Verifica", onclick: async () => { const r = await api("snap_verify", {dir: cwd, id: s.id}); doneMsg(r); toast(r.ok ? r.text : r.error); }}),
    el("button", {className: "btn sm danger", textContent: "Ripristina…", onclick: () => snapRestore(s.id, f)}),
    el("button", {className: "btn sm danger", textContent: "Elimina…", onclick: () => snapDelete(s, f)})].filter(Boolean));
  card.appendChild(btns);
  return card;
}
async function snapRename(s, f) {
  const n = txt("Nome", s.name || s.id), d = txt("Descrizione", s.desc);
  const v = await dialog("Rinomina snapshot", [labelOf("Nome", n), labelOf("Descrizione", d), el("div", {className: "note", textContent: "Cambia solo il nome mostrato: il contenuto e l'identificativo (" + s.id + ") restano uguali."})], [{label: "Annulla", value: null}, {label: "Salva", cls: "primary", value: true}]);
  if (!v) return;
  try { await call("snap_meta", {dir: cwd, id: s.id, name: n.value.trim(), desc: d.value.trim()}); formSnap(f); } catch (e) { showMsg(e.message); }
}
async function snapDelete(s, f) {
  if (!(await confirmBox("Eliminare lo snapshot?", "«" + (s.name || s.id) + "» (" + fmtSize(s.bytes) + ") verrà eliminato definitivamente dal disco. I file del progetto non vengono toccati.", "Elimina", true))) return;
  try { toast(await call("snap_delete", {dir: cwd, id: s.id, confirm: "1"})); formSnap(f); } catch (e) { showMsg(e.message); }
}
async function snapCompareTwo(s, others) {
  const sel = el("select", {}, others.map((x) => el("option", {value: x.id, textContent: (x.name || x.id) + (x.ms ? " · " + fmtTime(x.ms) : "")})));
  const v = await dialog("Confronta «" + (s.name || s.id) + "» con…", [labelOf("Altro snapshot (più recente)", sel)], [{label: "Annulla", value: null}, {label: "Confronta", cls: "primary", value: true}]);
  if (!v) return;
  let ch; try { ch = await callJ("snap_compare2", {dir: cwd, a: s.id, b: sel.value}); } catch (e) { showMsg(e.message); return; }
  const lab = {added: "aggiunto", removed: "rimosso", modified: "modificato"};
  const box = el("div", {className: "plist"});
  if (!ch.length) box.appendChild(el("div", {textContent: "I due snapshot hanno gli stessi file con lo stesso contenuto."}));
  ch.forEach((c) => {
    const row = el("div", {}, [el("span", {textContent: c.path}), el("small", {textContent: lab[c.kind]})]);
    if (c.kind === "modified") row.onclick = async () => {
      try { const a = await callJ("snap_file", {dir: cwd, id: s.id, rel: c.path}), b = await callJ("snap_file", {dir: cwd, id: sel.value, rel: c.path}); closeModal && closeModal(null); openTool("diff"); runDiff({at: a.text, bt: b.text}, ["«" + s.id + "»", "«" + sel.value + "»"]); } catch (e) { showMsg(e.message); }
    };
    box.appendChild(row);
  });
  await dialog("Snapshot «" + s.id + "» → «" + sel.value + "»", [box, el("div", {className: "note", textContent: "Clic su un file «modificato» per il confronto riga per riga."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
async function snapCompare(id) {
  let ch; try { ch = await callJ("snap_compare", {dir: cwd, id}); } catch (e) { showMsg(e.message); return; }
  const box = el("div", {className: "plist"});
  if (!ch.length) box.appendChild(el("div", {textContent: "Nessuna differenza: il progetto è uguale allo snapshot."}));
  const lab = {added: "nuovo (non c'era)", removed: "mancante (c'era nello snapshot)", modified: "modificato"};
  ch.forEach((c) => {
    const row = el("div", {}, [el("span", {textContent: c.path}), el("small", {textContent: lab[c.kind]})]);
    if (c.kind === "modified") row.onclick = async () => {
      try {
        const old = await callJ("snap_file", {dir: cwd, id, rel: c.path}); const p = relToPath(c.path); const open = tabs.find((x) => x.path === p);
        closeModal && closeModal(null); openTool("diff");
        runDiff(open ? {at: old.text, bt: tabText(open)} : {at: old.text, b: p}, ["Snapshot «" + id + "»", open ? "Editor" : "Disco"]);
      } catch (e) { showMsg(e.message); }
    };
    box.appendChild(row);
  });
  await dialog("Snapshot «" + id + "» ↔ progetto adesso", [box, el("div", {className: "note", textContent: "Clic su un file «modificato» per vedere le righe cambiate (scheda Confronta)."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
async function snapRestore(id, f) {
  let ch = []; try { ch = await callJ("snap_compare", {dir: cwd, id}); } catch (e) { showMsg(e.message); return; }
  const [extra, extraL] = chk("Elimina anche i file che non c'erano nello snapshot");
  const added = ch.filter((c) => c.kind === "added").length, mod = ch.filter((c) => c.kind === "modified").length, rem = ch.filter((c) => c.kind === "removed").length;
  const v = await dialog("Ripristinare lo snapshot?", [
    el("p", {textContent: "Stai per riportare il progetto a «" + id + "»: " + mod + " file modificati torneranno com'erano, " + rem + " mancanti verranno ricreati" + (added ? ", " + added + " file nuovi restano (a meno che tu non spunti la casella)" : "") + "."}),
    el("p", {textContent: "Prima di toccare qualunque file salvo lo stato attuale in uno snapshot di sicurezza, così puoi tornare indietro."}), extraL,
    isAnyDirty() ? el("p", {className: "note", style: "color:var(--err2)", textContent: "Ci sono modifiche non salvate nell'editor: non vengono incluse. Salvale prima se le vuoi proteggere."}) : ""
  ].filter(Boolean), [{label: "Annulla", value: null}, {label: "Ripristina", cls: "danger", value: true}]);
  if (!v) return;
  const r = await api("snap_restore", {dir: cwd, id, confirm: "1", extra: extra.checked ? "1" : ""}); doneMsg(r);
  showOut(r.ok ? r.text : r.error, !r.ok);
  if (r.ok) { await reloadClean(); formSnap(f); }
}

/* ---------- Catalogo linguaggi (≥ 70) con categorie personali ---------- */
async function formCat(f) {
  f.textContent = "";
  await loadCatalog(); if (tool.id !== "cat") return;
  const q = txt("Filtra per nome o estensione"), only = chk("Solo con strumento installato");
  f.appendChild(labelOf("Cerca nel catalogo (" + CAT.langs.length + " linguaggi)", q)); f.appendChild(only[1]);
  f.appendChild(el("div", {className: "row"}, [
    el("button", {className: "btn", textContent: "+ Nuova categoria", onclick: async () => { const n = await askText("Nuova categoria", "Nome della categoria", ""); if (!n) return; try { await call("cat_add", {label: n}); formCat(f); } catch (e) { showMsg(e.message); } }}),
    el("button", {className: "btn", textContent: "Nuovo file…", onclick: () => newFileDialog()})
  ]));
  f.appendChild(el("div", {className: "note", textContent: "«✓» = il comando è nel PATH. «Scheda» mostra per ogni linguaggio estensioni, colori, formattazione, esecuzione, diagnostica, debug e gli strumenti necessari. LoneCode non installa nulla da solo: se manca uno strumento, il link/winget è solo un suggerimento che decidi tu. Le categorie che crei e gli spostamenti restano salvati."}));
  const draw = () => {
    const o = $("out"); o.textContent = ""; const needle = q.value.trim().toLowerCase();
    CAT.cats.forEach((c) => {
      const ls = CAT.langs.filter((l) => l.cat === c.id && (!needle || l.name.toLowerCase().includes(needle) || l.ext.includes(needle) || l.more.some((m) => m.includes(needle))) && (!only[0].checked || l.found));
      if (!ls.length && needle) return;
      const h = el("div", {className: "grp"}, [c.name + " (" + ls.length + ")"]);
      if (c.custom) {
        h.appendChild(el("button", {className: "btn sm", textContent: "Rinomina", style: "margin-left:8px", onclick: async () => { const n = await askText("Rinomina categoria", "Nuovo nome", c.name); if (n) { try { await call("cat_rename", {id: c.id, label: n}); formCat(f); } catch (e) { showMsg(e.message); } } }}));
        h.appendChild(el("button", {className: "btn sm danger", textContent: "Elimina", style: "margin-left:4px", onclick: async () => { if (await confirmBox("Elimina categoria", "I linguaggi di «" + c.name + "» tornano alla loro categoria originale.", "Elimina", true)) { try { await call("cat_delete", {id: c.id}); formCat(f); } catch (e) { showMsg(e.message); } } }}));
      }
      o.appendChild(h);
      ls.forEach((l) => {
        const row = el("div", {className: "row2"});
        row.appendChild(el("span", {className: "pv", textContent: l.found ? "✓" : l.tool ? "—" : " ", style: "width:14px;color:" + (l.found ? "var(--ok)" : "var(--muted)"), title: l.found ? "Strumento trovato: " + l.tool : l.tool ? "«" + l.tool + "» non trovato nel PATH" : "Nessuno strumento da cercare"}));
        row.appendChild(el("span", {className: "path", textContent: l.name + "   ." + l.ext + (l.more.length ? " (" + l.more.map((m) => "." + m).join(" ") + ")" : ""), onclick: () => newFileDialog(l.name), title: "Crea un nuovo file " + l.name}));
        const mv = el("select", {className: "sm", title: "Sposta in un'altra categoria", style: "background:var(--bg);border:1px solid var(--line);border-radius:6px;max-width:130px"}, [el("option", {value: "", textContent: "Sposta…"})].concat(CAT.cats.filter((x) => x.id !== c.id).map((x) => el("option", {value: x.id, textContent: x.name}))));
        mv.onchange = async () => { if (!mv.value) return; try { await call("cat_move", {lang: l.name, cat: mv.value}); formCat(f); } catch (e) { showMsg(e.message); } };
        row.appendChild(el("button", {className: "btn sm", textContent: "Scheda", title: "Cosa sa fare LoneCode con " + l.name + " e quali strumenti servono", onclick: () => catInfoDialog(l.name)}));
        row.appendChild(mv); o.appendChild(row);
      });
    });
  };
  q.oninput = draw; only[0].onchange = draw; draw();
}
async function compilersDialog() {
  let r1, r2; try { r1 = await call("toolchains"); r2 = await call("setup"); } catch (e) { showMsg(e.message); return; }
  const list = await call("lang_list").catch(() => "");
  const [conf, confL] = chk("Confermo: scarica e installa il software scelto (Windows: winget)");
  const box = el("div", {className: "plist"});
  list.split("\n").filter(Boolean).forEach((l) => {
    const [name, on, , winget, manual, custom] = l.split("\t");
    const row = el("div", {}, [el("span", {textContent: (on === "1" ? "✓ " : "— ") + name})]);
    const side = el("span", {});
    if (on !== "1") {
      if (winget) side.appendChild(el("button", {className: "btn sm", textContent: "Installa", onclick: async (ev) => { ev.stopPropagation(); showMsg("Avvio l'installazione di " + name + "…").catch(() => {}); const rr = await api("lang_install", {lang: name, confirm: conf.checked ? "1" : ""}); doneMsg(rr); await showMsg(rr.ok ? rr.text : rr.error); compilersDialog(); }}));
      if (manual) side.appendChild(el("a", {href: manual, target: "_blank", rel: "noopener noreferrer", textContent: " pagina di download", style: "color:var(--silver);font-size:12px;margin-left:6px"}));
    }
    if (custom === "1") side.appendChild(el("button", {className: "btn sm", textContent: "Colori…", onclick: async (ev) => { ev.stopPropagation(); await customLangColors(name); compilersDialog(); }}));
    if (custom === "1") side.appendChild(el("button", {className: "btn sm", textContent: "Rimuovi", onclick: async (ev) => { ev.stopPropagation(); await api("lang_remove", {name}); await loadLogo(); compilersDialog(); }}));
    row.appendChild(side); box.appendChild(row);
  });
  await dialog("Compilatori e interpreti", [el("pre", {textContent: r1 + "\n\n" + r2}), confL, box, el("button", {className: "btn sm", textContent: "Installa più linguaggi insieme…", onclick: () => compilersInstallDialog(false)}), el("button", {className: "btn sm", textContent: "Aggiungi linguaggio…", onclick: async () => { await customLangDialog(); compilersDialog(); }}), el("div", {className: "note", textContent: "Nulla viene installato senza che tu spunti la conferma e premi «Installa»."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
