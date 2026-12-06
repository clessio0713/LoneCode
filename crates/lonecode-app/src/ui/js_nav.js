"use strict";
/* ===================== Navigazione da IDE: percorso nel codice (breadcrumbs), cerca simbolo nel progetto,
   vai all'implementazione, gerarchia dei tipi e delle chiamate =====================
   Prima il server dei linguaggi (LSP) quando è acceso; altrimenti l'indice dei simboli del progetto
   (symbols.rs), che legge il testo dei sorgenti e lo dice: non è un'analisi semantica completa. */

const NAV_ICON = {classe: "C", interfaccia: "I", struct: "S", enum: "E", trait: "T", record: "R", oggetto: "O", metodo: "m", funzione: "ƒ", modulo: "M", namespace: "N", costante: "K", variabile: "v", tipo: "τ", campo: "f", "proprietà": "p", costruttore: "c"};
const navIcon = (k) => el("span", {className: "navk", textContent: NAV_ICON[k] || "•", title: k || ""});
const navKey = (p, line) => String(p).replace(/\\/g, "/").toLowerCase() + ":" + line;

/* ---------- simboli del file aperto (dal motore di LoneCode, con contenitori e righe di fine) ---------- */
async function navFileSyms(t) {
  if (!t || !t.ta) return [];
  const text = t.ta.value;
  if (t.navText === text && t.navSyms) return t.navSyms;
  if (text.length > 1500000) { t.navSyms = []; t.navText = text; return []; }
  try { const r = await callJ("sym_file", {text, ext: t.ext || ""}); t.navSyms = r.items; t.navSupported = r.supported; }
  catch (e) { t.navSyms = []; }
  t.navText = text; return t.navSyms;
}
/* i simboli che contengono la riga, dal più esterno al più interno */
function navChain(syms, line) {
  return syms.filter((s) => s.line <= line && s.end >= line && (s.end > s.line || s.line === line))
    .sort((a, b) => a.line - b.line || b.end - a.end);
}

/* ---------- percorso nel codice: Progetto › cartelle › file › Classe › metodo ---------- */
const CR = {timer: 0, seq: 0};
function crumbsOn() { return SET().breadcrumbs !== false; }
function crumbsSchedule() { clearTimeout(CR.timer); CR.timer = setTimeout(crumbsUpdate, 250); }
async function crumbsUpdate() {
  const bar = $("crumbs"), t = curTab(); if (!bar) return;
  if (!crumbsOn() || !t || !t.ta) { bar.hidden = true; return; }
  const my = ++CR.seq;
  const syms = await navFileSyms(t);
  if (my !== CR.seq || t !== curTab()) return;
  const line = lineOf(t.ta.value, t.ta.selectionStart);
  const parts = [];
  const sep = () => parts.push(el("span", {className: "crsep", textContent: "›"}));
  const p = String(t.path || ""), base = cwd && p && samePath(p.slice(0, cwd.length), cwd) ? cwd : "";
  if (base) {
    parts.push(el("button", {className: "crb", textContent: baseName(base), title: "Progetto: " + base + " — clic: vai al file (Ctrl+P)", onclick: () => quickOpen()}));
    p.slice(base.length).split(/[\\/]/).filter(Boolean).slice(0, -1).forEach((d) => { sep(); parts.push(el("span", {className: "crd", textContent: d})); });
    sep();
  }
  parts.push(el("button", {className: "crb", textContent: baseName(p) || "senza nome", title: "Struttura del file (Ctrl+Maiusc+O)", onclick: () => crumbsPick(t, null)}));
  navChain(syms, line).forEach((s) => { sep(); parts.push(el("button", {className: "crb", title: s.kind + " · riga " + s.line + (s.bases.length ? " · eredita da " + s.bases.join(", ") : "") + " — clic: elementi allo stesso livello", onclick: () => crumbsPick(t, s)}, [navIcon(s.kind), document.createTextNode(s.name)])); });
  bar.textContent = ""; parts.forEach((x) => bar.appendChild(x)); bar.hidden = false;
}
/* clic su un elemento del percorso: gli elementi allo stesso livello (o tutta la struttura del file) */
async function crumbsPick(t, s) {
  const syms = await navFileSyms(t);
  const list = s ? syms.filter((x) => x.container === s.container) : syms;
  if (!list.length) { toast(t.navSupported === false ? "Per questo tipo di file non riconosco la struttura." : "Nessun elemento nel file."); return; }
  const it = await quickPick(s ? (s.container ? "In " + s.container : "Primo livello del file") : "Struttura di " + baseName(t.path), "Nome", list.map((x) => ({key: x.name, x})),
    (y) => [el("span", {}, [navIcon(y.x.kind), document.createTextNode((y.x.container && !s ? y.x.container + " › " : "") + y.x.name)]), el("small", {textContent: y.x.kind + " · riga " + y.x.line})]);
  if (it) { if (typeof pushNav === "function") pushNav(); if (t !== curTab()) activate(tabs.indexOf(t)); goLine(it.x.line); }
}
function crumbsToggle() { setSetting("breadcrumbs", !crumbsOn()); crumbsUpdate(); toast(crumbsOn() ? "Percorso nel codice visibile." : "Percorso nel codice nascosto."); }

