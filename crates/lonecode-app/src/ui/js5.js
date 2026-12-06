
/* ===================== LoneCode: test, diagnostica, debug esteso, workspace, profili, schede, tema ===================== */
const IS_WIN = /Win/i.test(navigator.platform || "");
const PY = IS_WIN ? "python" : "python3";
const q = (p) => (/[\s"]/.test(p) ? '"' + p.replace(/"/g, "") + '"' : p);

/* esegue un comando reale e restituisce l'output completo (visibile nel terminale oppure nascosto) */
async function runCapture(cmd, o) {
  o = o || {};
  const info = await callJ("task_start", {dir: o.dir || cwd, cmd, name: o.name || "", confirm: "1", secs: String(o.secs != null ? o.secs : (SET().runSecs || 0))});
  const p = addProc(info, {hidden: !!o.hidden});
  return new Promise((res) => { p.onDone = (r) => res({text: p.chunks.filter((c) => c[0] !== 3).map((c) => c[1]).join(""), exit: r.exit, stopped: r.stopped, timed: r.timed_out}); });
}
const stripAnsi = (s) => s.replace(/\x1b\[[0-9;]*[A-Za-z]/g, "");

/* ---------- diagnostica: usa i controlli reali del linguaggio ---------- */
const PROB = {list: [], running: false, note: "", tool: "", extra: [], resolved: [], fSev: "all", fSrc: "all"};
// Problemi da Esegui e Test: sostituiscono quelli della stessa origine per lo stesso file;
// quelli che spariscono vengono mostrati come «risolti» (l'ultima verifica non li trova più).
function probSet(src, file, items) {
  const prev = PROB.extra.filter((p) => p.src === src && (file === "*" || p.path === file));
  PROB.extra = PROB.extra.filter((p) => !(p.src === src && (file === "*" || p.path === file))).concat(items.map((p) => Object.assign({fixes: []}, p, {src})));
  const keys = new Set(items.map((p) => p.path + "|" + p.msg));
  prev.filter((p) => !keys.has(p.path + "|" + p.msg)).forEach((p) => PROB.resolved.unshift(Object.assign({}, p, {at: Date.now()})));
  PROB.resolved = PROB.resolved.slice(0, 20);
  if (!$("rside").hidden && rtab === "prob") renderRight();
  probRepaint();
}
// Errore di Esegui (output del programma o della compilazione) → problemi con file e riga.
function probFromRun(file, text, ok) {
  const ext = (file.split(".").pop() || "").toLowerCase();
  if (typeof beginnerHint === "function") beginnerHint(ok ? "ok" : "error");
  if (ok) { probSet("Esegui", file, []); return; }
  let items = parseDiag(text, ext, dirOf(file));
  if (ext === "py" && !items.length) {   // traceback: l'ultimo «File …, line N»
    const fr = [...stripAnsi(text).matchAll(/File "(.+?)", line (\d+)/g)].pop(), last = stripAnsi(text).trim().split("\n").pop();
    if (fr) items = [{path: fr[1], line: +fr[2], col: 1, level: "error", msg: last}];
  }
  items = items.filter((p) => p.line > 0).slice(0, 50).map((p) => Object.assign(p, {path: /^([A-Za-z]:)?[\\/]/.test(p.path) ? p.path : join(dirOf(file), p.path), msg: (p.msg || "errore").slice(0, 300)}));
  probSet("Esegui", file, items);
  if (items.length) toast(items.length + (items.length === 1 ? " problema" : " problemi") + " dall'esecuzione: pannello Problemi.");
}
function diagCommand(t) {
  const f = q(t.path);
  return {py: PY + " -m py_compile " + f, js: "node --check " + f, mjs: "node --check " + f, cjs: "node --check " + f, c: "gcc -fsyntax-only " + f, cpp: "g++ -fsyntax-only " + f, cc: "g++ -fsyntax-only " + f,
    sh: "sh -n " + f, php: "php -l " + f, rb: "ruby -c " + f, go: "go vet ./...", rs: "cargo check --message-format=json", lua: "luac -p " + f}[t.ext] || "";
}
function parseDiag(text, ext, base) {
  const out = []; text = stripAnsi(text);
  if (ext === "rs") {
    for (const ln of text.split("\n")) {
      if (!ln.startsWith("{")) continue; let j; try { j = JSON.parse(ln); } catch (e) { continue; }
      if (j.reason !== "compiler-message" || !j.message || !j.message.spans) continue; const m = j.message;
      const sp = m.spans.find((s) => s.is_primary) || m.spans[0]; if (!sp || !m.level || m.level === "failure-note") continue;
      const fixes = []; const walk = (msg) => { (msg.spans || []).forEach((s) => { if (s.suggested_replacement != null && s.suggestion_applicability === "MachineApplicable") fixes.push({file: s.file_name, bs: s.byte_start, be: s.byte_end, rep: s.suggested_replacement}); }); (msg.children || []).forEach(walk); };
      walk(m);
      out.push({path: sp.file_name, line: sp.line_start, col: sp.column_start, level: m.level, msg: m.message, fixes});
    }
    return out;
  }
  if (ext === "py") {
    // il punto più interno del traceback (ultimo «File …, line N») e il messaggio finale
    const t = text.trim(), frames = [...t.matchAll(/File "(.+?)", line (\d+)/g)], last = t.split("\n").pop().trim();
    if (frames.length && /^\w*(?:Error|Exception|Exit)\b|^\w+Error:/.test(last)) { const f = frames[frames.length - 1]; out.push({path: f[1], line: +f[2], col: 1, level: "error", msg: last, fixes: []}); }
    return out;
  }
  const re = /^(.+?):(\d+)(?::(\d+))?:\s*(?:(fatal error|error|warning|note):?\s*)?(.*)$/;
  for (const ln of text.split("\n")) {
    const m = re.exec(ln.trim()); if (!m || /^\w$/.test(m[1])) continue;
    out.push({path: /^([A-Za-z]:)?[\\/]/.test(m[1]) ? m[1] : join(base || cwd, m[1]), line: +m[2], col: +(m[3] || 1), level: (m[4] || "error").replace("fatal ", ""), msg: m[5], fixes: []});
  }
  if (ext === "php") { const m = /(?:Parse|Fatal) error:\s*(.*) in (.+) on line (\d+)/.exec(text); if (m) out.push({path: m[2], line: +m[3], col: 1, level: "error", msg: m[1], fixes: []}); }
  return out;
}
async function diagRun(silent) {
  const t = curTab(); if (!t) { toast("Apri un file."); return; }
  smartCheck(t, false);
  const cmd = diagCommand(t), lspI = await lspInfo(t);
  const hasLsp = !!(lspI && lspI.installed);
  if (!cmd && !hasLsp) { PROB.note = "Per i file «" + (langName(t.ext) || t.ext || "testo") + "» non c'è un controllo del compilatore configurato (disponibili: Python, JS, Rust, Go, C, C++, shell, PHP, Ruby, Lua)" + (SMART_EXT.test(t.path || "") ? ": vedi le segnalazioni del Correttore di LoneCode." : "."); PROB.list = []; showRight(true, "prob"); return; }
  if (isDirty(t) && !(await saveTab(t))) return;
  PROB.running = true; PROB.note = "Controllo in corso…"; PROB.tool = cmd ? cmd.split(" ")[0] : (lspI ? lspI.name : ""); if (!silent) showRight(true, "prob");
  const before = PROB.list.filter((p) => p.path === t.path);
  try {
    PROB.list = []; let note = "";
    if (cmd) {
      const dir = t.ext === "rs" || t.ext === "go" ? cwd : dirOf(t.path);
      const r = await runCapture(cmd, {dir, hidden: true, name: "Diagnostica", secs: 120});
      PROB.list = parseDiag(r.text, t.ext, dir).map((p) => (p.path === t.path || baseName(p.path) === baseName(t.path) ? Object.assign(p, {path: t.path}) : p));
      note = PROB.list.length ? "" : (r.exit === 0 ? "Nessun problema trovato da " + PROB.tool + "." : "Il controllo è finito con codice " + r.exit + " ma non so leggere l'output:\n" + r.text.slice(0, 600));
    }
    /* in più, l'analisi del server dei linguaggi (se installato): stessa lista, con l'origine indicata */
    const ld = hasLsp ? await lspDiag(t, !silent) : null;
    if (ld && ld.items.length) { const seen = new Set(PROB.list.map((p) => p.line + "|" + p.msg)); ld.items.forEach((x) => { if (!seen.has(x.line + "|" + x.msg)) PROB.list.push(x); }); }
    if (ld && ld.error) note += (note ? "\n" : "") + ld.error;
    PROB.note = PROB.list.length ? "" : (note || (ld && ld.published ? "Nessun problema trovato da " + ld.server + "." : "Nessun problema trovato."));
    PROB.list.forEach((p) => { if (!p.src) p.src = PROB.tool || "Diagnostica"; });
    const now = new Set(PROB.list.map((p) => p.msg));
    before.filter((p) => !now.has(p.msg)).forEach((p) => PROB.resolved.unshift(Object.assign({}, p, {at: Date.now()})));
    PROB.resolved = PROB.resolved.slice(0, 20);
  } catch (e) { PROB.list = []; PROB.note = e.message; }
  PROB.running = false; renderRight(); probRepaint();
}
function rProb(b) {
  b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn primary", textContent: "Controlla il file aperto", disabled: PROB.running, onclick: () => diagRun(false)}),
    el("button", {className: "btn sm", textContent: "Svuota", title: "Toglie dall'elenco i problemi di Esegui e Test (non tocca i file)", onclick: () => { PROB.extra = []; PROB.resolved = []; renderRight(); }})]));
  b.appendChild(el("div", {className: "note", textContent: "Raccoglie: Correttore di LoneCode (mentre scrivi), controllo del compilatore/interprete reale, server dei linguaggi (LSP), errori dell'ultima esecuzione (Esegui) e test falliti. Niente viene modificato da solo."}));
  { const [ci, cl] = chk("Correttore mentre scrivi"); ci.checked = smartOn(); ci.onchange = smartToggle; const ct = curTab(), safe = smartItems(ct).filter((p) => p.fix && p.fix.safe).length;
    b.appendChild(el("div", {className: "row"}, [cl].concat(safe ? [el("button", {className: "btn sm", textContent: "Correggi tutto (" + safe + " sicure)…", title: "Applica insieme le correzioni sicure del Correttore, con anteprima", onclick: smartFixAll})] : []))); }
  if (PROB.note) b.appendChild(el("pre", {textContent: PROB.note, style: "white-space:pre-wrap;color:var(--muted);font-size:12px"}));
  const all = PROB.list.concat(PROB.extra);
  const lvl = (p) => (p.level === "error" ? "error" : p.level === "warning" ? "warning" : "info");
  const srcs = [...new Set(all.map((p) => p.src || "Diagnostica"))];
  const sevSel = el("select", {}, [["all", "Tutte le gravità"], ["error", "Errori"], ["warning", "Avvisi"], ["info", "Informazioni"]].map(([v, l]) => el("option", {value: v, textContent: l, selected: PROB.fSev === v})));
  const srcSel = el("select", {}, [el("option", {value: "all", textContent: "Tutte le origini"})].concat(srcs.map((s2) => el("option", {value: s2, textContent: s2, selected: PROB.fSrc === s2}))));
  sevSel.onchange = () => { PROB.fSev = sevSel.value; renderRight(); }; srcSel.onchange = () => { PROB.fSrc = srcSel.value; renderRight(); };
  if (all.length) b.appendChild(el("div", {className: "row"}, [sevSel, srcSel]));
  const shown = all.filter((p) => (PROB.fSev === "all" || lvl(p) === PROB.fSev) && (PROB.fSrc === "all" || (p.src || "Diagnostica") === PROB.fSrc));
  const n = (k) => all.filter((p) => lvl(p) === k).length;
  if (all.length) b.appendChild(el("div", {className: "note", textContent: n("error") + " errori · " + n("warning") + " avvisi · " + n("info") + " informazioni" + (shown.length !== all.length ? " (mostrati " + shown.length + ")" : "")}));
  shown.forEach((p) => {
    const row = el("div", {className: "item", title: p.msg}, [el("span", {textContent: (p.level === "error" ? "✖ " : p.level === "warning" ? "⚠ " : "ℹ ") + baseName(p.path) + ":" + p.line + (p.col ? ":" + p.col : "") + "  " + p.msg.slice(0, 70) + "  · " + (p.src || "Diagnostica"), onclick: () => openProblem(p), style: "flex:1"})]);
    if (p.fixes && p.fixes.length) row.appendChild(el("button", {className: "btn sm", textContent: "Correggi", title: "Applica la correzione proposta dal compilatore (con anteprima)", onclick: () => applyRustFix(p)}));
    if (p.fix) row.appendChild(el("button", {className: "btn sm", textContent: "Correggi", title: p.fix.label + " (con anteprima)", onclick: () => smartApply(p.path, [p.fix], p.fix.label, p.why)}));
    if (p.why) row.appendChild(el("button", {className: "btn sm", textContent: "Perché?", title: p.why, onclick: () => smartWhy(p)}));
    b.appendChild(row);
    const ex = typeof modeExplains === "function" && modeExplains() ? (p.why ? (modeNow() === "beginner" ? p.why : null) : explainError(p.msg)) : null;
    if (ex) b.appendChild(el("div", {className: "note", style: "margin:-2px 0 6px 18px;color:var(--silver)", textContent: "💡 " + ex}));
  });
  if (PROB.resolved.length) {
    const d = el("details", {}, [el("summary", {textContent: "Risolti di recente (" + PROB.resolved.length + ")"})]);
    PROB.resolved.forEach((p) => d.appendChild(el("div", {className: "item", style: "opacity:.6", title: "Non più trovato dall'ultima verifica di " + (p.src || "Diagnostica")}, [el("span", {textContent: "✓ " + baseName(p.path) + ":" + p.line + "  " + p.msg.slice(0, 60) + "  · " + (p.src || "Diagnostica"), onclick: () => openProblem(p)})])));
    b.appendChild(d);
  }
}
async function openProblem(p) {
  const t = await openFile(p.path, p.line);
  if (!t || !p.col || p.col <= 1) return;
  const a = edTa(); if (!a) return;
  const s = a.selectionStart, lineLen = a.selectionEnd - s, c = Math.min(p.col - 1, lineLen);
  a.setSelectionRange(s + c, s + Math.min(lineLen, c + 1));   // evidenzia il punto esatto
}
async function applyRustFix(p) {
  const t = tabs.find((x) => x.path === p.path || baseName(x.path) === baseName(p.path)); if (!t) { toast("Apri il file da correggere."); return; }
  if (isDirty(t) && PROB.dirtyWarn !== t.text) { toast("Il file è cambiato dopo il controllo: rifai «Controlla» prima di correggere."); return; }
  const enc = new TextEncoder(), dec = new TextDecoder(); let bytes = enc.encode(t.text);
  const fixes = p.fixes.filter((f) => f.file === p.path || baseName(f.file) === baseName(t.path)).sort((a, c) => c.bs - a.bs);
  if (!fixes.length) { toast("La correzione riguarda un altro file."); return; }
  for (const f of fixes) { if (f.be > bytes.length) { toast("La correzione non corrisponde più al testo: rifai il controllo."); return; } const r = enc.encode(f.rep); const nb = new Uint8Array(bytes.length - (f.be - f.bs) + r.length); nb.set(bytes.subarray(0, f.bs)); nb.set(r, f.bs); nb.set(bytes.subarray(f.be), f.bs + r.length); bytes = nb; }
  await applyEdit(t, dec.decode(bytes), "Correzione del compilatore", p.msg);
}
async function rustFixes(t) {
  if (t.ext !== "rs") { toast("Le correzioni del compilatore sono disponibili per i file Rust (.rs, tramite cargo)."); return; }
  if (isDirty(t) && !(await saveTab(t))) return;
  PROB.dirtyWarn = t.text; await diagRun(false);
  const n = PROB.list.filter((p) => p.fixes.length).length; toast(n ? n + " problemi con correzione automatica: usa «Correggi» nel pannello Problemi." : "Il compilatore non propone correzioni automatiche.");
}

