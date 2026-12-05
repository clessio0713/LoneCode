/* ===================== Punto 8: navigazione in stile VS Code ===================== */

/* elenco con filtro e frecce: restituisce l'elemento scelto (o null) */
async function quickPick(title, placeholder, items, render, note) {
  const q = txt(placeholder), list = el("div", {className: "plist", style: "max-height:55vh;overflow:auto"});
  let shown = [], sel = 0;
  const draw = () => {
    const needle = q.value.trim().toLowerCase();
    shown = (needle ? items.map((it) => [it, fuzzyScore(it.key.toLowerCase(), needle)]).filter((x) => x[1] >= 0).sort((a, b) => b[1] - a[1]).map((x) => x[0]) : items).slice(0, 200);
    sel = Math.min(sel, Math.max(0, shown.length - 1)); list.textContent = "";
    if (!shown.length) list.appendChild(el("div", {className: "note", textContent: "Nessun risultato."}));
    shown.forEach((it, i) => { const d = el("div", {className: i === sel ? "on" : "", onclick: () => closeModal && closeModal(it)}, render(it)); list.appendChild(d); if (i === sel) setTimeout(() => d.scrollIntoView({block: "nearest"}), 0); });
  };
  q.oninput = () => { sel = 0; draw(); };
  q.onkeydown = (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(shown.length - 1, sel + 1); draw(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(0, sel - 1); draw(); }
    else if (e.key === "Enter") { e.preventDefault(); if (shown[sel] && closeModal) closeModal(shown[sel]); }
  };
  draw();
  return dialog(title, [q, list].concat(note ? [el("div", {className: "note", textContent: note})] : []), [{label: "Chiudi", value: null}], {wide: true});
}
/* punteggio «a lettere sparse» (come Ctrl+P di VS Code): -1 se non corrisponde */
function fuzzyScore(hay, needle) {
  let i = 0, score = 0, last = -2;
  for (const ch of needle) {
    const j = hay.indexOf(ch, i); if (j < 0) return -1;
    score += j === last + 1 ? 3 : 1; if (j === 0 || "/\\._- ".includes(hay[j - 1])) score += 2;
    last = j; i = j + 1;
  }
  const base = hay.slice(hay.lastIndexOf("/") + 1);
  if (base.includes(needle)) score += 10; if (base.startsWith(needle)) score += 5;
  return score - hay.length / 200;
}

/* ---------- Vai al file (Ctrl+P) ---------- */
const QO = {dir: "", at: 0, files: [], truncated: false};
async function quickOpen() {
  if (!cwd) { showMsg("Imposta prima una cartella di lavoro."); return; }
  if (QO.dir !== cwd || Date.now() - QO.at > 30000) {
    setMsg("Leggo i file del progetto…");
    try { const r = await callJ("list_files", {dir: cwd}); QO.dir = cwd; QO.at = Date.now(); QO.files = r.files; QO.truncated = r.truncated; } catch (e) { setMsg(""); showMsg(e.message); return; }
    setMsg("");
  }
  const open = new Set(tabs.map((t) => t.path));
  const sep = cwd.includes("\\") ? "\\" : "/";
  const items = QO.files.map((f) => ({key: f, path: cwd.replace(/[\\/]$/, "") + sep + f.split("/").join(sep)}));
  const it = await quickPick("Vai al file", "Scrivi parte del nome (es. mainpy, src/app)", items,
    (x) => [el("span", {textContent: (open.has(x.path) ? "● " : "") + x.key.slice(x.key.lastIndexOf("/") + 1)}), el("small", {textContent: x.key.includes("/") ? x.key.slice(0, x.key.lastIndexOf("/")) : ""})],
    QO.files.length + " file in " + cwd + (QO.truncated ? " (elenco fermato a 20.000)" : "") + ". Cartelle generate (target, node_modules, .git, build…) escluse.");
  if (it) openFile(it.path);
}

/* ---------- Vai al simbolo nel file (Ctrl+Maiusc+O) e nei file aperti (Ctrl+T) ---------- */
async function gotoSymbol(all) {
  const src = all ? tabs : [curTab()].filter(Boolean);
  if (!src.length) { toast("Nessun file aperto."); return; }
  const items = [];
  src.forEach((t) => (symbolsOf(t) || []).forEach((s) => items.push({key: s.name, s, t})));
  if (!items.length) { toast(all ? "Nessun simbolo nei file aperti." : "Nessun simbolo trovato in questo file (funzioni, classi, variabili)."); return; }
  const it = await quickPick(all ? "Vai al simbolo nei file aperti" : "Vai al simbolo nel file", "Nome della funzione, classe o variabile", items,
    (x) => [el("span", {textContent: x.s.name + (x.s.params != null ? "(" + x.s.params + ")" : "")}), el("small", {textContent: x.s.kind + " · " + (all ? baseName(x.t.path) + ":" : "riga ") + x.s.line})],
    "Simboli trovati leggendo il codice (funzioni, classi, variabili). Per la ricerca semantica: F12 «Vai alla definizione».");
  if (!it) return;
  if (it.t !== curTab()) await openFile(it.t.path, it.s.line); else goLine(it.s.line);
}

/* ---------- Informazioni sul simbolo senza server dei linguaggi ---------- */
function localSymbolInfo() {
  const t = curTab(); const w = wordUnderCaret(); if (!t || !w) { toast("Metti il cursore su un nome."); return; }
  let s = null, where = null;
  for (const x of [t].concat(tabs.filter((y) => y !== t))) { s = (symbolsOf(x) || []).find((q) => q.name === w); if (s) { where = x; break; } }
  const lib = (STD_SIGS[t.ext] || STD_SIGS[FN_ALIAS[t.ext]] || {})[w];
  if (!s && !lib) { toast("Nessuna informazione su «" + w + "» nei file aperti. Con un server dei linguaggi installato (Catalogo → Scheda) le informazioni sono complete."); return; }
  const txt2 = s ? s.kind + " «" + s.name + "»" + (s.params != null ? "(" + s.params + ")" : "") + "\n" + baseName(where.path) + ", riga " + s.line + "\n\n" + (s.sig || "") + (s.doc ? "\n\n" + s.doc : "")
    : w + "(" + lib[0] + ")\n\n" + lib[1] + "\n(libreria standard)";
  showText("Informazioni: " + w, txt2, false);
}