/* ---------- richieste al server dei linguaggi senza avvisi (si passa all'indice se non risponde) ---------- */
async function lspQuiet(t, kind, extra, ask) {
  const i = await lspReady(t, !!ask); if (!i) return null;
  const p = lspPos(t.ta);
  try { return {server: i.name, data: await callJ("lsp_query", Object.assign({path: t.path, text: t.ta.value, root: cwd || "", kind, line: p.line, col: p.col, confirm: "1"}, extra || {}))}; }
  catch (e) { return {server: i.name, error: e.message}; }
}

/* ---------- cerca simbolo nel progetto (classi, funzioni, metodi in tutti i file) ---------- */
async function symProject() {
  if (!cwd) { toast("Apri la cartella del progetto: cerco i simboli in tutti i suoi file."); return; }
  const t = curTab(), li = t ? await lspInfo(t) : null, lspOn = !!(li && li.installed && (li.running || LSP.ok[li.name]));
  const q = txt("Nome di classe, funzione o metodo (anche iniziali: gUN → getUserName)");
  q.value = wordUnderCaret() || "";
  const list = el("div", {className: "plist", style: "max-height:55vh;overflow:auto"}), info = el("div", {className: "note"});
  let shown = [], sel = 0, seq = 0, timer = 0;
  const draw = () => {
    list.textContent = "";
    if (!shown.length) list.appendChild(el("div", {className: "note", textContent: "Nessun simbolo trovato."}));
    shown.forEach((x, i) => {
      const d = el("div", {className: i === sel ? "on" : "", onclick: () => closeModal && closeModal(x)}, [
        el("span", {}, [navIcon(x.kind), document.createTextNode((x.container ? x.container + " › " : "") + x.name)]),
        el("small", {textContent: x.kind + " · " + baseName(x.path) + ":" + x.line + (x.src !== "indice" ? " · " + x.src : "")})]);
      list.appendChild(d); if (i === sel) setTimeout(() => d.scrollIntoView({block: "nearest"}), 0);
    });
  };
  const run = async () => {
    const my = ++seq, needle = q.value.trim();
    let items = [], meta = null;
    try { meta = await callJ("sym_project", {dir: cwd, q: needle, limit: "300"}); items = meta.items.map((x) => Object.assign({src: "indice"}, x)); }
    catch (e) { if (my === seq) info.textContent = e.message; return; }
    if (lspOn && needle.length >= 2) {
      try {
        const r = await callJ("lsp_query", {path: t.path, text: t.ta.value, root: cwd, kind: "workspace_symbol", q: needle, confirm: "1"});
        const seen = new Set(items.map((x) => navKey(x.path, x.line)));
        r.forEach((x) => { if (!seen.has(navKey(x.path, x.line))) items.push(Object.assign({src: li.name, bases: []}, x)); });
      } catch (e) { /* il server non ha risposto: restano i risultati dell'indice */ }
    }
    if (my !== seq) return;
    shown = items.slice(0, 300); sel = 0; draw();
    info.textContent = meta.symbols + " simboli in " + meta.files + " file del progetto (cartelle generate escluse)" + (meta.truncated ? ", elenco dei file fermato a 20.000" : "") + "." +
      (lspOn ? " Risultati anche da " + li.name + "." : " Indice di LoneCode: legge il testo dei sorgenti (non risolve import e tipi).");
  };
  q.oninput = () => { clearTimeout(timer); timer = setTimeout(run, 140); };
  q.onkeydown = (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(shown.length - 1, sel + 1); draw(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(0, sel - 1); draw(); }
    else if (e.key === "Enter") { e.preventDefault(); if (shown[sel] && closeModal) closeModal(shown[sel]); }
  };
  run();
  const it = await dialog("Cerca simbolo nel progetto", [q, list, info], [{label: "Chiudi", value: null}], {wide: true});
  if (it) { if (typeof pushNav === "function") pushNav(); await openFile(it.path, it.line); }
}

