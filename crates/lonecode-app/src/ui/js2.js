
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
function appendChunk(c) {
  const o = $("tout"), stick = o.scrollTop + o.clientHeight >= o.scrollHeight - 30;
  const cls = c[0] === 1 ? "err" : c[0] === 2 ? "sys" : "";
  const parts = c[1].split(/(\n)/);
  parts.forEach((line) => {
    if (line === "\n") { o.appendChild(document.createTextNode("\n")); return; }
    if (!line) return;
    const re = /((?:[A-Za-z]:)?[\w.\\/~-]*[\w-]\.[A-Za-z]{1,6}):(\d+)(?::(\d+))?/g;
    let last = 0, m, any = false;
    while ((m = re.exec(line)) && cls !== "sys") {
      any = true;
      if (m.index > last) o.appendChild(el("span", {className: cls, textContent: line.slice(last, m.index)}));
      const f = m[1], ln = parseInt(m[2], 10);
      o.appendChild(el("span", {className: "loc", textContent: m[0], title: "Apri il file a questa riga", style: "cursor:pointer;text-decoration:underline", onclick: () => openLoc(f, ln)}));
      last = m.index + m[0].length;
    }
    o.appendChild(el("span", {className: cls, textContent: line.slice(last)}));
    void any;
  });
  if (stick) o.scrollTop = o.scrollHeight;
}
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
  p.chunks.forEach(appendChunk); o.scrollTop = o.scrollHeight;
  $("tin").style.display = p.running ? "flex" : "none";
}
function startPolling() { if (!PR.timer) PR.timer = setInterval(pollAll, 120); }
async function pollAll() {
  const live = PR.list.filter((p) => p.running && !p.busy);
  if (!live.length) { clearInterval(PR.timer); PR.timer = 0; return; }
  for (const p of live) {
    p.busy = true;
    try {
      const r = await callJ("proc_poll", {id: p.id, from: p.from});
      p.from = r.next;
      r.chunks.forEach((c) => { p.chunks.push(c); p.size += c[1].length; if (p.id === PR.sel) appendChunk(c); if (p.kind === "debug") dbgParse(p, c[1]); });
      if (p.hidden && p.size > MAXOUT * 2) { while (p.size > MAXOUT && p.chunks.length > 1) p.size -= p.chunks.shift()[1].length; }
      while (p.size > MAXOUT && p.chunks.length > 1) { p.size -= p.chunks.shift()[1].length; }
      if (r.truncated) sys(p, "\n[Output molto lungo: la parte iniziale è stata scartata]\n");
      if (!r.running) {
        p.running = false; p.exit = r.exit;
        sys(p, "\n" + (r.timed_out ? "[Fermato: superato il tempo massimo]" : r.stopped ? "[Fermato da te]" : "[Terminato con codice " + (r.exit == null ? "?" : r.exit) + " in " + (r.ms / 1000).toFixed(1) + " s]") + "\n");
        renderPTabs(); if (p.kind === "debug") dbgEnd();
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
async function runCurrent() {
  const t = curTab(); if (!t) { toast("Apri o crea un file da eseguire."); return; }
  if (isDirty(t) && !(await saveTab(t))) return;
  if (!PR.okRun.has(t.path)) {
    const [rem, remL] = chk("Non chiedermelo più per questo file (finché non chiudi LoneCode)");
    const v = await dialog("Eseguire il file?", [el("p", {textContent: "«" + baseName(t.path) + "» sta per essere eseguito con i tuoi permessi, come se lo lanciassi tu da un terminale. Non è isolato."}), el("p", {className: "note", textContent: "Se serve un compilatore o un interprete che non hai, LoneCode non lo installa da solo: te lo segnala (vedi Catalogo)."}), remL], [{label: "Annulla", value: null}, {label: "Esegui", cls: "primary", value: true}]);
    if (!v) return;
    if (rem.checked) PR.okRun.add(t.path);
  }
  try { addProc(await callJ("run_start", {path: t.path, confirm: "1", secs: String(SET().runSecs || 0)})); setMsg("In esecuzione: " + baseName(t.path) + "."); }
  catch (e) {
    showTerm(true);
    const fake = {id: -Date.now(), label: "Errore " + baseName(t.path), kind: "run", from: 0, chunks: [[1, e.message + "\n"]], size: 0, running: false, exit: 1};
    PR.list.push(fake); PR.sel = fake.id; renderPTabs(); renderOut(); setMsg("Non riesco a eseguire il file: " + e.message.split("\n")[0]);
  }
}

/* ---------- debugger Python (pdb reale) ---------- */
const DBG = {id: 0, path: "", line: 0};
function dbgMark(g, t) {
  if (DBG.id && DBG.path === t.path && DBG.line) g.appendChild(el("div", {className: "arrow", textContent: "▶", style: "top:" + (E.padT + Math.max(0, lineToRow(t, DBG.line)) * E.lh) + "px"}));
  const d = $("dbgline");
  if (DBG.id && DBG.path === t.path && DBG.line && t === curTab()) { d.style.display = "block"; d.style.height = E.lh + "px"; d.style.top = (E.padT + Math.max(0, lineToRow(t, DBG.line)) * E.lh - t.ta.scrollTop) + "px"; } else d.style.display = "none";
}
function dbgParse(p, text) { if (p.id !== DBG.id) return; if (!DQ.q.length) dbgReset(); dbgFeed(text); }
function dbgEnd() { DBG.id = 0; DBG.line = 0; gutN = -1; schedulePaint(); renderRight(); }
async function debugStart() {
  const t = curTab(); if (!t) { toast("Apri un file Python (.py)."); return; }
  const kind = t.ext === "py" ? "pdb" : (["c", "cpp", "cc", "cxx", "rs"].includes(t.ext) ? "gdb" : "");
  if (!kind) { showMsg("Il debugger integrato funziona con Python (pdb) e con C, C++ e Rust (gdb).\nPer gli altri linguaggi non c'è ancora un debugger integrato."); return; }
  if (isDirty(t) && !(await saveTab(t))) return;
  if (!(await confirmBox("Avviare il debugger?", "Il programma verrà eseguito con i tuoi permessi sotto " + (kind === "gdb" ? "gdb (compilato prima con le informazioni di debug)" : "pdb (il debugger standard di Python)") + ". Si ferma ai breakpoint che hai messo cliccando sui numeri di riga.", "Avvia"))) return;
  try {
    const info = await callJ("debug_start", {path: t.path, confirm: "1", lines: [...t.bps].sort((a, b) => a - b).join(",")});
    DBG.id = info.id; DBG.kind = kind; DBG.path = t.path; DBG.line = 0; dbgReset(); DQ.q = [{cb: (seg) => dbgStopped(seg)}]; addProc(info); renderRight();
  } catch (e) { showMsg(e.message); }
}
function dbgCmd(c) { dbgStep(c); }
function toggleBp(line) {
  const t = curTab(); if (!t) return;
  if (t.bps.has(line)) t.bps.delete(line); else t.bps.add(line);
  gutN = -1; schedulePaint(); renderRight(); projectBpsSave();
  if (DBG.id && DBG.path === t.path) dbgSend((t.bps.has(line) ? "break " : "clear ") + t.path + ":" + line, null);
}

/* ---------- schede in basso: Sicurezza, Cerca, Confronta, Utili (ex Git: repository e operazioni Git), Snapshot, Catalogo ---------- */
const TOOLS = [
  {id: "scan", label: "Sicurezza"}, {id: "search", label: "Cerca"}, {id: "diff", label: "Confronta"},
  {id: "git", label: "Utili"}, {id: "snap", label: "Snapshot"}, {id: "cat", label: "Catalogo"}
];
let tool = TOOLS[0];
function openTool(id) { const t = TOOLS.find((x) => x.id === id); if (!t) return; tool = t; buildTabs(); buildForm(); }
function buildTabs() {
  const bar = $("ttabs"); bar.textContent = "";
  TOOLS.forEach((t) => bar.appendChild(el("div", {className: "tt" + (t === tool ? " on" : ""), textContent: t.label, onclick: () => { tool = t; buildTabs(); buildForm(); }})));
}
function buildForm() {
  const f = $("tform"); f.textContent = "";
  ({scan: formScan, search: formSearch, diff: formDiff, git: formGit, snap: formSnap, cat: formCat}[tool.id])(f);
}
function showOut(text, isErr) {
  const o = $("out"); o.textContent = "";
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

function formScan(f) {
  f.appendChild(labelOf("Cartella da controllare", txt("(cartella aperta)", cwd)));
  const dir = f.querySelector("input");
  f.appendChild(el("button", {className: "btn primary", textContent: "Cerca credenziali esposte", onclick: async () => {
    showOut("...", false); const r = await api("scan", {dir: dir.value.trim() || cwd}); doneMsg(r); showOut(r.ok ? r.text : r.error, !r.ok);
  }}));
  f.appendChild(el("div", {className: "note", textContent: "Controlla se nei file ci sono chiavi, password o token scritti in chiaro. Non invia nulla in rete e non modifica i file."}));
}
function formSearch(f) {
  const q = txt("Testo da cercare"), d = txt("(cartella aperta)", cwd);
  const [ci, ciL] = chk("Ignora maiuscole"), [ww, wwL] = chk("Solo parola intera");
  f.appendChild(labelOf("Cartella", d)); f.appendChild(labelOf("Testo da cercare", q)); f.appendChild(ciL); f.appendChild(wwL);
  const go = async () => {
    if (!q.value) return; const dir = d.value.trim() || cwd; if (!dir) { showOut("Imposta una cartella.", true); return; }
    showOut("Cerco…", false);
    const dirs = dir === cwd && typeof WS !== "undefined" ? wsFolders() : [dir]; const j = {total: 0, files: 0, shown: 0, results: []};
    for (const dd of dirs) {
      const r = await api("search2", {dir: dd, q: q.value, ci: ci.checked ? "1" : "", ww: ww.checked ? "1" : ""}); doneMsg(r);
      if (!r.ok) { showOut(r.error, true); return; }
      const x = JSON.parse(r.text); j.total += x.total; j.files += x.files; j.shown += x.shown; j.results = j.results.concat(x.results);
    }
    const o = $("out"); o.textContent = "";
    o.appendChild(el("div", {className: "grp", textContent: (j.total === 0 ? "Nessun risultato trovato." : j.total + " risultati in " + j.files + " file") + (j.shown < j.total ? " (mostro i primi " + j.shown + ")" : "")}));
    let lastF = "";
    j.results.forEach((h) => {
      if (h.path !== lastF) { lastF = h.path; o.appendChild(el("div", {className: "grp", textContent: h.path.startsWith(dir) ? h.path.slice(dir.length).replace(/^[\\/]/, "") : h.path})); }
      const row = el("div", {className: "row2"}, [el("span", {className: "pv", textContent: h.line + ":" + h.col}), el("span", {className: "path hit", textContent: h.preview.trim() || "(riga vuota)", onclick: () => openFile(h.path, h.line)})]);
      o.appendChild(row);
    });
  };
  q.onkeydown = (e) => { if (e.key === "Enter") go(); };
  if (SEARCH_PRESET) { q.value = SEARCH_PRESET.q; ww.checked = !!SEARCH_PRESET.ww; ci.checked = false; SEARCH_PRESET = null; setTimeout(go, 0); }
  f.appendChild(el("button", {className: "btn primary", textContent: "Cerca nei file", onclick: go}));
  f.appendChild(el("div", {className: "note", textContent: "Clic su un risultato: apre il file a quella riga. Qui non si sostituisce niente: per sostituire usa Ctrl+H nel file aperto."}));
  setTimeout(() => q.focus(), 0);
}
function formDiff(f) {
  const a = txt("File vecchio (percorso)"), b = txt("File nuovo (percorso)", fileDefault());
  f.appendChild(labelOf("File vecchio (percorso)", a)); f.appendChild(labelOf("File nuovo (percorso, vuoto = file aperto)", b));
  f.appendChild(el("button", {className: "btn primary", textContent: "Confronta due file", onclick: async () => {
    showOut("...", false); const r = await api("diff", {a: a.value.trim(), b: b.value.trim() || fileDefault()}); doneMsg(r);
    if (!r.ok) { showOut(r.error, true); return; } $("out").textContent = ""; $("out").appendChild(diffNode(r.text));
  }}));
  f.appendChild(el("button", {className: "btn", textContent: "File aperto ↔ disco", onclick: () => { const t = curTab(); if (!t) { toast("Nessun file aperto."); return; } diffWithDisk(t); }}));
  f.appendChild(el("div", {className: "note", textContent: "«−» righe del file vecchio, «+» righe del nuovo. Non modifica nessun file."}));
}

/* ---------- Git ---------- */
const GIT = {state: null};
async function formGit(f) {
  const dir = cwd; f.textContent = "";
  utiliRepoGroup(f);
  if (!dir) { f.appendChild(el("div", {className: "note", textContent: "Imposta una cartella di lavoro per usare la gestione Git."})); return; }
  let st;
  try { st = await callJ("git_state", {dir}); } catch (e) { showOut(e.message, true); f.appendChild(el("div", {className: "note", textContent: e.message})); return; }
  if (tool.id !== "git") return;
  GIT.state = st; f.textContent = ""; utiliRepoGroup(f);
  if (!st.git) { f.appendChild(el("div", {className: "note", textContent: "Git non è installato (o non è nel PATH): senza non posso usare il pannello. Vedi Catalogo."})); $("gitb").textContent = ""; return; }
  if (!st.repo) {
    f.appendChild(el("div", {className: "note", textContent: "Questa cartella non è un repository Git."}));
    f.appendChild(el("button", {className: "btn primary", textContent: "Inizializza repository", onclick: async () => { try { await call("git_init", {dir}); formGit(f); } catch (e) { showOut(e.message, true); } }}));
    $("gitb").textContent = ""; showOut("Nessun repository qui.", false); return;
  }
  $("gitb").textContent = "⎇ " + st.branch;
  const S = SET();
  f.appendChild(el("div", {className: "grp", textContent: "Gestione Git", style: "margin:6px 0 2px"}));
  const sel = el("select", {}, (st.branches.length ? st.branches : [st.branch]).map((b) => el("option", {value: b, textContent: b}))); sel.value = st.branch;
  (st.remote_branches || []).map((r) => r.slice(r.indexOf("/") + 1)).filter((n, i, a) => a.indexOf(n) === i && !st.branches.includes(n)).forEach((n) => sel.appendChild(el("option", {value: n, textContent: "↓ " + n + " (dal server)"})));
  sel.value = st.branch;
  sel.onchange = async () => { if (isAnyDirty() && !(await confirmBox("Cambio ramo", "Ci sono file con modifiche non salvate nell'editor: salvale prima, altrimenti Git potrebbe rifiutare o ricaricare i file.\n\nContinuare comunque?", "Continua"))) { sel.value = st.branch; return; } try { showOut(await call("git_checkout", {dir, name: sel.value}), false); await reloadClean(); } catch (e) { showOut(e.message, true); } formGit(f); };
  f.appendChild(labelOf("Ramo attuale", sel));
  f.appendChild(el("button", {className: "btn", textContent: "Nuovo ramo…", onclick: async () => { const n = await askText("Nuovo ramo", "Nome del ramo", ""); if (!n) return; try { showOut(await call("git_branch_new", {dir, name: n}), false); } catch (e) { showOut(e.message, true); } formGit(f); }}));
  const conflicts = st.entries.filter((e) => e.conflict);
  if (conflicts.length) f.appendChild(el("div", {className: "note", style: "color:var(--err2)", textContent: "⚠ Conflitti da risolvere a mano in: " + conflicts.map((c) => c.path).join(", ") + ". Apri il file, scegli le parti tra <<<<<<< e >>>>>>>, poi mettilo in stage."}));
  const msg = el("textarea", {placeholder: "Messaggio del commit", rows: 2});
  const nm = txt("Il tuo nome", S.gitName), em = txt("La tua email", S.gitEmail);
  f.appendChild(msg); f.appendChild(labelOf("Autore (resta salvato nelle impostazioni)", nm)); f.appendChild(em);
  f.appendChild(el("button", {className: "btn primary", textContent: "Commit di ciò che è in stage", onclick: async () => {
    if (!msg.value.trim() || !nm.value.trim() || !em.value.trim()) { showOut("Servono messaggio, nome ed email.", true); return; }
    setSetting("gitName", nm.value.trim()); setSetting("gitEmail", em.value.trim());
    try { showOut(await call("git_commit", {dir, message: msg.value.trim(), name: nm.value.trim(), email: em.value.trim()}), false); } catch (e) { showOut(e.message, true); }
    formGit(f);
  }}));
  gitExtras(f, st, dir);
  // elenco file a destra
  const o = $("out"); o.textContent = "";
  o.appendChild(el("div", {className: "grp", textContent: "Ramo " + st.branch + " — " + (st.entries.length ? st.entries.length + " file cambiati" : "tutto pulito")}));
  st.entries.forEach((e) => {
    const staged = e.i !== " " && e.i !== "?", dirty = e.w !== " ";
    const row = el("div", {className: "row2"});
    row.appendChild(el("span", {className: "pv", textContent: (e.i + e.w).replace(/ /g, "·"), style: "font-family:monospace;min-width:24px"}));
    row.appendChild(el("span", {className: "path", textContent: (e.conflict ? "⚠ " : "") + e.path, title: "Apri", onclick: () => openFile(join(st.root, e.path))}));
    row.appendChild(el("button", {className: "btn sm", textContent: "Diff", onclick: async () => { try { const d = await call("git_diff", {dir, path: e.path, staged: staged && !dirty ? "1" : ""}); await dialog("Diff: " + e.path, [diffNode(d)], [{label: "Chiudi", cls: "primary", value: true}], {wide: true}); } catch (er) { showMsg(er.message); } }}));
    if (dirty || e.i === "?") row.appendChild(el("button", {className: "btn sm", textContent: "+ Stage", onclick: async () => { try { await call("git_stage", {dir, paths: e.path}); } catch (er) { showMsg(er.message); } formGit(f); }}));
    if (e.conflict) gitConflictButtons(row, dir, e.path, st, f);
    if (staged) row.appendChild(el("button", {className: "btn sm", textContent: "− Unstage", onclick: async () => { try { await call("git_unstage", {dir, paths: e.path}); } catch (er) { showMsg(er.message); } formGit(f); }}));
    o.appendChild(row);
  });
  if (st.entries.length) o.appendChild(el("div", {className: "row2"}, [el("button", {className: "btn sm", textContent: "Stage di tutto", onclick: async () => { try { await call("git_stage", {dir, paths: st.entries.filter((e) => !e.conflict).map((e) => e.path).join("\n")}); } catch (er) { showMsg(er.message); } formGit(f); }}), el("button", {className: "btn sm", textContent: "Aggiorna", onclick: () => formGit(f)})]));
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
async function formSnap(f) {
  f.textContent = "";
  if (!cwd) { f.appendChild(el("div", {className: "note", textContent: "Imposta una cartella di lavoro."})); return; }
  const name = txt("Nome (es. prima-del-refactoring)");
  f.appendChild(labelOf("Nuovo snapshot del progetto", name));
  f.appendChild(el("button", {className: "btn primary", textContent: "Crea snapshot", onclick: async () => {
    const id = name.value.trim() || "snap-" + Date.now();
    showOut("Creo lo snapshot…", false); const r = await api("snap_create", {dir: cwd, id}); doneMsg(r); showOut(r.ok ? r.text : r.error, !r.ok); if (r.ok) formSnap(f);
  }}));
  f.appendChild(el("div", {className: "note", textContent: "Gli snapshot stanno in .lonecode-snapshots dentro il progetto. Ripristinare chiede conferma e salva prima lo stato attuale in uno snapshot di sicurezza."}));
  let list = [];
  try { list = await callJ("snap_list", {dir: cwd}); } catch (e) { showOut(e.message, true); return; }
  if (tool.id !== "snap") return;
  const o = $("out"); o.textContent = "";
  o.appendChild(el("div", {className: "grp", textContent: list.length ? list.length + " snapshot" : "Nessuno snapshot: creane uno a sinistra."}));
  list.slice().reverse().forEach((s) => {
    const row = el("div", {className: "row2"});
    row.appendChild(el("span", {className: "path", textContent: s.id + "  ·  " + s.files + " file" + (s.ms ? "  ·  " + fmtTime(s.ms) : ""), title: s.id}));
    row.appendChild(el("button", {className: "btn sm", textContent: "Confronta", onclick: () => snapCompare(s.id)}));
    row.appendChild(el("button", {className: "btn sm", textContent: "Verifica", onclick: async () => { const r = await api("snap_verify", {dir: cwd, id: s.id}); doneMsg(r); showOut(r.ok ? r.text : r.error, !r.ok); }}));
    row.appendChild(el("button", {className: "btn sm danger", textContent: "Ripristina…", onclick: () => snapRestore(s.id, f)}));
    o.appendChild(row);
  });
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
        const old = await callJ("snap_file", {dir: cwd, id, rel: c.path}), now = await callJ("open", {path: join(cwd, c.path)});
        const d = await call("diff_text", {a: old.text, b: now.text});
        await dialog("Snapshot ↔ ora: " + c.path, [el("p", {className: "note", textContent: "«−» = come nello snapshot, «+» = come adesso."}), diffNode(d)], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
      } catch (e) { showMsg(e.message); }
    };
    box.appendChild(row);
  });
  await dialog("Snapshot «" + id + "» ↔ progetto adesso", [box, el("div", {className: "note", textContent: "Clic su un file «modificato» per vedere le righe cambiate."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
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
  f.appendChild(el("div", {className: "note", textContent: "«✓» = il comando è nel PATH. LoneCode non installa nulla da solo: se manca uno strumento, il link/winget è solo un suggerimento che decidi tu. Le categorie che crei e gli spostamenti restano salvati."}));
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
  await dialog("Compilatori e interpreti", [el("pre", {textContent: r1 + "\n\n" + r2}), confL, box, el("button", {className: "btn sm", textContent: "Aggiungi linguaggio…", onclick: async () => { await customLangDialog(); compilersDialog(); }}), el("div", {className: "note", textContent: "Nulla viene installato senza che tu spunti la conferma e premi «Installa»."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