/* ---------- Test Explorer: trova i test nei file e li esegue con gli strumenti reali ---------- */
const SKIP_DIR = /[\\/](\.lonecode[^\\/]*|node_modules|target|\.git|__pycache__|\.?venv)[\\/]/;
const TST = {items: [], busy: false, lang: "", note: "", out: ""};
const TEST_SPECS = [
  {lang: "py", label: "Python", glob: /(^|[\\/])(test_[^\\/]*|[^\\/]*_test)\.py$/, q: "def test", re: /^\s*(?:async\s+)?def\s+(test\w*)\s*\(/, cls: /^class\s+(\w+)/},
  {lang: "rs", label: "Rust", glob: /\.rs$/, q: "#[test]", re: null},
  {lang: "go", label: "Go", glob: /_test\.go$/, q: "func Test", re: /^func\s+(Test\w+)\s*\(/},
  {lang: "js", label: "JavaScript/TypeScript", glob: /\.(test|spec)\.[cm]?[jt]sx?$/, q: "test(", re: /^\s*(?:test|it)(?:\.\w+)?\(\s*(['"`])(.+?)\1/}
];
async function testDiscover() {
  if (!cwd) { toast("Imposta una cartella di lavoro."); return; }
  TST.busy = true; TST.items = []; TST.note = "Cerco i test…"; renderRight();
  const found = [];
  for (const sp of TEST_SPECS) {
    const qs = sp.lang === "js" ? ["test(", "it("] : [sp.q]; const files = new Set();
    for (const qq of qs) { try { const j = await callJ("search2", {dir: cwd, q: qq, ww: "", ci: ""}); j.results.forEach((h) => { if (sp.glob.test(h.path) && !SKIP_DIR.test(h.path)) files.add(h.path); }); } catch (e) { /* ignora */ } }
    for (const f of [...files].slice(0, 80)) {
      let o; try { o = await callJ("open", {path: f}); } catch (e) { continue; }
      const lines = o.text.split("\n"); let cls = "";
      lines.forEach((l, i) => {
        if (sp.lang === "py") { const c = sp.cls.exec(l); if (c) cls = c[1]; else if (/^\S/.test(l) && l.trim()) cls = ""; }
        if (sp.lang === "rs") { if (/^\s*#\[(?:tokio::)?test(?:\(.*\))?\]/.test(l)) { for (let k = i + 1; k < Math.min(lines.length, i + 6); k++) { const m = /fn\s+(\w+)/.exec(lines[k]); if (m) { found.push({lang: "rs", file: f, line: k + 1, name: m[1], status: "none"}); break; } } } return; }
        const m = sp.re.exec(l); if (m) found.push({lang: sp.lang, file: f, line: i + 1, name: sp.lang === "js" ? m[2] : m[1], cls, status: "none"});
      });
    }
  }
  TST.items = found; TST.busy = false; TST.note = found.length ? "" : "Non trovo test nella cartella. Riconosco: Python (test_*.py, *_test.py), Rust (#[test]), Go (*_test.go), JS/TS (*.test.js, *.spec.ts). Java/C# non ancora supportati.";
  renderRight();
}
function testCmd(lang, items) {
  const one = items && items.length === 1 ? items[0] : null;
  if (lang === "py") return one ? PY + " -m pytest -v " + q(one.file + "::" + (one.cls ? one.cls + "::" : "") + one.name) : PY + " -m pytest -v";
  if (lang === "rs") return one ? "cargo test " + one.name + " -- --nocapture" : "cargo test";
  if (lang === "go") return one ? "go test -v -run ^" + one.name + "$ ./..." : "go test -v ./...";
  return one ? "npm test -- --verbose -t " + q(one.name) : "npm test -- --verbose";
}
function parseTests(lang, text, items) {
  text = stripAnsi(text); const res = new Map();
  const set = (name, st) => { res.set(name, st); };
  if (lang === "py") {
    for (const m of text.matchAll(/^(\S+?\.py)::(?:(\w+)::)?(\w+)\s+(PASSED|FAILED|ERROR|SKIPPED)/gm)) set(m[3], m[4] === "PASSED" ? "pass" : m[4] === "SKIPPED" ? "none" : "fail");
  } else if (lang === "rs") {
    for (const m of text.matchAll(/^test\s+(\S+)\s+\.\.\.\s+(ok|FAILED|ignored)/gm)) set(m[1].split("::").pop(), m[2] === "ok" ? "pass" : m[2] === "FAILED" ? "fail" : "none");
  } else if (lang === "go") {
    for (const m of text.matchAll(/^\s*--- (PASS|FAIL|SKIP): (\w+)/gm)) set(m[2], m[1] === "PASS" ? "pass" : m[1] === "FAIL" ? "fail" : "none");
  } else {
    for (const m of text.matchAll(/^\s*(✓|✕|√|×)\s+(.+?)(?:\s+\(\d+\s*ms\))?\s*$/gm)) set(m[2].trim(), m[1] === "✓" || m[1] === "√" ? "pass" : "fail");
  }
  return res;
}
function failLocation(lang, text, item) {
  text = stripAnsi(text);
  let m;
  if (lang === "rs") { m = new RegExp("thread '[^']*" + item.name + "[^']*' panicked at ([^\\s:]+):(\\d+)").exec(text) || /panicked at ([^\s:]+):(\d+)/.exec(text); }
  else if (lang === "py") { m = /^(\S+\.py):(\d+): /m.exec(text.slice(Math.max(0, text.indexOf(item.name)))) || /(\S+\.py):(\d+): \w*Error/.exec(text); }
  else if (lang === "go") { m = new RegExp("\\s(\\S+_test\\.go):(\\d+):").exec(text); }
  else { m = /\((\S+\.[jt]sx?):(\d+):\d+\)/.exec(text); }
  if (!m) return null;
  const p = m[1]; return {path: /^([A-Za-z]:)?[\\/]/.test(p) ? p : join(cwd, p), line: +m[2]};
}
async function testRun(items, lang) {
  if (TST.busy) { toast("Un test è già in esecuzione."); return; }
  const cmd = testCmd(lang, items);
  if (!(await confirmBox("Eseguire i test?", "Comando: " + cmd + "\n\nCartella: " + cwd + "\n\nI test eseguono il codice del progetto con i tuoi permessi.", "Esegui"))) return;
  TST.busy = true; renderRight();
  try {
    let r = await runCapture(cmd, {name: "Test", secs: SET().runSecs || 0}); TST.out = r.text;
    if (lang === "py" && /No module named pytest/.test(r.text)) {
      toast("pytest non è installato: provo con unittest (incluso in Python).");
      const one = items && items.length === 1 ? items[0] : null;
      const mod = one ? one.file.replace(cwd, "").replace(/^[\\/]/, "").replace(/\.py$/, "").replace(/[\\/]/g, ".") + (one.cls ? "." + one.cls : "") + "." + one.name : "";
      r = await runCapture(PY + " -m unittest -v " + (mod || "discover -v"), {name: "Test", secs: SET().runSecs || 0}); TST.out = r.text;
      const res = new Map(); for (const m of stripAnsi(r.text).matchAll(/^(test\w*) \(([\w.]+)\)[^\n]*\.\.\. (ok|FAIL|ERROR|skipped)/gm)) res.set(m[1], m[3] === "ok" ? "pass" : m[3] === "skipped" ? "none" : "fail");
      TST.items.filter((i) => i.lang === "py" && (!items || items.includes(i))).forEach((i) => { if (res.has(i.name)) { i.status = res.get(i.name); i.out = r.text; } });
    } else {
      const res = parseTests(lang, r.text, TST.items);
      TST.items.filter((i) => i.lang === lang && (!items || items.includes(i))).forEach((i) => { const s = res.get(i.name); if (s) { i.status = s; i.out = r.text; } else if (items && items.length === 1) { i.status = r.exit === 0 ? "pass" : "fail"; i.out = r.text; } });
      if (!res.size) TST.note = "Esito complessivo: " + (r.exit === 0 ? "superato" : "FALLITO (codice " + r.exit + ")") + ". Non riesco a leggere i singoli test da questo output: guarda il terminale.";
      else TST.note = "";
    }
  } catch (e) { showMsg(e.message); }
  TST.busy = false;
  const fails = TST.items.filter((i) => i.status === "fail").map((i) => { const loc = i.out ? failLocation(i.lang, i.out, i) : null; return {path: (loc && loc.path) || i.file, line: (loc && loc.line) || i.line, col: 1, level: "error", msg: "Test fallito: " + (i.cls ? i.cls + "." : "") + i.name}; });
  probSet("Test", "*", fails);
  renderRight();
}
function rTest(b) {
  b.appendChild(el("div", {className: "note", textContent: "Esegue i test con gli strumenti reali (pytest/unittest, cargo test, go test, npm test). I risultati vengono letti dall'output vero: se non riesco a leggerli, lo dico."}));
  b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn primary", textContent: "Cerca i test", disabled: TST.busy, onclick: testDiscover})]));
  if (TST.note) b.appendChild(el("div", {className: "note", textContent: TST.note, style: "white-space:pre-wrap"}));
  const langs = [...new Set(TST.items.map((i) => i.lang))];
  langs.forEach((lg) => {
    const its = TST.items.filter((i) => i.lang === lg), ok = its.filter((i) => i.status === "pass").length, ko = its.filter((i) => i.status === "fail").length;
    b.appendChild(el("div", {className: "item", style: "font-weight:600;color:var(--silver)"}, [el("span", {textContent: TEST_SPECS.find((s) => s.lang === lg).label + " — " + its.length + " test · ✓" + ok + " ✖" + ko}), el("button", {className: "btn sm", textContent: "▶ Tutti", disabled: TST.busy, onclick: () => testRun(null, lg)}),
      ko ? el("button", {className: "btn sm", textContent: "↻ Falliti", title: "Riesegui solo i test falliti", disabled: TST.busy, onclick: () => testRun(its.filter((i) => i.status === "fail"), lg)}) : ""].filter(Boolean)));
    let lastF = "";
    its.forEach((i) => {
      if (i.file !== lastF) { lastF = i.file; b.appendChild(el("div", {className: "note", textContent: i.file.startsWith(cwd) ? i.file.slice(cwd.length).replace(/^[\\/]/, "") : i.file, style: "margin-top:4px"})); }
      b.appendChild(el("div", {className: "item", title: i.name}, [
        el("span", {style: "flex:1;display:flex;gap:6px", onclick: () => openFile(i.file, i.line)}, [el("span", {className: "tstat " + (i.status === "pass" ? "pass" : i.status === "fail" ? "fail" : "none"), textContent: i.status === "pass" ? "✓" : i.status === "fail" ? "✖" : "•"}), el("span", {textContent: (i.cls ? i.cls + "." : "") + i.name})]),
        i.status === "fail" ? el("button", {className: "btn sm", textContent: "Dettagli", onclick: () => testDetails(i)}) : "",
        el("button", {className: "btn sm", textContent: "▶", title: "Esegui solo questo test", disabled: TST.busy, onclick: () => testRun([i], i.lang)})
      ].filter(Boolean)));
    });
  });
}
async function testDetails(i) {
  const out = stripAnsi(i.out || TST.out || ""), loc = failLocation(i.lang, out, i);
  const k = out.indexOf(i.name), part = k >= 0 ? out.slice(Math.max(0, k - 200), k + 2500) : out.slice(0, 3000);
  const v = await dialog("Test fallito: " + i.name, [el("pre", {textContent: part})], [{label: "Chiudi", value: null}, {label: loc ? "Vai alla riga che fallisce (" + baseName(loc.path) + ":" + loc.line + ")" : "Vai al test", cls: "primary", value: "go"}], {wide: true});
  if (v === "go") openFile(loc ? loc.path : i.file, loc ? loc.line : i.line);
}

/* ---------- debugger esteso: coda comandi pdb, variabili, call stack, console ---------- */
const DQ = {q: [], buf: "", vars: "", stack: "", log: [], watch: [], wv: {}};
try { const w = JSON.parse(localStorage.getItem("lc.watch") || "[]"); if (Array.isArray(w)) DQ.watch = w.filter((x) => typeof x === "string").slice(0, 30); } catch (e) { /* nessuna memoria del browser: si riparte da zero */ }
function watchSave() { try { localStorage.setItem("lc.watch", JSON.stringify(DQ.watch)); } catch (e) { /* facoltativo */ } }
/* espressioni osservate: ricalcolate a ogni fermata del debugger */
function watchEval() {
  if (DBG.kind === "node") { DQ.watch.forEach(async (x) => { const r = await api("ndbg_eval", {id: DBG.id, expr: x, frame: String(DQ.frame || 0)}); DQ.wv[x] = r.ok ? r.text : "⚠ " + r.error; renderRight(); }); return; }
  DQ.watch.forEach((x) => {
    dbgSend(dbgGdb() ? "print " + x : "p " + x, (seg) => {
      let v = seg.trim().replace(/^\$\d+ = /, "");
      if (/^\*\*\* |No symbol|not defined|Error|Traceback/.test(v)) v = "⚠ " + v.split("\n").pop();
      DQ.wv[x] = v || "(vuoto)"; renderRight();
    });
  });
}
function watchAdd(x) { x = x.trim(); if (!x || DQ.watch.includes(x)) return; DQ.watch.push(x); watchSave(); if (DBG.id && DBG.line) watchEval(); else renderRight(); }
function watchDel(x) { DQ.watch = DQ.watch.filter((y) => y !== x); delete DQ.wv[x]; watchSave(); renderRight(); }
function dbgReset() { DQ.q = [{cb: null}]; DQ.buf = ""; DQ.vars = ""; DQ.stack = ""; DQ.log = []; DQ.wv = {}; DQ.vmap = {}; DQ.exc = ""; }
/* «nome = valore» per riga → mappa, per i valori accanto alla riga ferma */
function dbgVarMap(text) { const m = {}; (text || "").split("\n").forEach((l) => { const r = /^([A-Za-z_]\w*) = (.*)$/.exec(l.trim()); if (r) m[r[1]] = r[2]; }); return m; }
/* valori delle variabili che compaiono nella riga ferma (come i «valori in linea» degli altri IDE) */
function dbgInline(t) {
  if (!DQ.vmap || !t || !DBG.line) return "";
  const line = (t.ta.value.split("\n")[DBG.line - 1] || ""), seen = new Set(), out = [];
  (line.replace(/(["'])(?:\\.|(?!\1).)*\1/g, "").match(/[A-Za-z_]\w*/g) || []).forEach((w) => { if (!seen.has(w) && DQ.vmap[w] != null && out.length < 5) { seen.add(w); const v = DQ.vmap[w]; out.push(w + " = " + (v.length > 40 ? v.slice(0, 39) + "…" : v)); } });
  return out.join("   ");
}
const dbgGdb = () => DBG.kind === "gdb";
const dbgPrompt = () => (dbgGdb() ? "(gdb) " : "(Pdb) ");
function dbgFeed(text) {
  DQ.buf += text;
  let k;
  while ((k = DQ.buf.indexOf(dbgPrompt())) >= 0) {
    const seg = DQ.buf.slice(0, k); DQ.buf = DQ.buf.slice(k + dbgPrompt().length);
    const ent = DQ.q.shift();
    if (ent && ent.cb) ent.cb(seg); else if (!ent) { /* prompt non atteso */ }
  }
}
function dbgSend(cmd, cb) {
  const p = procOf(DBG.id); if (!p || !p.running) return false;
  DQ.q.push({cb: cb || null});
  /* i comandi arrivano al server uno dopo l'altro, nell'ordine in cui li invio */
  DQ.chain = (DQ.chain || Promise.resolve()).then(() => api("proc_input", {id: p.id, text: cmd + "\n"})).catch(() => {}); return true;
}
function dbgGoto(path, line) {
  const t = tabs.find((x) => samePath(x.path, path));
  if (t) path = t.path;
  DBG.path = path; DBG.line = line; if (t) { const i = tabs.indexOf(t); if (i !== cur) activate(i); goLine(line); }
  gutN = -1; schedulePaint();
}
function dbgStopped(seg) {
  if (dbgGdb()) {
    if (/exited (normally|with code)|\[Inferior \d+ \(process \d+\) exited|Program terminated|The program is not being run/.test(seg)) { DBG.line = 0; gutN = -1; schedulePaint(); DQ.vars = ""; DQ.vmap = {}; DQ.stack = "Il programma è terminato."; renderRight(); return; }
    const sig = /Program received signal (\w+)[^\n]*/.exec(seg);
    DQ.exc = /Catchpoint \d+ \(exception thrown\)/.test(seg) ? "Il programma ha lanciato un'eccezione C++ (throw)." : /rust_begin_unwind|panic_handler/.test(seg) ? "Il programma è andato in panic (Rust): il messaggio compare nel terminale quando continui." : sig ? "Il programma si è fermato per un errore grave: " + sig[0].replace("Program received signal ", "segnale ") : "";
    const locals = () => { dbgSend("frame", (f) => { const m = /^#\d+\s.* at (.+):(\d+)\s*$/m.exec(f); if (m) dbgGoto(m[1], parseInt(m[2], 10)); });
      dbgSend("info args", (a) => { dbgSend("info locals", (l) => { DQ.vars = (a.trim() && !/No arguments/.test(a) ? a.trim() + "\n" : "") + (/No locals/.test(l) ? "" : l.trim()); DQ.vmap = dbgVarMap(DQ.vars); if (!DQ.vars) DQ.vars = "(nessuna variabile locale)"; renderRight(); schedulePaint(); }); }); watchEval(); };
    dbgSend("bt", (s2) => {
      DQ.stack = s2.trim(); renderRight();
      /* fermo dentro una libreria (eccezione, panic, crash): si sceglie il primo livello nel codice del progetto */
      const dir = DBG.start ? DBG.start.slice(0, Math.max(DBG.start.lastIndexOf("/"), DBG.start.lastIndexOf("\\")) + 1) : "";
      const fr = DQ.stack.split("\n").map((l) => /^#(\d+)\s.* at (.+):(\d+)\s*$/.exec(l.trim())).filter(Boolean);
      const inDir = (f) => samePath(f.slice(0, dir.length), dir);
      if (fr.length && dir && !(fr[0][1] === "0" && inDir(fr[0][2]))) { const u = fr.find((x) => inDir(x[2])); if (u && u[1] !== "0") { dbgSend("frame " + u[1], () => locals()); return; } }
      locals();
    });
    renderRight(); return;
  }
  const pm = /Uncaught exception\. Entering post mortem debugging/.exec(seg);
  if (pm) {
    /* il messaggio dell'errore (stderr) può arrivare in un pezzo diverso dal prompt: si cerca anche nell'output recente */
    const pr = procOf(DBG.id), all = (pr ? pr.chunks.slice(-40).map((c) => c[1]).join("") : "") + seg;
    const ms = all.slice(-6000).match(/^[A-Za-z_][\w.]*(Error|Exception|Interrupt|Exit)\b[^\n]*$/gm);
    DQ.exc = "Eccezione non gestita" + (ms ? ": " + ms[ms.length - 1] : "") + ". Il programma è fermo dove è avvenuta; «Continua» lo fa ripartire dall'inizio.";
  } else DQ.exc = "";
  const m = /^> (.+?)\((\d+)\)[^\n]*$/m.exec(seg);
  if (m) dbgGoto(m[1], parseInt(m[2], 10));
  dbgSend("w", (s2) => { DQ.stack = s2.trim(); renderRight(); });
  dbgSend(PDB_LOCALS, (s2) => { DQ.vars = s2.trim() || "(nessuna variabile)"; DQ.vmap = dbgVarMap(DQ.vars); renderRight(); schedulePaint(); });
  watchEval(); renderRight();
}
/* comando del pulsante → comando del debugger in uso */
const DBG_CMDS = {pdb: {c: "c", s: "s", n: "n", r: "r"}, gdb: {c: "continue", s: "step", n: "next", r: "finish"}};
/* Node.js: lo stato arriva dal server (protocollo dell'ispettore), non dal testo del terminale */
function ndbgApply(st) {
  DQ.ver = st.version; DQ.frame = st.frame || 0;
  if (st.ended) { DBG.line = 0; DQ.vars = ""; DQ.vmap = {}; DQ.stack = "Il programma è terminato."; DQ.frames = []; gutN = -1; schedulePaint(); renderRight(); return; }
  if (!st.paused) { DBG.line = 0; DQ.exc = ""; gutN = -1; schedulePaint(); renderRight(); return; }
  DQ.frames = st.frames; DQ.exc = st.exc ? "Eccezione non gestita: " + st.exc : "";
  DQ.vars = st.vars.map((v) => v[0] + " = " + v[1]).join("\n") || "(nessuna variabile)"; DQ.vmap = {}; st.vars.forEach((v) => { DQ.vmap[v[0]] = v[1]; });
  DQ.stack = st.frames.map((f) => f.name + "  " + f.file + ":" + f.line).join("\n");
  if (st.file) dbgGoto(st.file, st.line);
  watchEval(); renderRight(); schedulePaint();
}
async function ndbgLoop(id) {
  DQ.ver = 0;
  while (DBG.id === id) {
    const r = await api("ndbg_wait", {id: String(id), since: String(DQ.ver || 0)});
    if (DBG.id !== id) return;
    if (!r.ok) { const p = procOf(id); if (!p || !p.running) return; await new Promise((res) => setTimeout(res, 300)); continue; }
    const st = JSON.parse(r.text); ndbgApply(st); if (st.ended) return;
  }
}
async function ndbgFrame(i) { const r = await api("ndbg_state", {id: String(DBG.id), frame: String(i)}); if (r.ok) ndbgApply(JSON.parse(r.text)); }
function dbgStep(c) {
  if (DBG.kind === "node") { if (!DBG.id) { toast("Il debugger non è attivo."); return; } api("ndbg_cmd", {id: String(DBG.id), cmd: c}).then((r) => { if (!r.ok) toast(r.error); }); return; }
  const p = procOf(DBG.id); if (!p || !p.running) { toast("Il debugger non è attivo."); return; }
  const cmd = (DBG_CMDS[DBG.kind || "pdb"] || {})[c] || c, pr = dbgGdb() ? "(gdb) " : "(pdb) ";
  p.chunks.push([3, pr + cmd + "\n"]); appendLocal(pr + cmd + "\n");
  dbgSend(cmd, (seg) => { if (cmd === "q" || cmd === "quit") return; dbgStopped(seg); });
}
function dbgConsole(expr) {
  if (DBG.kind === "node") { DQ.log.push("» " + expr); api("ndbg_eval", {id: String(DBG.id), expr, frame: String(DQ.frame || 0)}).then((r) => { DQ.log.push(r.ok ? r.text : "⚠ " + r.error); renderRight(); }); return; }
  const p = procOf(DBG.id); if (!p || !p.running) { toast("Il debugger non è attivo."); return; }
  const pr = dbgGdb() ? "(gdb) " : "(pdb) ";
  DQ.log.push("» " + expr); p.chunks.push([3, pr + expr + "\n"]); appendLocal(pr + expr + "\n");
  const cmd = dbgGdb() ? (/^\s*(p|print|bt|info|ptype|whatis|display|frame|list|up|down)\b|^\s*x\//.test(expr) ? expr : "print " + expr)
    : (/^\s*(p|pp|!|w|l|ll|a|bt|whatis|display)\b/.test(expr) ? expr : "p " + expr);
  dbgSend(cmd, (seg) => { DQ.log.push(seg.trim()); renderRight(); });
}
function rDbg2(b) {
  b.appendChild(el("div", {className: "note", textContent: "Debugger reale: Python con pdb; JavaScript con Node.js; C, C++ e Rust con gdb (compila con -g, serve gdb installato). Clic sul numero di riga = breakpoint (rosso; vuoto = con condizione). F6 avvia."}));
  const on = !!(DBG.id && procOf(DBG.id) && procOf(DBG.id).running), t = curTab();
  b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn primary", textContent: "▶ Avvia debug", disabled: on, onclick: debugStart}),
    el("button", {className: "btn", textContent: "Debugger visuale…", title: "Python: registra l'esecuzione e la fa rivedere passo passo, avanti e indietro, con variabili e diagramma di flusso", onclick: visualDebug})]));
  const row = el("div", {className: "row"});
  [["Continua", "c"], ["Passo (entra)", "s"], ["Passo (sopra)", "n"], ["Esci dalla funzione", "r"]].forEach(([l, c]) => row.appendChild(el("button", {className: "btn sm", textContent: l, disabled: !on, onclick: () => dbgStep(c)})));
  row.appendChild(el("button", {className: "btn sm danger", textContent: "■ Ferma", disabled: !on, onclick: () => { const p = procOf(DBG.id); if (p) stopProc(p); }}));
  b.appendChild(row);
  if (on && DQ.exc) b.appendChild(el("div", {className: "note", style: "color:var(--err2);font-weight:600", textContent: "⚠ " + DQ.exc}));
  b.appendChild(el("div", {className: "grp", textContent: "Variabili locali", style: "color:var(--silver);font-weight:600"}));
  b.appendChild(el("pre", {textContent: on ? (DQ.vars || "(si aggiornano a ogni fermata)") : "(il debug non è attivo)", style: "white-space:pre-wrap;font-size:12px;margin:2px 0 6px;max-height:140px;overflow:auto"}));
  if (on) b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn sm", textContent: "Cambia valore…", title: "Cambia il valore di una variabile nel programma fermo", disabled: !DBG.line, onclick: () => dbgSetVar()})]));
  b.appendChild(el("div", {className: "grp", textContent: "Call stack", style: "color:var(--silver);font-weight:600"}));
  const st = el("div", {}); b.appendChild(st);
  if (!on || !DQ.stack) st.appendChild(el("div", {className: "note", textContent: on ? "(si aggiorna a ogni fermata)" : "(il debug non è attivo)"}));
  else if (DBG.kind === "node") (DQ.frames || []).forEach((f) => st.appendChild(el("div", {className: "item" + (f.i === (DQ.frame || 0) ? " sel" : ""), title: f.file + ":" + f.line, onclick: () => ndbgFrame(f.i)}, [el("span", {textContent: f.name}), el("small", {textContent: baseName(f.file) + ":" + f.line})])));
  else if (dbgGdb()) DQ.stack.split("\n").forEach((l) => { const m = /^#\d+\s+(?:0x[0-9a-f]+ in )?(\S+?)\s*\(.*\)\s+at\s+(.+):(\d+)\s*$/.exec(l.trim()); if (m) st.appendChild(el("div", {className: "item", title: l, onclick: () => openFile(m[2], +m[3])}, [el("span", {textContent: m[1]}), el("small", {textContent: baseName(m[2]) + ":" + m[3]})])); });
  else DQ.stack.split("\n").filter((l) => /\(\d+\)/.test(l)).forEach((l) => { const m = /^[> ]\s*(.+?)\((\d+)\)(\S*)/.exec(l); if (m) st.appendChild(el("div", {className: "item", title: l, onclick: () => openFile(m[1], +m[2])}, [el("span", {textContent: m[3] || "(?)"}), el("small", {textContent: baseName(m[1]) + ":" + m[2]})])); });
  b.appendChild(el("div", {className: "grp", textContent: "Espressioni osservate (Watch)", style: "color:var(--silver);font-weight:600;margin-top:6px"}));
  if (!DQ.watch.length) b.appendChild(el("div", {className: "note", textContent: "Aggiungi una variabile o un'espressione (es. totale, lista[0], x*2): il valore si aggiorna a ogni fermata."}));
  DQ.watch.forEach((x) => b.appendChild(el("div", {className: "item", title: x}, [el("span", {className: "mono", style: "white-space:pre-wrap;word-break:break-all", textContent: x + " = " + (on ? (DQ.wv[x] != null ? DQ.wv[x] : "…") : "(debug non attivo)")}), el("button", {className: "btn sm", textContent: "×", title: "Togli", onclick: (e) => { e.stopPropagation(); watchDel(x); }})])));
  const wx = txt("Aggiungi espressione da osservare e premi Invio"); b.appendChild(wx);
  wx.onkeydown = (e) => { if (e.key === "Enter" && wx.value.trim()) { watchAdd(wx.value); wx.value = ""; } };
  b.appendChild(el("div", {className: "grp", textContent: "Debug Console", style: "color:var(--silver);font-weight:600;margin-top:6px"}));
  const con = el("pre", {textContent: DQ.log.slice(-40).join("\n"), style: "white-space:pre-wrap;font-size:12px;margin:2px 0;max-height:140px;overflow:auto"}); b.appendChild(con);
  const ex = txt("Espressione o comando del debugger (es. x, y*2, bt)"); ex.disabled = !on; b.appendChild(ex);
  ex.onkeydown = (e) => { if (e.key === "Enter" && ex.value.trim()) { dbgConsole(ex.value.trim()); ex.value = ""; } };
  b.appendChild(el("div", {className: "grp", textContent: "Breakpoint" + (t ? " in " + baseName(t.path) : ""), style: "color:var(--silver);font-weight:600"}));
  if (!t || !t.bps.size) b.appendChild(el("div", {className: "note", textContent: "Nessuno."}));
  else [...t.bps].sort((a, c) => a - c).forEach((l) => b.appendChild(el("div", {className: "item", onclick: () => goLine(l)}, [el("span", {textContent: "Riga " + l + bpDesc(t.bpc[l])}),
    el("button", {className: "btn sm", textContent: "Condizione…", title: "Fermati solo se una condizione è vera, o alla N-esima volta", onclick: (e) => { e.stopPropagation(); bpCondition(l); }}),
    el("button", {className: "btn sm", textContent: "×", onclick: (e) => { e.stopPropagation(); toggleBp(l); }})])));
}

/* ---------- workspace: più cartelle e impostazioni per progetto ---------- */
let WS = {folders: []};
async function wsLoad() { try { const w = await callJ("cfg_get", {name: "workspace"}); WS.folders = (w && Array.isArray(w.folders)) ? w.folders : []; } catch (e) { WS.folders = []; } }
function wsFolders() { return [cwd].concat(WS.folders.filter((f) => f !== cwd)).filter(Boolean); }
async function wsAddFolder() {
  const d = await askText("Aggiungi cartella al workspace", "Percorso della cartella", "", "Le ricerche (Cerca nei file, Riferimenti) guardano in tutte le cartelle del workspace.");
  if (!d) return;
  try { const t = await call("ls", {dir: d}); const p = t.split("\n")[0]; if (!WS.folders.includes(p) && p !== cwd) WS.folders.push(p); wsSave(); renderSide(); toast("Aggiunta: " + p); } catch (e) { showMsg(e.message); }
}
async function wsRemoveFolder() {
  if (!WS.folders.length) { toast("Il workspace ha solo la cartella principale."); return; }
  const sel = el("select", {}, WS.folders.map((f) => el("option", {value: f, textContent: f})));
  const v = await dialog("Togli cartella dal workspace", [el("label", {className: "fld"}, ["Cartella (non viene cancellata)", sel])], [{label: "Annulla", value: null}, {label: "Togli", cls: "primary", value: true}]);
  if (v) { WS.folders = WS.folders.filter((f) => f !== sel.value); wsSave(); renderSide(); }
}
async function projectLoad() {
  if (!cwd) return;
  try {
    const p = await callJ("proj_get", {dir: cwd, name: "project"});
    if (p && p.profile && PROF.list[p.profile] && PROF.active !== p.profile) { PROF.active = p.profile; saveProfiles(); applySettings(); toast("Profilo «" + p.profile + "» attivato (impostazione del progetto)."); }
    if (p && p.breakpoints) PROJ_BPS = p.breakpoints;
    if (p && p.bp_conditions && typeof p.bp_conditions === "object") PROJ_BPC = p.bp_conditions;
  } catch (e) { /* nessun file di progetto */ }
}
let PROJ_BPS = {}, PROJ_BPC = {}, projTimer = 0;
function projectBpsSave() {
  if (!cwd) return; clearTimeout(projTimer);
  projTimer = setTimeout(async () => {
    tabs.forEach((t) => { if (t.bps.size) PROJ_BPS[t.path] = [...t.bps]; else delete PROJ_BPS[t.path]; if (Object.keys(t.bpc).length) PROJ_BPC[t.path] = t.bpc; else delete PROJ_BPC[t.path]; });
    try { const cur = (await callJ("proj_get", {dir: cwd, name: "project"})) || {}; cur.breakpoints = PROJ_BPS; cur.bp_conditions = PROJ_BPC; await call("proj_set", {dir: cwd, name: "project", data: JSON.stringify(cur)}); } catch (e) { /* senza cartella .lonecode scrivibile: pazienza */ }
  }, 600);
}
function projectBpsRestore(t) { const l = PROJ_BPS[t.path]; if (l) l.forEach((n) => t.bps.add(n)); const c = PROJ_BPC[t.path]; if (c && typeof c === "object") Object.keys(c).forEach((k) => { const x = c[k]; if (t.bps.has(+k) && x && typeof x === "object") t.bpc[+k] = {cond: String(x.cond || ""), hits: Math.max(1, parseInt(x.hits, 10) || 1)}; }); }
async function projectSettings() {
  if (!cwd) { toast("Imposta una cartella di lavoro."); return; }
  let cur = {}; try { cur = (await callJ("proj_get", {dir: cwd, name: "project"})) || {}; } catch (e) { /* nuovo */ }
  const sel = el("select", {}, [el("option", {value: "", textContent: "(nessuno: lascia il profilo attivo)"})].concat(Object.keys(PROF.list).map((n) => el("option", {value: n, textContent: n})))); sel.value = cur.profile || "";
  const v = await dialog("Impostazioni del progetto", [el("p", {className: "note", textContent: "Salvate in " + join(join(cwd, ".lonecode"), "project.json") + " (dentro il progetto, non escono dal computer)."}), el("label", {className: "fld"}, ["Profilo da attivare quando apri questa cartella", sel]), el("p", {className: "note", textContent: "Le attività si gestiscono nel pannello «Attività»; i breakpoint di ogni file vengono ricordati qui automaticamente."})], [{label: "Annulla", value: null}, {label: "Salva", cls: "primary", value: true}]);
  if (!v) return; cur.profile = sel.value; try { await call("proj_set", {dir: cwd, name: "project", data: JSON.stringify(cur)}); toast("Impostazioni del progetto salvate."); } catch (e) { showMsg(e.message); }
}

/* ---------- profili: modelli, rinomina, eliminazione con conferma ---------- */
const PROFILE_TEMPLATES = {
  "Python": {tab: 4, autoIndent: true, autoClose: true, suggest: true, lastLang: "Python"}, "Rust": {tab: 4, autoClose: true, suggest: true, lastLang: "Rust"},
  "C e C++": {tab: 4, autoClose: true, suggest: true, lastLang: "C++"}, "Java": {tab: 4, autoClose: true, suggest: true, lastLang: "Java"},
  "Sviluppo web": {tab: 2, autoClose: true, suggest: true, lastLang: "JavaScript"}, "Altri progetti": {}
};
async function profileNewFromTemplate() {
  const sel = el("select", {}, Object.keys(PROFILE_TEMPLATES).map((n) => el("option", {value: n, textContent: n}))); const name = el("input", {type: "text", spellcheck: false});
  const v = await dialog("Nuovo profilo da modello", [el("label", {className: "fld"}, ["Modello", sel]), el("label", {className: "fld"}, ["Nome del profilo", name])], [{label: "Annulla", value: null}, {label: "Crea", cls: "primary", value: true}]);
  if (!v) return; const n = (name.value.trim() || sel.value);
  if (PROF.list[n]) { toast("Esiste già un profilo con questo nome."); return; }
  PROF.list[n] = {settings: Object.assign({}, PROFILE_TEMPLATES[sel.value]), keys: {}}; PROF.active = n; saveProfiles(); applySettings(); settingsDialog();
}
async function profileRename() {
  const n = await askText("Rinomina profilo", "Nuovo nome", PROF.active); if (!n || n === PROF.active) return;
  if (PROF.list[n]) { toast("Esiste già un profilo con questo nome."); return; }
  PROF.list[n] = PROF.list[PROF.active]; delete PROF.list[PROF.active]; PROF.active = n; saveProfiles(); settingsDialog();
}
async function profileDelete() {
  if (Object.keys(PROF.list).length < 2) { toast("Serve almeno un profilo."); return; }
  if (!(await confirmBox("Elimina profilo", "Eliminare il profilo «" + PROF.active + "» con le sue impostazioni e scorciatoie? Non si può annullare.", "Elimina", true))) return;
  delete PROF.list[PROF.active]; PROF.active = Object.keys(PROF.list)[0]; saveProfiles(); applySettings(); settingsDialog();
}

/* ---------- schede: menu contestuale, riapri chiusa, chiudi altre ---------- */
const CLOSED = [];
async function closeOthers(keep) { for (let i = tabs.length - 1; i >= 0; i--) if (tabs[i] !== keep) { const before = tabs.length; await closeTab(i); if (tabs.length === before) return; } }
async function closeAllTabs() { for (let i = tabs.length - 1; i >= 0; i--) { const before = tabs.length; await closeTab(i); if (tabs.length === before) return; } }
async function reopenClosed() { const p = CLOSED.pop(); if (!p) { toast("Nessuna scheda chiusa da riaprire."); return; } await openFile(p); }
async function tabMenu(i, ev) {
  const t = tabs[i]; if (!t) return;
  const acts = [["Chiudi", () => closeTab(i)], ["Chiudi le altre", () => closeOthers(t)], ["Chiudi tutte", closeAllTabs], ["Copia il percorso", async () => { try { await navigator.clipboard.writeText(t.path); toast("Percorso copiato."); } catch (e) { toast(t.path); } }], ["Mostra nella vista divisa", () => { SPLIT.path = t.path; $("split").hidden = false; splitFill(); splitRefresh(); }]];
  if (i > 0) acts.push(["Sposta a sinistra", () => moveTab(i, -1)]); if (i < tabs.length - 1) acts.push(["Sposta a destra", () => moveTab(i, 1)]);
  const box = el("div", {className: "plist"}); acts.forEach((a, k) => box.appendChild(el("div", {onclick: () => closeModal && closeModal(k)}, [el("span", {textContent: a[0]})])));
  const k = await dialog(baseName(t.path), [box], [{label: "Chiudi", value: null}]); if (k != null) acts[k][1]();
}
function moveTab(i, d) { const c = curTab(), t = tabs.splice(i, 1)[0]; tabs.splice(i + d, 0, t); cur = tabs.indexOf(c); renderTabs(); wsSave(); }

/* ---------- tema (sempre scuro: varianti dello stesso design) ---------- */
const THEMES = {
  "Scuro (predefinito)": {}, "Scuro a contrasto alto": {"--bg": "#000", "--panel": "#0b0b0d", "--panel2": "#141418", "--line": "#3a3a44", "--text": "#fff", "--muted": "#b4b4be"},
  "Notte (nero OLED)": {"--bg": "#000", "--panel": "#050506", "--panel2": "#0b0b0d", "--line": "#1c1c22"}, "Grafite": {"--bg": "#15161a", "--panel": "#1c1e23", "--panel2": "#23262c", "--line": "#33363e"}
};
function applyTheme() {
  const name = SET().theme || "Scuro (predefinito)", th = THEMES[name] || {}, r = document.documentElement.style;
  ["--bg", "--panel", "--panel2", "--line", "--text", "--muted"].forEach((k) => r.removeProperty(k));
  Object.entries(th).forEach(([k, v]) => r.setProperty(k, v));
}