/* ---------- vai all'implementazione ---------- */
async function goImplementation() {
  const t = curTab(), w = wordUnderCaret();
  if (!t || !w) { toast("Metti il cursore sul nome di una classe, interfaccia, trait o metodo."); return; }
  const r = await lspQuiet(t, "implementation");
  if (r && !r.error && r.data.length) {
    const d = r.data.length === 1 ? r.data[0] : await lspPick("Implementazioni (" + r.data.length + ") — " + r.server, r.data);
    if (d) { if (typeof pushNav === "function") pushNav(); await openFile(d.path, d.line); }
    return;
  }
  if (!cwd) { toast((r ? (r.error || r.server + " non trova implementazioni") + ". " : "") + "Apri la cartella del progetto per cercarle nei suoi file."); return; }
  const syms = await navFileSyms(t), line = lineOf(t.ta.value, t.ta.selectionStart);
  const here = syms.find((s) => s.name === w && s.line === line);
  let res; try { res = await callJ("sym_impls", {dir: cwd, name: w, container: here && here.kind === "metodo" ? here.container : ""}); } catch (e) { toast(e.message); return; }
  const items = res.items.filter((x) => !(samePath(x.path, t.path) && x.line === line));
  const how = (r ? (r.error || r.server + ": nessun risultato") + " — " : "") + "indice del progetto (classi derivate dichiarate nel codice)";
  if (!items.length) { toast("Nessuna implementazione di «" + w + "» trovata (" + how + ")."); return; }
  const list = items.map((x) => ({path: x.path, line: x.line, preview: (x.container ? x.container + " › " : "") + x.preview}));
  const d = list.length === 1 ? list[0] : await lspPick((res.what === "nome" ? "Metodi «" + w + "» nel progetto" : "Implementazioni di «" + w + "»") + " (" + list.length + ") — " + how, list);
  if (d) { if (typeof pushNav === "function") pushNav(); await openFile(d.path, d.line); }
}

/* ---------- gerarchia dei tipi: da chi eredita e chi eredita da lui ---------- */
async function typeHierarchy() {
  const t = curTab(); let w = wordUnderCaret();
  if (t && t.ta) { // cursore dentro una classe ma non su un nome di tipo: si usa la classe che lo contiene
    const syms = await navFileSyms(t), ch = navChain(syms, lineOf(t.ta.value, t.ta.selectionStart)).filter((s) => ["classe", "interfaccia", "struct", "enum", "trait", "record", "oggetto"].includes(s.kind));
    if (ch.length && (!w || !syms.some((s) => s.name === w && ["classe", "interfaccia", "struct", "enum", "trait", "record", "oggetto"].includes(s.kind)))) w = ch[ch.length - 1].name;
  }
  if (!w) { toast("Metti il cursore sul nome di una classe (o dentro una classe)."); return; }
  if (!cwd) { toast("Apri la cartella del progetto: la gerarchia si costruisce dai suoi file."); return; }
  let r; try { r = await callJ("sym_hierarchy", {dir: cwd, name: w}); } catch (e) { toast(e.message); return; }
  if (!r.known) { toast("«" + w + "» non risulta un tipo dichiarato nel progetto, né usato come classe base."); return; }
  const tree = (n, depth, box) => n.children.forEach((c) => {
    const row = el("div", {className: "item", style: "padding-left:" + (6 + depth * 18) + "px", title: c.path ? c.path + ":" + c.line : "fuori dal progetto (libreria o altro modulo)", onclick: () => { if (c.path) closeModal && closeModal(c); }},
      [el("span", {}, [navIcon(c.kind), document.createTextNode(c.name)]), el("small", {textContent: c.path ? baseName(c.path) + ":" + c.line : "esterno"})]);
    box.appendChild(row); tree(c, depth + 1, box);
  });
  const up = el("div", {}), down = el("div", {});
  tree(r.supers, 0, up); tree(r.subs, 0, down);
  if (!up.childNodes.length) up.appendChild(el("div", {className: "note", textContent: "Nessuna classe base dichiarata."}));
  if (!down.childNodes.length) down.appendChild(el("div", {className: "note", textContent: "Nessun tipo del progetto eredita da «" + w + "»."}));
  const root = r.subs.path ? el("div", {className: "item", onclick: () => closeModal && closeModal(r.subs)}, [el("b", {textContent: w}), el("small", {textContent: baseName(r.subs.path) + ":" + r.subs.line})]) : el("div", {}, [el("b", {textContent: w}), el("small", {textContent: "  (non dichiarato nel progetto)"})]);
  const it = await dialog("Gerarchia del tipo «" + w + "»", [root,
    el("div", {className: "grp", textContent: "Eredita da / implementa", style: "color:var(--silver);font-weight:600;margin-top:6px"}), up,
    el("div", {className: "grp", textContent: "Tipi derivati (anche indiretti)", style: "color:var(--silver);font-weight:600;margin-top:6px"}), down,
    el("div", {className: "note", textContent: "Costruita dalle dichiarazioni nei file del progetto (extends, implements, class A(B), impl T for X, …). I nomi si confrontano senza risolvere import: due tipi con lo stesso nome in moduli diversi si confondono."})],
  [{label: "Chiudi", value: null}], {wide: true});
  if (it && it.path) { if (typeof pushNav === "function") pushNav(); await openFile(it.path, it.line); }
}

