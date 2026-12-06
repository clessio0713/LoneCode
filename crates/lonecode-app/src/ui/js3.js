
/* ===================== LoneCode: pannello laterale destro, comandi, impostazioni, avvio ===================== */
const RT = [["func", "Funzioni"], ["hist", "Cronologia"], ["prob", "Problemi"], ["test", "Test"], ["task", "Attività"], ["dbg", "Debug"], ["prev", "Anteprima"], ["lab", "Laboratorio"], ["flow", "Flusso"], ["ext", "Estensioni"]];
let rtab = "func", rtimer = 0;
function showRight(on, tab) { if (tab) rtab = tab; $("rside").hidden = !on; if (on) renderRight(); }
function renderRight() {
  if ($("rside").hidden) return;
  $("rside").classList.toggle("wide", rtab === "prev" || rtab === "lab" || rtab === "flow");
  const bar = $("rtabs"); bar.textContent = "";
  if (typeof rightVisible === "function" && !rightVisible(rtab)) rtab = "func";
  RT.filter(([id]) => typeof rightVisible !== "function" || rightVisible(id)).forEach(([id, l]) => bar.appendChild(el("div", {className: "rt" + (id === rtab ? " on" : ""), textContent: l, onclick: () => { rtab = id; renderRight(); }})));
  const b = $("rbody"); b.textContent = "";
  ({func: rFunc, hist: rHist, task: rTask, dbg: rDbg2, ext: rExt, prob: rProb, test: rTest, prev: rPrev, lab: rLab, flow: rFlow}[rtab])(b);
}
/* Elenco funzioni/struttura del file (analisi a espressioni regolari: è un'approssimazione, non un vero parser) */
const FN_RE = {
  py: /^\s*(?:async\s+)?(def|class)\s+(\w+)/, rs: /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(fn|struct|enum|trait|impl|mod)\s+(\w+)?/,
  js: /^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(function\*?|class)\s+(\w+)|^\s*(?:export\s+)?(?:const|let|var)\s+(\w+)\s*=\s*(?:async\s*)?(?:\([^)]*\)|\w+)\s*=>/,
  go: /^\s*(func|type)\s+(?:\([^)]*\)\s*)?(\w+)/, sh: /^\s*(?:function\s+)?(\w+)\s*\(\)\s*\{?/, md: /^(#{1,6})\s+(.*)/, rb: /^\s*(def|class|module)\s+([\w.]+)/,
  lua: /^\s*(?:local\s+)?function\s+([\w.:]+)/, php: /^\s*(?:public\s+|private\s+|protected\s+|static\s+)*(function|class)\s+(\w+)/,
  c: /^[A-Za-z_][\w\s*&:<>,]*?[\s*&](\w+)\s*\([^;]*\)\s*(?:const\s*)?\{?\s*$/
};
const FN_ALIAS = {mjs: "js", cjs: "js", jsx: "js", ts: "js", tsx: "js", cpp: "c", cc: "c", cxx: "c", h: "c", hpp: "c", java: "c", cs: "c", kt: "c", swift: "c", bash: "sh", zsh: "sh"};
function functionsOf(t) {
  const re = FN_RE[FN_ALIAS[t.ext] || t.ext]; if (!re) return null;
  const out = [], lines = t.text.split("\n"), kind = FN_ALIAS[t.ext] || t.ext;
  const skip = /^(if|for|while|switch|return|else|catch|sizeof|do)$/;
  for (let i = 0; i < lines.length && out.length < 1500; i++) {
    const m = re.exec(lines[i]); if (!m) continue;
    let name, k = "";
    if (kind === "md") { name = m[2]; k = m[1]; } else if (kind === "c" || kind === "sh" || kind === "lua") { name = m[1]; } else { k = m[1] || "fn"; name = m[2] || m[3] || "(anonimo)"; }
    if (!name || skip.test(name)) continue;
    out.push({line: i + 1, name, k, ind: kind === "md" ? m[1].length - 1 : Math.min(3, Math.floor(/^\s*/.exec(lines[i])[0].length / 4))});
  }
  return out;
}
function rFunc(b) {
  const t = curTab(); if (!t) { b.appendChild(el("div", {className: "note", textContent: "Nessun file aperto."})); return; }
  const fs = functionsOf(t);
  if (!fs) { b.appendChild(el("div", {className: "note", textContent: "Per i file «" + (langName(t.ext) || t.ext || "testo") + "» non ho ancora un elenco di funzioni (supportati: Python, Rust, JS/TS, Go, shell, C/C++/Java/C#, Ruby, Lua, PHP, Markdown). È un'analisi a espressioni regolari, non un parser completo."})); return; }
  const q = txt("Filtra"); b.appendChild(q);
  const box = el("div", {}); b.appendChild(box);
  const draw = () => {
    box.textContent = ""; const n = q.value.toLowerCase();
    const l = fs.filter((f) => !n || f.name.toLowerCase().includes(n));
    if (!l.length) box.appendChild(el("div", {className: "note", textContent: fs.length ? "Nessuna corrispondenza." : "Nessuna funzione trovata."}));
    l.forEach((f) => box.appendChild(el("div", {className: "item", style: "padding-left:" + (6 + f.ind * 12) + "px", onclick: () => goLine(f.line)}, [el("span", {textContent: f.name}), el("small", {textContent: (f.k && f.k !== "fn" ? f.k + " · " : "") + f.line})])));
  };
  q.oninput = draw; draw();
}
async function restoreVersion(t, text) {
  if (!(await confirmBox("Ripristinare questa versione?", "Il contenuto dell'editor verrà sostituito con quella versione." + (isDirty(t) ? "\n\nHai modifiche non salvate: le metto al sicuro nella bozza di recupero prima di sostituirle." : "") + "\n\nNon viene salvato su disco finché non premi Salva; Ctrl+Z annulla.", "Ripristina"))) return;
  if (isDirty(t)) { try { await call("draft_save", {path: t.path, content: t.text}); } catch (e) { toast("Non riesco a salvare la bozza di protezione: " + e.message); return; } }
  if (t !== curTab()) activate(tabs.indexOf(t));
  replaceRange(t.ta, 0, t.ta.value.length, text); toast("Versione rimessa nell'editor (Ctrl+Z per annullare). Non è ancora salvata.");
}
async function rHist(b) {
  const t = curTab(); if (!t) { b.appendChild(el("div", {className: "note", textContent: "Nessun file aperto."})); return; }
  b.appendChild(el("div", {className: "note", textContent: "Ogni volta che salvi sopra un file, la versione precedente viene copiata qui (cronologia locale, solo sul tuo disco)."}));
  let h = []; try { h = await callJ("hist_list", {path: t.path}); } catch (e) { b.appendChild(el("div", {className: "note", textContent: e.message})); }
  b.appendChild(el("div", {className: "grp", textContent: "Versioni salvate (" + h.length + ")", style: "color:var(--silver);font-weight:600"}));
  h.slice().reverse().forEach((v) => {
    const row = el("div", {className: "item"}, [el("span", {textContent: fmtTime(v.ts)}), el("small", {textContent: fmtSize(v.size)})]);
    row.onclick = async () => {
      try {
        const old = await callJ("hist_read", {path: t.path, ts: String(v.ts)}), d = await call("diff_text", {a: old.text, b: t.text});
        const r = await dialog("Versione del " + fmtTime(v.ts), [el("p", {className: "note", textContent: "«−» = quella versione, «+» = come l'editor adesso."}), diffNode(d)], [{label: "Chiudi", value: null}, {label: "Rimetti questa versione nell'editor", cls: "primary", value: "r"}], {wide: true});
        if (r === "r") await restoreVersion(t, old.text);
      } catch (e) { showMsg(e.message); }
    };
    b.appendChild(row);
  });
  if (cwd && t.path.startsWith(cwd)) {
    const rel = t.path.slice(cwd.length).replace(/^[\\/]/, "").replace(/\\/g, "/");
    let sl = []; try { sl = await callJ("snap_list", {dir: cwd}); } catch (e) { /* nessuno snapshot */ }
    const rows = [];
    for (const sn of sl.slice().reverse()) { let f = null; try { f = await callJ("snap_file", {dir: cwd, id: sn.id, rel}); } catch (e) { continue; } if (f) rows.push([sn, f]); }
    if (rows.length) b.appendChild(el("div", {className: "grp", textContent: "Snapshot che contengono il file (" + rows.length + ")", style: "color:var(--silver);font-weight:600;margin-top:8px"}));
    rows.forEach(([sn, f]) => b.appendChild(el("div", {className: "item", title: sn.id, onclick: async () => {
      try { const d = await call("diff_text", {a: f.text, b: t.text}); const r = await dialog("Snapshot «" + sn.id + "»", [el("p", {className: "note", textContent: "«−» = nello snapshot, «+» = editor adesso."}), diffNode(d)], [{label: "Chiudi", value: null}, {label: "Rimetti questa versione nell'editor", cls: "primary", value: "r"}], {wide: true}); if (r === "r") await restoreVersion(t, f.text); } catch (e) { showMsg(e.message); }
    }}, [el("span", {textContent: sn.id.slice(0, 26)}), el("small", {textContent: sn.ms ? fmtTime(sn.ms) : ""})])));
  }
  let g = []; try { g = await callJ("git_filelog", {path: t.path}); } catch (e) { /* non è in un repository */ }
  if (g.length) {
    b.appendChild(el("div", {className: "grp", textContent: "Commit Git di questo file (" + g.length + ")", style: "color:var(--silver);font-weight:600;margin-top:8px"}));
    g.forEach((c) => b.appendChild(el("div", {className: "item", title: c.hash, onclick: async () => {
      try { const old = await callJ("git_show", {path: t.path, hash: c.hash}), d = await call("diff_text", {a: old.text, b: t.text}); const r = await dialog("Commit " + c.hash.slice(0, 8), [el("p", {textContent: c.subject}), el("p", {className: "note", textContent: "«−» = in quel commit, «+» = editor adesso."}), diffNode(d)], [{label: "Chiudi", value: null}, {label: "Rimetti questa versione nell'editor", cls: "primary", value: "r"}], {wide: true}); if (r === "r") await restoreVersion(t, old.text); } catch (e) { showMsg(e.message); }
    }}, [el("span", {textContent: c.subject.slice(0, 40)}), el("small", {textContent: c.hash.slice(0, 7)})])));
  }
}
let TASKS = {tasks: []};
async function loadTasks() { TASKS = {tasks: []}; if (!cwd) return; try { const t = await callJ("proj_get", {dir: cwd, name: "tasks"}); if (t && Array.isArray(t.tasks)) TASKS = t; } catch (e) { /* nessun file attività */ } }
async function saveTasks() { try { await call("proj_set", {dir: cwd, name: "tasks", data: JSON.stringify(TASKS)}); } catch (e) { showMsg(e.message); } }
async function rTask(b) {
  if (!cwd) { b.appendChild(el("div", {className: "note", textContent: "Imposta una cartella di lavoro."})); return; }
  await loadTasks(); if (rtab !== "task") return; b.textContent = "";
  b.appendChild(el("div", {className: "note", textContent: "Le attività sono comandi che scegli tu (es. «cargo test»). Salvate in .lonecode/tasks.json nel progetto. Ogni avvio mostra il comando e chiede conferma; niente shell: niente «&&» o pipe."}));
  if (!TASKS.tasks.length) b.appendChild(el("div", {className: "note", textContent: "Nessuna attività ancora."}));
  TASKS.tasks.forEach((t, i) => b.appendChild(el("div", {className: "item", title: t.cmd}, [
    el("span", {textContent: t.name || t.cmd, onclick: () => runTask(t), style: "flex:1"}),
    el("button", {className: "btn sm", textContent: "▶", title: "Esegui", onclick: () => runTask(t)}),
    el("button", {className: "btn sm", textContent: "×", title: "Elimina", onclick: async () => { TASKS.tasks.splice(i, 1); await saveTasks(); rTask(b); }})
  ])));
  const nm = txt("Nome (es. Test)"), cm = txt("Comando (es. cargo test)");
  b.appendChild(nm); b.appendChild(cm);
  b.appendChild(el("button", {className: "btn primary", textContent: "Aggiungi attività", onclick: async () => {
    if (!cm.value.trim()) return; TASKS.tasks.push({name: nm.value.trim(), cmd: cm.value.trim()}); await saveTasks(); rTask(b);
  }}));
  b.appendChild(el("div", {className: "note", textContent: "Suggerimenti: cargo test · pytest · npm test · go test ./... · make test"}));
}
async function runTask(t) {
  if (!(await confirmBox("Eseguire l'attività?", "Comando: " + t.cmd + "\n\nCartella: " + cwd + "\n\nGira con i tuoi permessi.", "Esegui"))) return;
  try { addProc(await callJ("task_start", {dir: cwd, cmd: t.cmd, name: t.name || "", confirm: "1", secs: String(SET().runSecs || 0)})); } catch (e) { showMsg(e.message); }
}
async function rExt(b) {
  b.appendChild(el("div", {className: "note", textContent: "Le estensioni sono elencate e controllate (manifesto), ma NON vengono eseguite: manca ancora il motore isolato (WebAssembly) per farle girare in sicurezza."}));
  try {
    const r = await callJ("ext_list");
    b.appendChild(el("div", {className: "note", textContent: "Cartella: " + r.dir}));
    if (!r.items.length) b.appendChild(el("div", {className: "note", textContent: "Nessuna estensione installata."}));
    r.items.forEach((x) => b.appendChild(el("div", {className: "item", title: x.valid ? x.permissions : x.error}, [el("span", {textContent: x.valid ? x.name + " " + x.version : x.folder + " (manifesto non valido)"}), el("small", {textContent: x.valid ? "non attiva" : "errore"})])));
  } catch (e) { b.appendChild(el("div", {className: "note", textContent: e.message})); }
}
function onTabShown() { renderRight(); clearTimeout(rtimer); }
function onEdited(t) {
  previewEdited(t);
  smartEdited(t);
  flowEdited(t);
  if (isDirty(t) && !t._bhDirty) { t._bhDirty = true; beginnerHint("dirty"); }
  clearTimeout(rtimer); if (!$("rside").hidden && rtab === "func") rtimer = setTimeout(renderRight, 700);
  clearTimeout(t.dTimer); t.dTimer = setTimeout(() => { if (isDirty(t)) api("draft_save", {path: t.path, content: t.text}).catch(() => {}); }, 2500);
}
function onSaved(t) { t._bhDirty = false; beginnerHint("saved"); if (typeof SRCH !== "undefined" && SRCH.last) SRCH.dirty = true; clearTimeout(t.dTimer); api("draft_clear", {path: t.path}).catch(() => {}); if (!$("rside").hidden) renderRight(); if (tool.id === "git") buildForm(); }
function onCwd() { loadTasks(); projectLoad(); renderRight(); if (tool.id === "git" || tool.id === "snap" || tool.id === "cat" || tool.id === "scan" || tool.id === "search") buildForm(); }

/* ---------- controllo modifiche esterne ---------- */
let monBusy = false;
async function monitor() {
  if (monBusy || !tabs.length || document.hidden) return; monBusy = true;
  try {
    const st = await callJ("stat_many", {paths: tabs.map((t) => t.path).join("\n")});
    for (let i = 0; i < tabs.length; i++) {
      const t = tabs[i], s = st[i];
      if (!s) { if (t.fresh && !t.mtime) continue; if (!t.missing) { t.missing = true; renderTabs(); toast("«" + baseName(t.path) + "» non esiste più sul disco. Il contenuto resta nell'editor: salvalo per ricrearlo."); } continue; }
      if (t.missing) { t.missing = false; renderTabs(); }
      if (s[0] !== t.mtime && s[0] !== t.asked) {
        t.asked = s[0];
        if (!isDirty(t)) { await reloadTab(t, false); }
        else {
          const v = await dialog("Il file è cambiato sul disco", [el("p", {textContent: "«" + baseName(t.path) + "» è stato modificato da un altro programma, ma qui hai modifiche non salvate."})], [{label: "Tieni le mie", value: null}, {label: "Vedi differenze", value: "d"}, {label: "Ricarica dal disco (perdo le mie)", cls: "danger", value: "r"}]);
          if (v === "d") await diffWithDisk(t); else if (v === "r") { t.saved = ""; await reloadTab(t, false); }
        }
      }
    }
  } catch (e) { /* il programma potrebbe essere chiuso */ }
  monBusy = false;
}
setInterval(monitor, 3000);

/* ---------- impostazioni, profili, scorciatoie ---------- */
const CMDS = [
  ["save", "File: Salva", "Ctrl+S", save], ["saveas", "File: Salva con nome…", "Ctrl+Shift+S", saveAs], ["saveall", "File: Salva tutto", "Ctrl+Alt+S", saveAll],
  ["open", "File: Apri…", "Ctrl+O", openDialog], ["new", "File: Nuovo file…", "Ctrl+Alt+N", () => newItem("file")], ["newdir", "File: Nuova cartella…", "", () => newItem("dir")],
  ["rename", "File: Rinomina", "F2", renameCurrent], ["clear", "File: Pulisci codice (svuota l'editor)", "", clearCode], ["close", "File: Chiudi scheda", "Ctrl+W", () => { if (cur >= 0) closeTab(cur); }],
  ["run", "Esegui il file aperto", "F5", runCurrent], ["rerun", "Esegui di nuovo l'ultimo file", "", () => (PR.lastRun ? runPath(PR.lastRun) : toast("Nessuna esecuzione in questa sessione."))], ["runcfg", "Esegui: configurazione (argomenti, cartella, variabili)…", "", runConfigDialog], ["runhist", "Esegui: cronologia delle esecuzioni", "", runHistoryDialog], ["lang", "Linguaggio: cambia per questa scheda…", "", pickLang], ["term", "Terminale: nuovo", "Ctrl+Alt+T", newTerminal], ["termtog", "Terminale: mostra/nascondi", "Ctrl+`", () => showTerm($("term").hidden)],
  ["stop", "Ferma il programma in esecuzione", "Shift+F5", () => { const p = procOf(PR.sel); if (p && p.running) stopProc(p); else toast("Niente in esecuzione."); }],
  ["find", "Modifica: Cerca", "Ctrl+F", () => openFind(false)], ["replace", "Modifica: Sostituisci", "Ctrl+H", () => openFind(true)], ["findnext", "Modifica: Trova successivo", "F3", () => findStep(1)], ["findprev", "Modifica: Trova precedente", "Shift+F3", () => findStep(-1)],
  ["goline", "Vai alla riga…", "Ctrl+G", async () => { const n = await askText("Vai alla riga", "Numero di riga", ""); if (n && /^\d+$/.test(n.trim())) goLine(parseInt(n, 10)); }],
  ["comment", "Modifica: Commenta/decommenta righe", "Ctrl+/", toggleComment], ["dup", "Modifica: Duplica riga", "Ctrl+Shift+D", () => lineOp("dup")], ["delline", "Modifica: Elimina riga", "Ctrl+Shift+K", () => lineOp("del")],
  ["up", "Modifica: Sposta riga su", "Alt+ArrowUp", () => lineOp("up")], ["down", "Modifica: Sposta riga giù", "Alt+ArrowDown", () => lineOp("down")], ["col", "Modifica: Inserisci in colonna…", "", columnInsert],
  ["indent", "Modifica: Aumenta rientro", "Ctrl+]", () => { const a = edTa(); if (a) indentSel(a, false); }], ["outdent", "Modifica: Riduci rientro", "Ctrl+[", () => { const a = edTa(); if (a) indentSel(a, true); }],
  ["suggest", "Modifica: Suggerimenti", "Ctrl+Space", () => acUpdate(true)],
  ["bp", "Debug: breakpoint sulla riga corrente", "F9", () => { const a = edTa(); if (a) toggleBp(lineOf(a.value, a.selectionStart)); }], ["bpcond", "Debug: condizione del breakpoint sulla riga corrente…", "", () => bpCondition()], ["dbg", "Debug: avvia (Python, JavaScript, C, C++, Rust)", "F6", debugStart],
  ["side", "Vista: pannello laterale", "Ctrl+B", () => showRight($("rside").hidden)], ["fn", "Vista: elenco funzioni", "", () => showRight(true, "func")], ["hist", "Vista: cronologia del file", "", () => showRight(true, "hist")], ["tasks", "Vista: attività", "", () => showRight(true, "task")], ["ext", "Vista: estensioni", "", () => showRight(true, "ext")],
  ["t_scan", "Strumenti: Sicurezza", "", () => openTool("scan")], ["t_search", "Strumenti: Cerca nei file", "Ctrl+Shift+F", () => openTool("search")], ["t_diff", "Strumenti: Confronta", "", () => openTool("diff")],
  ["t_git", "Strumenti: CodeFlow (codice, versioni, Git e repository)", "", () => openTool("git")], ["cf_versions", "CodeFlow: versioni del file aperto (confronta, ripristina)", "", () => cfFileVersions()], ["cf_activity", "CodeFlow: attività del progetto", "", () => cwd ? cfActivity(cwd) : toast("Imposta una cartella di lavoro.")], ["cf_stash", "CodeFlow: modifiche messe da parte (stash)", "", async () => { if (!cwd) { toast("Imposta una cartella di lavoro."); return; } let st; try { st = await callJ("git_state", {dir: cwd}); } catch (e) { toast(e.message); return; } if (!st.repo) { toast("Questa cartella non è un repository."); return; } openTool("git"); cfStashDialog(cwd, $("tform"), st); }], ["t_snap", "Strumenti: Snapshot", "", () => openTool("snap")], ["t_cat", "Strumenti: Catalogo linguaggi", "", () => openTool("cat")],
  ["updates", "Aggiornamenti di LoneCode…", "", updateDialog], ["builddbg", "Esegui: compila (Debug) — C, C++, Rust, Go", "Ctrl+Shift+B", () => buildLocal(false)], ["buildrel", "Esegui: compila (Release) — C, C++, Rust, Go", "", () => buildLocal(true)],
  ["preview", "Vista: anteprima HTML (si aggiorna mentre scrivi)", "", previewOpen], ["watch", "Debug: aggiungi espressione da osservare (Watch)…", "", async () => { const x = await askText("Espressione da osservare", "Variabile o espressione (es. totale, lista[0])", ""); if (x) { watchAdd(x); showRight(true, "dbg"); } }],
  ["probnext", "Vai al problema successivo nel file", "F8", () => probGo(1)], ["probprev", "Vai al problema precedente nel file", "Shift+F8", () => probGo(-1)],
  ["msnext", "Modifica: selezione multipla — aggiungi la prossima occorrenza", "Ctrl+D", () => msNext(false)], ["msall", "Modifica: selezione multipla — tutte le occorrenze", "Ctrl+Shift+L", () => msNext(true)],
  ["undo", "Modifica: annulla", "", () => { const a = edTa(); if (a) { a.focus(); document.execCommand("undo"); } }], ["redo", "Modifica: ripeti", "", () => { const a = edTa(); if (a) { a.focus(); document.execCommand("redo"); } }],
  ["mode", "Modalità di utilizzo (Developer / Education / Beginner)…", "", modeDialog], ["guide", "Aiuto: Primi passi (guida per chi inizia)", "", guideDialog], ["examples", "Aiuto: esempi commentati…", "", examplesDialog],
  ["lab", "Laboratorio: esercizi con verifica automatica", "", () => showRight(true, "lab")], ["labopen", "Laboratorio: apri raccolta di esercizi…", "", labPick], ["labnew", "Laboratorio: nuova raccolta (docente)…", "", () => labEditor(null)],
  ["tools", "Strumenti per sviluppatori…", "", () => toolsDialog()], ["calc", "Strumenti: calcolatrice", "", () => toolsDialog("Calcolatrice")], ["units", "Strumenti: convertitore di unità", "", () => toolsDialog("Unità")],
  ["jsontool", "Strumenti: JSON (controlla, formatta, CSV)", "", () => toolsDialog("JSON")], ["xmltool", "Strumenti: XML (controlla, formatta)", "", () => toolsDialog("XML")], ["sqltool", "Strumenti: SQL (formatta)", "", () => toolsDialog("SQL")],
  ["enctool", "Strumenti: Base64, URL, HTML, hash, UUID, maiuscole/minuscole", "", () => toolsDialog("Testo e codifiche")], ["gentool", "Strumenti: generatore di classi/strutture", "", () => toolsDialog("Generatore di codice")], ["quickref", "Aiuto: riferimenti rapidi (Python, JS, C, Rust, Git, SQL, regex)", "", () => toolsDialog("Riferimenti rapidi")],
  ["deps", "Progetto: dipendenze (elenco, installa, aggiorna, aggiungi)…", "", depsDialog], ["profile", "Esegui con il profiler (Python, cProfile)…", "", profileRun],
  ["quickopen", "Vai al file… (per nome, nel progetto)", "Ctrl+P", quickOpen], ["gotosym", "Vai al simbolo nel file…", "Ctrl+Shift+O", () => gotoSymbol(false)], ["gotosymall", "Vai al simbolo nei file aperti…", "Ctrl+T", () => gotoSymbol(true)],
  ["replfiles", "Cerca: sostituisci nei file trovati…", "", replaceInFiles],
  ["sortaz", "Righe: ordina A→Z (selezione o tutto il file)", "", () => linesOp("sort")], ["sortza", "Righe: ordina Z→A", "", () => linesOp("sortd")], ["dedup", "Righe: rimuovi le righe doppie", "", () => linesOp("dedup")], ["blanks", "Righe: rimuovi le righe vuote", "", () => linesOp("blank")],
  ["trimend", "Righe: togli gli spazi a fine riga", "", () => linesOp("trim")], ["joinl", "Righe: unisci le righe selezionate", "Ctrl+J", () => linesOp("join")], ["upper", "Testo: MAIUSCOLE", "Ctrl+Shift+U", () => linesOp("upper")], ["lower", "Testo: minuscole", "Ctrl+U", () => linesOp("lower")], ["titlec", "Testo: Iniziali Maiuscole", "", () => linesOp("title")],
  ["bmtog", "Segnalibro: metti/togli sulla riga", "Ctrl+F2", bmToggle], ["bmnext", "Segnalibro: successivo", "Alt+F2", () => bmGo(1)], ["bmprev", "Segnalibro: precedente", "Alt+Shift+F2", () => bmGo(-1)], ["bmlist", "Segnalibro: elenco…", "", bmList], ["bmclear", "Segnalibro: togli tutti", "", bmClear],
  ["paramhint", "Modifica: mostra i parametri della funzione (cursore dentro le parentesi)", "", () => { hintUpdate(); if ($("hint").hidden) toast("Metti il cursore dentro le parentesi di una chiamata, es. print(|)"); }], ["package", "Esegui: crea programma da distribuire (Release)…", "", packageDialog],
  ["newproj", "Progetto: nuovo…", "", newProjectDialog],
  ["zoomin", "Vista: ingrandisci testo (Ctrl++ o Ctrl+rotellina)", "", () => zoomBy(1)], ["zoomout", "Vista: riduci testo (Ctrl+-)", "", () => zoomBy(-1)], ["zoom0", "Vista: dimensione testo predefinita (Ctrl+0)", "", zoomReset],
  ["showws", "Vista: mostra/nascondi spazi, tabulazioni e a capo", "", toggleWs], ["format", "Modifica: formatta documento", "Alt+Shift+F", formatDoc],
  ["eolpick", "File: fine riga (LF / CRLF / CR)…", "", () => pickMeta("eol")], ["encpick", "File: codifica (UTF-8, UTF-16, Latin-1…)…", "", () => pickMeta("enc")], ["diaginfo", "Aiuto: diagnostica interna di LoneCode", "", diagInfoDialog],
  ["convert", "CodeFlow: Converti codice…", "", convertCode], ["clone", "CodeFlow: Clona repository…", "", cloneDialog], ["recentrepos", "CodeFlow: Repository recenti…", "", recentReposDialog], ["openrepo", "CodeFlow: Apri repository locale…", "", openRepoLocal],
  ["compilers", "Compilatori e interpreti (rileva / installa)", "", compilersDialog], ["compinst", "Installa compilatori… (scegli i linguaggi)", "", () => compilersInstallDialog(false)], ["theme", "Vista: cambia tema…", "", themePick], ["dbgview", "Vista: pannello Debug", "", () => showRight(true, "dbg")], ["langcard", "Catalogo linguaggi: scheda del linguaggio del file aperto", "", () => { const t = curTab(); const n = t && langName(t.ext); if (n) catInfoDialog(n); else openTool("cat"); }],
  ["workspace", "Workspace: salva lo stato ora", "", async () => { wsSave(); toast("Stato dell'area di lavoro salvato (cartella e file aperti)."); }],
  ["settings", "Impostazioni e scorciatoie…", "Ctrl+,", settingsDialog], ["palette", "Palette dei comandi", "Ctrl+Shift+P", paletteOpen],
  ["fold", "Codice: ripiega il blocco", "Ctrl+Shift+[", () => foldCurrent(true)], ["unfold", "Codice: espandi il blocco", "Ctrl+Shift+]", () => foldCurrent(false)], ["foldall", "Codice: ripiega tutto", "", () => foldAll(true)], ["unfoldall", "Codice: espandi tutto", "", () => foldAll(false)],
  ["split", "Vista: dividi/chiudi la vista divisa", "Ctrl+\\", splitToggle], ["splitedit", "Vista: apri nell'editor principale il file della vista divisa", "", splitEditThis], ["minimap", "Vista: mostra/nascondi la minimappa", "", mmToggle], ["cliphist", "Modifica: incolla dalla cronologia degli appunti…", "Ctrl+Shift+V", clipHistory], ["fmtsel", "Formatta la selezione (server dei linguaggi)", "", formatSelection],
  ["macrorec", "Macro: registra", "", macroStart], ["macrostop", "Macro: ferma la registrazione", "", macroStop], ["macroplay", "Macro: riproduci l'ultima", "Ctrl+Shift+M", () => macroPlay(MAC.last, 1)], ["macrodlg", "Macro: gestisci/salvate…", "", macroDialog],
  ["colmode", "Modifica: modalità colonna (Alt+Maiusc+frecce, Alt+trascina)", "", () => { const a = edTa(); if (a && !foldGuard()) colStart(a); }],
  ["godef", "Vai alla definizione", "F12", () => goDefinition(false)], ["goimpl", "Vai all'implementazione", "Ctrl+Alt+B", goImplementation], ["symproj", "Cerca simbolo nel progetto…", "Ctrl+Alt+O", symProject], ["typehier", "Gerarchia del tipo (classi base e derivate)", "Ctrl+Shift+H", typeHierarchy], ["callhier", "Gerarchia delle chiamate (server dei linguaggi)", "Ctrl+Alt+H", callHierarchy], ["crumbs", "Vista: mostra/nascondi il percorso nel codice (breadcrumbs)", "", crumbsToggle], ["tplins", "Inserisci modello di codice…", "Ctrl+Alt+J", tplPick], ["tplmgr", "Modelli di codice (live templates)…", "", () => tplDialog()], ["fmtsave", "Formatta al salvataggio: accendi/spegni", "", () => { setSetting("fmtOnSave", !SET().fmtOnSave); toast(SET().fmtOnSave ? "Formatta al salvataggio: acceso (usa il formatter reale del linguaggio)." : "Formatta al salvataggio: spento."); }], ["dbgsetvar", "Debug: cambia il valore di una variabile…", "", () => dbgSetVar()], ["godecl", "Vai alla dichiarazione", "Ctrl+F12", () => goDefinition(true)], ["navback", "Vai: posizione precedente", "Alt+ArrowLeft", () => navJump(-1)], ["navfwd", "Vai: posizione successiva", "Alt+ArrowRight", () => navJump(1)], ["hover", "Informazioni sul simbolo (server dei linguaggi)", "Ctrl+Alt+I", lspHover], ["lspstop", "Server dei linguaggi: ferma tutti", "", async () => { await call("lsp_stop"); LSP.ok = {}; toast("Server dei linguaggi fermati."); }], ["refs", "Trova tutti i riferimenti", "Shift+F12", findReferences], ["renamesym", "Rinomina simbolo…", "Ctrl+Alt+R", renameSymbol],
  ["quickfix", "Correzioni rapide…", "Ctrl+.", quickFixMenu], ["lspactions", "Azioni del server dei linguaggi (LSP)…", "", lspCodeActions], ["lsporganize", "Organizza gli import con il server dei linguaggi (LSP)", "", lspOrganizeImports], ["lspservers", "Server dei linguaggi (LSP): elenco, stato e installazione…", "", lspServersDialog], ["smart", "Correttore: controlla il file aperto", "", () => smartCheck(curTab(), true)], ["smartall", "Correttore: correggi tutto (correzioni sicure)…", "", smartFixAll], ["smartlive", "Correttore mentre scrivi: accendi/spegni", "", smartToggle], ["visual", "Debugger visuale: passo passo avanti e indietro (Python)…", "", visualDebug], ["flowview", "Diagramma di flusso del file", "", () => showRight(true, "flow")], ["diag", "Controlla il file (diagnostica)", "", () => diagRun(false)], ["problems", "Vista: problemi", "", () => showRight(true, "prob")],
  ["tests", "Vista: Test Explorer", "", () => { showRight(true, "test"); if (!TST.items.length && !TST.busy) testDiscover(); }], ["testall", "Test: cerca ed esegui", "", () => { showRight(true, "test"); testDiscover(); }],
  ["wsadd", "Workspace: aggiungi cartella…", "", wsAddFolder], ["wsrm", "Workspace: togli cartella…", "", wsRemoveFolder], ["projset", "Progetto: impostazioni…", "", projectSettings],
  ["profnew", "Profilo: nuovo da modello…", "", profileNewFromTemplate], ["reopen", "Schede: riapri l'ultima chiusa", "Ctrl+Shift+T", reopenClosed], ["closeall", "Schede: chiudi tutte", "", closeAllTabs], ["closeoth", "Schede: chiudi le altre", "", () => { const t = curTab(); if (t) closeOthers(t); }],
  ["help", "Aiuto: scorciatoie e limiti noti", "", helpDialog], ["manual", "Aiuto: manuale di LoneCode", "F1", () => manualDialog()],
  ["docfn", "Documentazione: documenta la funzione sotto il cursore", "Ctrl+Alt+D", docFunction], ["docproj", "Documentazione: genera la documentazione del progetto…", "", docProject], ["docreadme", "Documentazione: crea README.md del progetto", "", docReadme]
];
let KEYMAP = {};
function keyStr(e) {
  const k = e.key; if (["Control", "Shift", "Alt", "Meta"].includes(k)) return "";
  let n = k.length === 1 ? k.toUpperCase() : k; if (n === " ") n = "Space";
  if ((e.ctrlKey || e.altKey || e.metaKey) && e.code) { const M = {BracketLeft: "[", BracketRight: "]", Backslash: "\\", Period: ".", Backquote: "`", Slash: "/", Comma: ","}; if (M[e.code]) n = M[e.code]; }
  return (e.ctrlKey || e.metaKey ? "Ctrl+" : "") + (e.altKey ? "Alt+" : "") + (e.shiftKey && (k.length > 1 || e.ctrlKey || e.altKey) ? "Shift+" : "") + n;
}
const keyOf = (c) => { const u = USERKEYS(); return Object.prototype.hasOwnProperty.call(u, c[0]) ? u[c[0]] : c[2]; };
function buildKeymap() { KEYMAP = {}; CMDS.forEach((c) => { const k = keyOf(c); if (k) KEYMAP[k] = c; }); }
document.addEventListener("keydown", (e) => {
  if (!$("modal").hidden) return;
  const c = KEYMAP[keyStr(e)]; if (!c) return;
  if (e.target && (e.target.id === "tinp" || e.target.id === "cwd") && !/^(F\d+|Ctrl\+Shift\+P|Ctrl\+,|Ctrl\+`)$/.test(keyStr(e))) return;
  e.preventDefault(); e.stopPropagation(); c[3]();
}, true);

async function paletteOpen() {
  const q = txt("Scrivi un comando…"), list = el("div", {className: "plist"});
  let items = [], sel = 0;
  const draw = () => {
    const n = q.value.trim().toLowerCase();
    items = CMDS.filter((c) => !n || c[1].toLowerCase().includes(n) || n.split(/\s+/).every((w) => c[1].toLowerCase().includes(w)));
    sel = Math.min(sel, Math.max(0, items.length - 1)); list.textContent = "";
    items.forEach((c, i) => list.appendChild(el("div", {className: i === sel ? "on" : "", onclick: () => closeModal && closeModal(c)}, [el("span", {textContent: c[1]}), el("small", {textContent: keyOf(c)})])));
    const on = list.querySelector(".on"); if (on) on.scrollIntoView({block: "nearest"});
  };
  q.oninput = () => { sel = 0; draw(); };
  q.onkeydown = (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(items.length - 1, sel + 1); draw(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(0, sel - 1); draw(); }
    else if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); if (items[sel] && closeModal) closeModal(items[sel]); }
  };
  draw();
  const p = dialog("Palette dei comandi", [q, list], [], {wide: true}); q.focus();
  const c = await p; if (c) setTimeout(() => c[3](), 0);
}
async function settingsDialog() {
  const S = SET(), body = [];
  const num = (k, label, min, max, step) => { const i = el("input", {type: "number", min, max, step: step || 1, value: S[k]}); i.onchange = () => { const v = parseFloat(i.value); if (v >= min && v <= max) setSetting(k, v); else i.value = SET()[k]; }; return el("label", {className: "fld"}, [label, i]); };
  const bool = (k, label) => { const [i, l] = chk(label); i.checked = !!S[k]; i.onchange = () => setSetting(k, i.checked); return l; };
  const text = (k, label, ph) => { const i = txt(ph || "", S[k] || ""); i.onchange = () => setSetting(k, i.value.trim()); return el("label", {className: "fld"}, [label, i]); };
  const link = (label, fn) => el("button", {className: "btn sm", textContent: label, onclick: () => { closeModal && closeModal(null); setTimeout(fn, 0); }});
  const sections = [];
  const section = (title, items) => { const sec = el("div", {className: "setsec"}, [el("div", {className: "grp", textContent: title, style: "color:var(--silver);font-weight:600;margin-top:8px"})].concat(items)); sections.push(sec); body.push(sec); return sec; };
  const search = txt("Cerca un'impostazione o un comando…");
  body.push(search);
  const profSel = el("select", {}, Object.keys(PROF.list).map((n) => el("option", {value: n, textContent: n}))); profSel.value = PROF.active;
  profSel.onchange = () => { PROF.active = profSel.value; saveProfiles(); applySettings(); settingsDialog(); };
  const acc = el("div", {className: "note", textContent: "Account rilevato: …"});
  callJ("account").then((a) => { acc.textContent = "Account rilevato dal sistema: " + a.display + (a.login !== a.display ? " (accesso: " + a.login + ")" : "") + " · cartella personale: " + a.home + " · le informazioni restano su questo computer."; }).catch(() => { acc.textContent = "Account non rilevabile."; });
  section("Profilo", [el("div", {className: "row"}, [el("label", {className: "fld", style: "flex:1"}, ["Profilo attivo (impostazioni e scorciatoie separate)", profSel]),
    el("button", {className: "btn sm", textContent: "Nuovo", onclick: async () => { const n = await askText("Nuovo profilo", "Nome", ""); if (n && !PROF.list[n]) { PROF.list[n] = {settings: JSON.parse(JSON.stringify(PROF.list[PROF.active].settings)), keys: JSON.parse(JSON.stringify(USERKEYS()))}; PROF.active = n; saveProfiles(); applySettings(); settingsDialog(); } }}),
    el("button", {className: "btn sm", textContent: "Da modello…", onclick: profileNewFromTemplate}), el("button", {className: "btn sm", textContent: "Rinomina", onclick: profileRename}), el("button", {className: "btn sm danger", textContent: "Elimina", onclick: profileDelete})]), acc]);
  section("Editor", [num("fontSize", "Dimensione del testo (8–32)", 8, 32, 0.5), num("tab", "Larghezza del tab (1–8 spazi)", 1, 8),
    bool("lineNums", "Numeri di riga"), bool("minimap", "Minimappa a destra dell'editor"), bool("autoIndent", "Rientro automatico"), bool("autoClose", "Chiudi da solo parentesi e virgolette"), bool("suggest", "Suggerimenti mentre scrivi"), bool("occ", "Evidenzia le altre occorrenze della parola"), bool("bracket", "Evidenzia la parentesi corrispondente"),
    bool("showWs", "Mostra spazi (·), tabulazioni (→) e a capo (↵)"),
    bool("breadcrumbs", "Percorso nel codice sopra l'editor (progetto › file › classe › metodo)"), bool("liveTemplatesOn", "Modelli di codice: abbreviazione + Tab"),
    bool("fmtOnSave", "Formatta al salvataggio (Ctrl+S) con il formatter reale del linguaggio"), text("fmtOnSaveExts", "Formatta al salvataggio solo questi tipi di file (vuoto = tutti quelli con un formatter)", "es. py, rs, go, js"),
    el("div", {className: "row"}, [link("Modelli di codice…", () => tplDialog())]),
    (() => { const sel = el("select", {}, [["off", "Spento (si salva solo con Ctrl+S)"], ["delay", "Dopo alcuni secondi senza modifiche"], ["blur", "Quando passi a un'altra finestra"]].map(([v, l]) => el("option", {value: v, textContent: l}))); sel.value = S.autoSave || "off"; sel.onchange = () => setSetting("autoSave", sel.value); return el("label", {className: "fld"}, ["Salvataggio automatico", sel]); })(),
    num("autoSaveSecs", "Secondi senza modifiche prima del salvataggio automatico (5–600)", 5, 600),
    el("div", {className: "note", textContent: "Zoom: Ctrl++ / Ctrl+- / Ctrl+0 o Ctrl+rotellina sull'editor. Il salvataggio automatico non sovrascrive mai un file cambiato da un altro programma."})]);
  const thSel = el("select", {}, Object.keys(THEMES).map((n) => el("option", {value: n, textContent: n}))); thSel.value = S.theme || "Scuro (predefinito)"; thSel.onchange = () => setSetting("theme", thSel.value);
  section("Aspetto", [el("label", {className: "fld"}, ["Tema (tutti scuri, stesso design)", thSel])]);
  section("Esecuzione", [num("runSecs", "Tempo massimo di «Esegui» e dei test in secondi (0 = nessun limite)", 0, 3600),
    el("div", {className: "row"}, [link("Configurazione del file aperto…", runConfigDialog), link("Cronologia delle esecuzioni…", runHistoryDialog)]),
    el("div", {className: "note", textContent: "Argomenti, cartella e variabili si impostano per singolo file e restano salvati nel progetto."})]);
  section("Catalogo linguaggi e compilatori", [el("div", {className: "row"}, [link("Catalogo linguaggi", () => openTool("cat")), link("Compilatori e interpreti…", compilersDialog), link("Installa compilatori…", () => compilersInstallDialog(false))]),
    el("div", {className: "note", textContent: "Il Catalogo mostra quali compilatori e interpreti sono installati (✓ = trovato nel PATH). LoneCode non installa nulla da solo."})]);
  section("Modalità di utilizzo", [el("div", {className: "row"}, [el("span", {textContent: "Adesso: " + MODES[modeNow()].label}), link("Cambia modalità…", modeDialog), link("Primi passi", guideDialog)]), bool("explainErrors", "Spiega gli errori in italiano anche in modalità Developer"), bool("smartOff", "Correttore: non controllare mentre scrivo (solo con «Controlla il file»)"),
    el("div", {className: "note", textContent: "Developer: tutto. Education: tutto + spiegazioni ed esempi. Beginner: interfaccia semplificata con guida e suggerimenti."})]);
  section("Comportamento generale", [bool("reopenLast", "All'avvio riapri l'ultima cartella di lavoro"), bool("restoreTabs", "All'avvio riapri le schede della sessione precedente"),
    text("defaultDir", "Cartella di lavoro predefinita (vuoto = cartella personale)", "es. C:\\Users\\Nome\\Progetti"),
    el("div", {className: "note", textContent: "Le bozze non salvate vengono comunque recuperate dopo una chiusura imprevista. Il salvataggio automatico si sceglie nella sezione dell'editor (spento, dopo alcuni secondi o quando cambi finestra)."})]);
  section("Aggiornamenti", [el("div", {className: "row"}, [el("span", {textContent: "Versione installata: LoneCode v." + (APP_TITLE.split("v.")[1] || "")}), link("Aggiornamenti…", updateDialog)])]);
  const box = el("div", {className: "plist", style: "max-height:30vh"});
  const kq = txt("Cerca un comando o una combinazione…");
  const drawKeys = () => {
    box.textContent = ""; const n = (kq.value + " " + search.value).trim().toLowerCase();
    const dup = {}; CMDS.forEach((c) => { const k = keyOf(c); if (k) dup[k] = (dup[k] || 0) + 1; });
    CMDS.filter((c) => !n || n.split(/\s+/).every((w) => (c[1] + " " + (keyOf(c) || "")).toLowerCase().includes(w))).forEach((c) => {
      const k = el("small", {textContent: keyOf(c) || "—", style: dup[keyOf(c)] > 1 ? "color:var(--err2)" : ""});
      const row = el("div", {}, [el("span", {textContent: c[1]}), el("span", {}, [k,
        el("button", {className: "btn sm", textContent: "Cambia", style: "margin-left:8px", onclick: () => {
          k.textContent = "premi i tasti…";
          const h = (e) => { e.preventDefault(); e.stopPropagation(); const s = keyStr(e); if (!s) return; document.removeEventListener("keydown", h, true);
            if (s === "Escape") { k.textContent = keyOf(c) || "—"; return; }
            const clash = CMDS.find((x) => x !== c && keyOf(x) === s);
            if (clash) { toast("«" + s + "» è già usato da «" + clash[1] + "»: scegline un'altra o cambia prima quella."); k.textContent = keyOf(c) || "—"; return; }
            PROF.list[PROF.active].keys[c[0]] = s; saveProfiles(); buildKeymap(); drawKeys(); };
          document.addEventListener("keydown", h, true); }}),
        el("button", {className: "btn sm", textContent: "↺", title: "Ripristina la scorciatoia originale", style: "margin-left:4px", onclick: () => {
          const orig = c[2] || ""; const clash = orig && CMDS.find((x) => x !== c && keyOf(x) === orig);
          if (clash) { toast("La combinazione originale «" + orig + "» ora è usata da «" + clash[1] + "»: cambia prima quella."); return; }
          delete PROF.list[PROF.active].keys[c[0]]; saveProfiles(); buildKeymap(); drawKeys(); }})])]);
      box.appendChild(row);
    });
  };
  kq.oninput = drawKeys;
  const keysSec = section("Scorciatoie da tastiera", [kq, box, el("div", {className: "row"}, [el("button", {className: "btn sm danger", textContent: "Ripristina tutte le predefinite", onclick: async () => {
    if (!(await confirmBox("Ripristinare le scorciatoie?", "Tutte le combinazioni del profilo «" + PROF.active + "» tornano quelle originali di LoneCode.", "Ripristina", true))) return;
    PROF.list[PROF.active].keys = {}; saveProfiles(); buildKeymap(); settingsDialog(); }})])]);
  void keysSec;
  drawKeys();
  search.oninput = () => {
    const n = search.value.trim().toLowerCase();
    sections.forEach((sec) => {
      const kids = [...sec.children].slice(1); let any = false;
      kids.forEach((k) => { const hit = !n || k.textContent.toLowerCase().includes(n) || sec.firstChild.textContent.toLowerCase().includes(n); if (k !== box && k !== kq) k.style.display = hit ? "" : "none"; any = any || hit; });
      sec.style.display = any || sec.contains(box) ? "" : "none";
    });
    drawKeys();
  };
  body.push(el("div", {className: "note", textContent: "Le impostazioni si salvano da sole nella cartella di LoneCode (%APPDATA%\\LoneCode su Windows) e restano dopo il riavvio. Nessun dato esce dal tuo computer."}));
  await dialog("Impostazioni", body, [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
  setTimeout(() => search.focus(), 0);
}
// Apre i file ricevuti da Windows (avvio o secondo doppio clic). Mai eseguiti:
// si aprono solo nell'editor; un file già aperto con modifiche resta com'è.
let STARTUP_BUSY = false;
async function openStartupFiles() {
  // con una finestra di dialogo aperta si aspetta: non va chiusa sotto le mani dell'utente
  if (STARTUP_BUSY || !$("modal").hidden) return; STARTUP_BUSY = true;
  try {
    const sf = await callJ("startup_files");
    if (sf.compilers) COMP_WANTED = true;   // avviato dall'installatore con «installa i compilatori»
    const failed = [], opened = [];
    for (const f of sf.files) {
      if (f.dir) { if (!tabs.some(isDirty) || await confirmBox("Cambiare cartella?", "Windows chiede di aprire la cartella «" + f.path + "». Le schede con modifiche non salvate restano aperte.", "Apri cartella")) await setCwd(f.path); continue; }
      const o = {quiet: true};
      if (await openFile(f.path, null, o)) opened.push(baseName(f.path)); else failed.push(f.path + ": " + (o.error || "non apribile"));
    }
    const bad = sf.rejected.concat(failed);
    if (bad.length) showMsg("Da Windows sono arrivati file che non posso aprire:\n\n" + bad.join("\n") + (opened.length ? "\n\nAperti: " + opened.join(", ") : "") + "\n\nNessun file viene eseguito: LoneCode apre solo file di testo nell'editor.");
    else if (opened.length) toast("Aperto da Windows: " + opened.join(", "));
  } catch (e) { /* niente da aprire */ }
  STARTUP_BUSY = false;
  if (COMP_WANTED && BOOT_DONE && $("modal").hidden) { COMP_WANTED = false; compilersInstallDialog(true); }
}
async function newProjectDialog() {
  const parent = txt("Cartella in cui crearlo", SET().defaultDir || (cwd ? dirOf(cwd) : "")), name = txt("Nome del progetto");
  const tpl = el("select", {}, Object.keys(PROJECT_TEMPLATES).map((k) => el("option", {value: k, textContent: k})));
  const v = await dialog("Nuovo progetto", [labelOf("Dove", parent), labelOf("Nome", name), labelOf("Modello", tpl), el("div", {className: "note", textContent: "Crea una cartella nuova (mai sovrascritta se esiste già) e la apre come cartella di lavoro. Le impostazioni del progetto (configurazioni di esecuzione, breakpoint) restano in .lonecode/project.json."})],
    [{label: "Annulla", value: null}, {label: "Crea", cls: "primary", value: true, check: async () => { if (!parent.value.trim() || !/^[^\\/:*?"<>|]+$/.test(name.value.trim())) { toast("Servono la cartella e un nome valido (senza \\ / : * ? \" < > |)."); return false; } return true; }}]);
  if (!v) return;
  if (tabs.some(isDirty) && !(await confirmBox("Modifiche non salvate", "Ci sono file con modifiche non salvate. Restano aperti nelle schede: salvali quando vuoi.", "Continua"))) return;
  const dir = join(parent.value.trim(), name.value.trim());
  try {
    await call("create", {dir: parent.value.trim(), name: name.value.trim(), kind: "dir"});
    await setCwd(dir);
    await call("proj_set", {dir, name: "project", data: JSON.stringify({name: name.value.trim(), created: Date.now(), template: tpl.value})});
    const first = await writeTemplate(dir, PROJECT_TEMPLATES[tpl.value] || {});
    if (first) await openFile(first);
    toast("Progetto «" + name.value.trim() + "» creato" + (first ? " dal modello «" + tpl.value + "»" : "") + "."); renderSide();
  } catch (e) { showMsg(e.message); }
}
// Diagnostica locale: errori interni dell'interfaccia e stato dei componenti. Niente esce dal PC.
const DIAG_ERRS = [];
window.addEventListener("error", (e) => { DIAG_ERRS.push(new Date().toLocaleTimeString() + " " + (e.message || "errore") + (e.lineno ? " (riga " + e.lineno + ")" : "")); if (DIAG_ERRS.length > 50) DIAG_ERRS.shift(); });
window.addEventListener("unhandledrejection", (e) => { DIAG_ERRS.push(new Date().toLocaleTimeString() + " operazione non riuscita: " + String((e.reason && e.reason.message) || e.reason).slice(0, 200)); if (DIAG_ERRS.length > 50) DIAG_ERRS.shift(); });
async function diagInfoDialog() {
  let d = null; try { d = await callJ("diag_info"); } catch (e) { d = {error: e.message}; }
  const lines = [];
  if (d.error) lines.push("Programma non raggiungibile: " + d.error);
  else {
    lines.push("LoneCode v." + d.version + " · " + d.os + " · modalità " + (d.portable ? "portatile (portable.txt)" : "normale") + " · cartella impostazioni: " + d.config);
    lines.push("Processi avviati da LoneCode in esecuzione: " + d.running + " (registrati: " + d.procs + ")");
    lines.push("Server dei linguaggi attivi: " + d.lsp);
    lines.push("Cartelle temporanee di esecuzione presenti: " + d.temp + (d.cleaned ? " (eliminate all'avvio " + d.cleaned + " rimaste da sessioni precedenti)" : ""));
    lines.push("Registro sicurezza: " + d.seclog + " eventi" + (d.seclog_ok ? " (catena integra)" : " (ATTENZIONE: catena non valida)"));
  }
  lines.push("Schede aperte: " + tabs.length + " · processi nell'interfaccia: " + PR.list.length + " (in esecuzione " + PR.list.filter((p) => p.running).length + ")");
  // prestazioni: misure vere di questa sessione
  const st = (k) => { const v = PERF[k]; if (!v.length) return "nessuna misura"; const avg = v.reduce((x, y) => x + y, 0) / v.length; return "media " + avg.toFixed(1) + " ms, peggiore " + Math.max(...v).toFixed(1) + " ms (ultime " + v.length + ")"; };
  let pf = null; try { pf = await callJ("perf_info"); } catch (e) { /* vecchio server */ }
  lines.push("", "Prestazioni:");
  lines.push("  Disegno dell'editor: " + st("paint"));
  lines.push("  Reazione a un tasto (parte di LoneCode): " + st("input"));
  const t = curTab(); if (t) { const w = viewWin(t); lines.push("  File aperto: " + lineCount(t.text) + " righe, " + (t.text.length / 1024).toFixed(0) + " KB" + (w.all ? " (disegnato tutto)" : " (disegnate solo le righe vicine allo schermo: " + (w.r1 - w.r0) + ")")); }
  if (performance.memory) lines.push("  Memoria dell'interfaccia (JavaScript): " + (performance.memory.usedJSHeapSize / 1048576).toFixed(1) + " MB");
  if (pf) {
    lines.push("  Programma: attivo da " + Math.round(pf.uptime_s / 60) + " min · memoria " + (pf.rss_kb ? (pf.rss_kb / 1024).toFixed(1) + " MB" : "non disponibile") + " · richieste " + pf.requests + ", tempo medio " + pf.avg_ms.toFixed(1) + " ms");
    if (pf.slow.length) lines.push("  Richieste più lente: " + pf.slow.slice(0, 6).map(([n, ms]) => n + " " + Math.round(ms) + " ms").join(", "));
  }
  lines.push("", "Errori interni dell'interfaccia in questa sessione: " + (DIAG_ERRS.length || "nessuno"));
  DIAG_ERRS.forEach((x) => lines.push("  " + x));
  return showText("Diagnostica interna", lines.join("\n") + "\n\nQueste informazioni restano su questo computer: puoi copiarle se vuoi chiedere aiuto.");
}
function helpDialog() {
  const lines = CMDS.filter((c) => keyOf(c)).map((c) => (keyOf(c) + "          ").slice(0, 16) + c[1]).join("\n");
  return showText("Aiuto: scorciatoie", lines + "\n\nLimiti noti:\n• Il terminale non è un vero PTY: programmi a schermo intero (vim, top) non funzionano; alcuni prompt C senza a-capo possono comparire in ritardo.\n• Il debugger integrato funziona con Python (pdb), JavaScript (Node.js) e con C, C++ e Rust (gdb).\n• Le estensioni vengono elencate e il loro manifesto verificato, ma non vengono eseguite (manca ancora un ambiente isolato per eseguirle).\n• Colori: analisi semplificata, non un parser completo.\n• Selezione a colonna vera: non disponibile (c'è «Inserisci in colonna»).");
}

/* ---------- barra di stato: codifica e fine riga ---------- */
async function pickMeta(kind) {
  const t = curTab(); if (!t) return;
  const opts = kind === "enc" ? ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE", "Latin-1"] : ["LF", "CRLF", "CR"];
  const sel = el("select", {}, opts.map((o) => el("option", {value: o, textContent: o}))); sel.value = kind === "enc" ? t.enc : t.eol;
  const v = await dialog(kind === "enc" ? "Codifica di salvataggio" : "Fine riga di salvataggio", [el("label", {className: "fld"}, ["Scegli", sel]), el("div", {className: "note", textContent: "Il testo nell'editor non cambia: cambia come viene scritto sul disco al prossimo salvataggio."})], [{label: "Annulla", value: null}, {label: "OK", cls: "primary", value: true}]);
  if (!v) return;
  if (kind === "enc") t.enc = sel.value; else t.eol = sel.value;
  t.metaDirty = true; renderTabs(); status();
}
["senc", "seol"].forEach((id) => { const e = $(id), k = id === "senc" ? "enc" : "eol"; e.onclick = () => pickMeta(k); e.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); pickMeta(k); } }; });
$("gitb").onclick = () => openTool("git");
$("rtog").onclick = () => showRight($("rside").hidden);

/* ---------- collegamenti dei pulsanti ---------- */
$("save").onclick = save; $("run").onclick = runCurrent; $("pal").onclick = paletteOpen;
$("nf").onclick = () => newItem("file"); $("nd").onclick = () => newItem("dir"); $("rn").onclick = renameCurrent; $("clr").onclick = clearCode; $("opn").onclick = openDialog;
$("go").onclick = () => setCwd($("cwd").value.trim()); $("cwd").onkeydown = (e) => { if (e.key === "Enter") setCwd($("cwd").value.trim()); };
$("fq").oninput = () => { findCount(); }; $("fcs").onchange = findCount; $("fww").onchange = findCount; $("fre").onchange = findCount;
$("fq").onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); findStep(e.shiftKey ? -1 : 1); } else if (e.key === "Escape") closeFind(); };
$("fr").onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); findReplaceOne(); } else if (e.key === "Escape") closeFind(); };
$("fprev").onclick = () => findStep(-1); $("fnext").onclick = () => findStep(1); $("frep").onclick = findReplaceOne; $("fall").onclick = findReplaceAll; $("fclose").onclick = closeFind;
$("tsend").onclick = sendInput;
$("tinp").onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); sendInput(); } else if (e.key === "d" && e.ctrlKey) { e.preventDefault(); const p = procOf(PR.sel); if (p && p.running) api("proc_eof", {id: p.id}); } else if (e.key === "c" && e.ctrlKey && !window.getSelection().toString()) { e.preventDefault(); const p = procOf(PR.sel); if (p && p.running) stopProc(p); } };
$("gut").onclick = (e) => { const t = curTab(); if (!t || e.target.classList.contains("fold")) return; const y = e.clientY - $("gut").getBoundingClientRect().top + $("gut").scrollTop - E.padT; const row = Math.max(0, Math.min(Math.floor(y / E.lh), (t.vmap ? t.vmap.length : t.text.split("\n").length) - 1)); toggleBp(t.vmap ? t.vmap[row] : row + 1); };
$("gut").onwheel = (e) => { const a = edTa(); if (a) a.scrollTop += e.deltaY; };
window.addEventListener("resize", () => { measure(); syncScroll(); });
/* chiusura senza domande (es. per lasciare lavorare l'installatore dell'aggiornamento) */
async function quitNow(msg) { alive = false; try { await api("quit"); } catch (e) { /* già chiuso */ } document.body.textContent = msg || "LoneCode è stato chiuso."; }
$("quit").onclick = async () => {
  const d = tabs.filter(isDirty);
  if (d.length && !(await confirmBox("Uscire?", "Ci sono file con modifiche non salvate (" + d.map((t) => baseName(t.path)).join(", ") + "). Le bozze restano recuperabili al prossimo avvio.\n\nUscire comunque?", "Esci", true))) return;
  if (PR.list.some((p) => p.running) && !(await confirmBox("Programmi in esecuzione", "Uscendo fermo i programmi ancora in esecuzione.", "Esci e ferma", true))) return;
  alive = false; try { await api("quit"); } catch (e) { /* già chiuso */ }
  document.body.innerHTML = "<div style='height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;color:#c9ccd3;font:16px Segoe UI,sans-serif'><img src='/logo.png' width=110><b style='letter-spacing:.08em'>LoneCode</b><span>LoneCode è stato chiuso. Puoi chiudere questa scheda.</span></div>";
};
setInterval(async () => {
  if (!alive) return;
  try { await api("ping"); $("conn").textContent = "connesso"; $("conn").style.color = ""; }
  catch (e) { $("conn").textContent = "programma chiuso"; $("conn").style.color = "var(--err2)"; }
}, 5000);

/* ---------- avvio: impostazioni, area di lavoro, recupero bozze ---------- */
async function recoverDrafts() {
  let ds = []; try { ds = await callJ("draft_list"); } catch (e) { return; }
  ds = ds.filter((d) => !tabs.some((t) => t.path === d.path && t.text === d.content));
  if (!ds.length) return;
  const v = await dialog("Recupero dopo una chiusura improvvisa", [el("p", {textContent: "Ho trovato modifiche non salvate di una sessione precedente:"}), el("div", {className: "plist"}, ds.map((d) => el("div", {}, [el("span", {textContent: d.path}), el("small", {textContent: d.ms ? fmtTime(d.ms) : ""})]))), el("p", {className: "note", textContent: "«Recupera» le apre come modifiche non salvate (il file sul disco non cambia finché non salvi)."})],
    [{label: "Scarta", cls: "danger", value: "x"}, {label: "Più tardi", value: null}, {label: "Recupera", cls: "primary", value: "r"}], {wide: true});
  if (v === "x") { for (const d of ds) await api("draft_clear", {path: d.path}); }
  else if (v === "r") { for (const d of ds) { const t = await openFile(d.path, 0, {draft: d.content}); if (t) { t.text = d.content; renderTabs(); schedulePaint(); } } }
}
(async () => {
  renderTabs(); buildTabs(); renderPTabs(); renderOut(); showTerm(false); measure();
  try {
    await api("ping");
    await loadProfiles(); applyTheme(); await loadRecent(); await loadCatalog(); await loadLogo(); await wsLoad();
    const h = await api("home");
    let ws = null; try { ws = await callJ("cfg_get", {name: "workspace"}); } catch (e) { /* niente */ }
    const S0 = SET(), start = S0.reopenLast && ws && ws.cwd ? ws.cwd : (S0.defaultDir || h.text);
    await setCwd(start) || await setCwd(h.text);
    if (S0.restoreTabs && S0.reopenLast && ws && Array.isArray(ws.files)) { for (const f of ws.files.slice(0, 20)) await openFile(f); const i = tabs.findIndex((t) => t.path === ws.cur); if (i >= 0) activate(i); }
    buildForm(); renderSide(); renderRight(); loadTasks();
    await openStartupFiles();   // file passati all'avvio («Apri con», doppio clic)
    setInterval(openStartupFiles, 1500);   // file inviati in seguito da un altro avvio (una sola finestra)
    await greet();   // per ultimo: l'apertura della cartella non deve coprire il saluto
    await recoverDrafts();
    try { const u = await callJ("update_info"); if (u.message && u.phase === "idle") toast(u.message); } catch (e) { /* niente */ }
    updateAutoCheck();   // solo se l'utente l'ha attivato (default spento)
    updateNews();   // novità della versione appena installata (una volta)
    setTimeout(() => { BOOT_DONE = true; }, 2500);   // poi può aprirsi «Installa compilatori» (se chiesto dall'installatore)
  } catch (e) { setMsg("Non riesco a parlare con il programma. Riaprilo."); }
})();
</script>
</body>
</html>