/* ---------- gerarchia delle chiamate (server dei linguaggi): chi chiama questa funzione, e chi chiama lei ---------- */
async function callHierarchy() {
  const t = curTab(); if (!t || !t.ta) { toast("Apri un file."); return; }
  const i = await lspReady(t, true);
  if (!i) { await showMsg("La gerarchia delle chiamate usa il server dei linguaggi (pyright, rust-analyzer, gopls, typescript-language-server, clangd…), che per questo file non è installato o non è stato avviato.\n\nIn alternativa: «Trova tutti i riferimenti» (Maiusc+F12) e «Cerca simbolo nel progetto»."); return; }
  let dir = "in";
  const box = el("div", {}), info = el("div", {className: "note"});
  const bIn = el("button", {className: "btn sm primary", textContent: "Chi la chiama"}), bOut = el("button", {className: "btn sm", textContent: "Chi chiama lei"});
  const textOf = async (path) => { const o = tabs.find((x) => samePath(x.path, path)); if (o) return o.ta ? o.ta.value : o.text; return (await callJ("open", {path})).text; };
  const ask = async (q) => callJ("lsp_query", Object.assign({root: cwd || "", kind: "calls", dir, confirm: "1"}, q));
  const row = (it, at, depth, holder) => {
    const kids = el("div", {}), exp = el("button", {className: "btn sm", textContent: "▸", title: "Espandi", style: "min-width:24px"});
    let open = false;
    exp.onclick = async (e) => {
      e.stopPropagation();
      if (open) { kids.textContent = ""; open = false; exp.textContent = "▸"; return; }
      if (depth > 12) { toast("Livello massimo raggiunto."); return; }
      exp.textContent = "…";
      try {
        const r = await ask({path: it.path, text: await textOf(it.path), line: String(it.line - 1), col: String(it.col || 0)});
        kids.textContent = ""; r.calls.forEach((c) => row(c.item, c.at, depth + 1, kids));
        if (!r.calls.length) kids.appendChild(el("div", {className: "note", style: "padding-left:" + (30 + depth * 18) + "px", textContent: "(nessuna)"}));
        open = true; exp.textContent = "▾";
      } catch (er) { exp.textContent = "▸"; toast(er.message); }
    };
    const where = dir === "in" && at && at.length ? baseName(it.path) + ":" + at.join(",") : baseName(it.path) + ":" + it.line;
    holder.appendChild(el("div", {className: "item", style: "padding-left:" + (6 + depth * 18) + "px", title: it.path + (it.detail ? " — " + it.detail : ""), onclick: () => closeModal && closeModal({path: it.path, line: dir === "in" && at && at.length ? at[0] : it.line})},
      [exp, el("span", {}, [navIcon(it.kind), document.createTextNode(it.name)]), el("small", {textContent: where})]));
    holder.appendChild(kids);
  };
  const load = async () => {
    bIn.className = "btn sm" + (dir === "in" ? " primary" : ""); bOut.className = "btn sm" + (dir === "out" ? " primary" : "");
    box.textContent = ""; info.textContent = i.name + ": analisi in corso…";
    const p = lspPos(t.ta);
    try {
      const r = await ask({path: t.path, text: t.ta.value, line: String(p.line), col: String(p.col)});
      if (!r.item) { info.textContent = i.name + ": il cursore non è su una funzione o un metodo."; return; }
      box.appendChild(el("div", {className: "item"}, [el("b", {textContent: r.item.name}), el("small", {textContent: baseName(r.item.path) + ":" + r.item.line})]));
      r.calls.forEach((c) => row(c.item, c.at, 1, box));
      info.textContent = (r.calls.length ? r.calls.length + (dir === "in" ? " chiamanti diretti" : " funzioni chiamate") : "Nessun risultato") + " — " + i.name + ". ▸ espande il livello successivo; clic sul nome per aprire.";
    } catch (e) { info.textContent = e.message; }
  };
  bIn.onclick = () => { dir = "in"; load(); }; bOut.onclick = () => { dir = "out"; load(); };
  load();
  const it = await dialog("Gerarchia delle chiamate", [el("div", {className: "row"}, [bIn, bOut]), box, info], [{label: "Chiudi", value: null}], {wide: true});
  if (it) { if (typeof pushNav === "function") pushNav(); await openFile(it.path, it.line); }
}
