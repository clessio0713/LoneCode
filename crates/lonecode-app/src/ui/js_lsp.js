"use strict";
/* ===================== Language Server (LSP): definizione, riferimenti, info, rinomina, diagnostica, completamento =====================
   Usa i server veri dei linguaggi già installati (pyright, rust-analyzer, gopls, typescript-language-server, clangd).
   Parte solo dopo la tua conferma. Se il server non c'è o non risponde, resta la ricerca testuale e lo dice. */
const LSP = {ok: {}, info: {}};
async function lspInfo(t) {
  if (!t || !t.path) return null;
  try { const i = await callJ("lsp_info", {path: t.path}); return i && i.supported ? i : null; } catch (e) { return null; }
}
/* true se il server per questo file è installato e (già acceso oppure confermato ora) */
async function lspReady(t, ask) {
  const i = await lspInfo(t); if (!i || !i.installed) return null;
  if (!i.running && !LSP.ok[i.name]) {
    if (!ask) return null;
    if (!(await confirmBox("Avviare " + i.name + "?", "LoneCode avvierà «" + i.name + "» in background, il server dei linguaggi ufficiale per questo tipo di file. Gira con i tuoi permessi sulla cartella del progetto e viene chiuso quando esci. Senza, resta la ricerca testuale.", "Avvia"))) return null;
  }
  LSP.ok[i.name] = true; return i;
}
function lspPos(a) {
  const s = a.selectionStart, ls = a.value.lastIndexOf("\n", s - 1) + 1;
  return {line: lineOf(a.value, s) - 1, col: s - ls};
}
function offsetOf(text, line, ch) { let p = 0; for (let i = 0; i < line; i++) { const n = text.indexOf("\n", p); if (n < 0) return text.length; p = n + 1; } return Math.min(p + ch, text.length); }
/* null = server non disponibile (si usa il metodo testuale); altrimenti la risposta vera del server */
async function lspAsk(kind, extra, ask) {
  const t = curTab(); if (!t) return null;
  const i = await lspReady(t, ask !== false); if (!i) return null;
  const a = edTa(), p = lspPos(a);
  setMsg(i.name + ": analisi in corso…");
  try {
    const r = await callJ("lsp_query", Object.assign({path: t.path, text: a.value, root: cwd || "", kind, line: p.line, col: p.col, confirm: "1"}, extra || {}));
    setMsg(""); return {server: i.name, data: r};
  } catch (e) { setMsg(""); toast(e.message); return {server: i.name, error: e.message}; }
}
async function lspPick(title, list) {
  const box = el("div", {className: "plist"});
  list.slice(0, 200).forEach((d) => box.appendChild(el("div", {onclick: () => { closeModal && closeModal(d); }}, [el("span", {textContent: baseName(d.path) + ":" + d.line + "  " + d.preview.slice(0, 80)}), el("small", {textContent: dirOf(d.path).split(/[\\/]/).slice(-2).join("/")})])));
  return dialog(title, [box], [{label: "Chiudi", value: null}], {wide: true});
}
async function lspDefinition() {
  const r = await lspAsk("definition"); if (!r) return false;
  if (r.error) return true;
  if (!r.data.length) { toast(r.server + " non trova una definizione per questo simbolo."); return true; }
  const d = r.data.length === 1 ? r.data[0] : await lspPick("Definizioni (" + r.data.length + ") — " + r.server, r.data);
  if (d) { pushNav && pushNav(); await openFile(d.path, d.line); }
  return true;
}
async function lspReferences() {
  const r = await lspAsk("references"); if (!r) return false;
  if (r.error) return true;
  if (!r.data.length) { toast(r.server + " non trova riferimenti."); return true; }
  const d = await lspPick("Riferimenti (" + r.data.length + ") — " + r.server, r.data);
  if (d) openFile(d.path, d.line);
  return true;
}
async function lspHover() {
  const r = await lspAsk("hover"); if (!r) { localSymbolInfo(); return; }
  if (r.error) return;
  const t = r.data.text; if (!t) { toast(r.server + ": nessuna informazione per questo simbolo."); return; }
  showText("Informazioni (" + r.server + ")", t, false);
}
async function lspRename() {
  const t = curTab(); if (!t) return false;
  const i = await lspReady(t, true); if (!i) return false;
  const w = wordUnderCaret(); if (!w) { toast("Metti il cursore sul nome da rinominare."); return true; }
  const nn = await askText("Rinomina «" + w + "» (" + i.name + ")", "Nuovo nome", w, "Rinomina semantica: cambia solo i riferimenti a questo simbolo, non commenti o stringhe. Vedrai cosa cambia prima di applicare; non salva da solo.");
  if (!nn || nn === w) return true;
  const r = await lspAsk("rename", {new_name: nn}); if (!r || r.error) return true;
  const files = r.data.files.filter((f) => f.edits.length);
  if (!files.length) { toast(i.name + " non può rinominare questo simbolo."); return true; }
  if (!(await lspApplyFiles("Conferma la rinomina", files))) return true;
  toast("Rinominato «" + w + "» → «" + nn + "» in " + files.length + " file. Non salvato: Ctrl+Z annulla.");
  return true;
}
/* anteprima e applicazione delle modifiche proposte da un server (rinomina, azioni rapide):
   si vede la differenza di ogni file, poi le modifiche vanno nell'editor (Ctrl+Z annulla), senza salvare */
async function lspApplyFiles(title, files, note) {
  files = files.filter((f) => f.edits && f.edits.length);
  if (!files.length) return false;
  const texts = [];
  for (const f of files) {
    const tab = tabs.find((x) => samePath(x.path, f.path)); let text;
    if (tab) text = tab.ta.value; else { try { text = (await callJ("open", {path: f.path})).text; } catch (e) { toast("Non riesco a leggere " + f.path); return false; } }
    const ed = f.edits.map((e) => ({s: offsetOf(text, e.sl, e.sc), e: offsetOf(text, e.el, e.ec), t: e.text})).sort((a, b) => b.s - a.s || b.e - a.e);
    let nt = text; ed.forEach((e) => { nt = nt.slice(0, e.s) + e.t + nt.slice(e.e); });
    if (nt !== text) texts.push({f, tab, text, nt});
  }
  if (!texts.length) { toast("Niente da cambiare."); return false; }
  const kids = note ? [el("p", {className: "note", textContent: note})] : [];
  for (const x of texts) { kids.push(el("p", {textContent: baseName(x.f.path) + ": " + x.f.edits.length + " modifiche"})); kids.push(diffNode(await call("diff_text", {a: x.text, b: x.nt}))); }
  kids.push(el("div", {className: "note", textContent: "Le modifiche vanno nell'editor e non vengono salvate: Ctrl+Z annulla."}));
  if (!(await dialog(title, kids, [{label: "Annulla", value: false}, {label: "Applica", cls: "primary", value: true}], {wide: true}))) return false;
  for (const x of texts) {
    let tab = x.tab; if (!tab) { await openFile(x.f.path); tab = tabs.find((y) => samePath(y.path, x.f.path)); }
    if (!tab) continue; activate(tabs.indexOf(tab)); replaceRange(tab.ta, 0, tab.ta.value.length, x.nt);
  }
  return true;
}
/* azioni rapide del server (correzioni, refactoring) sulla selezione o sulla riga del cursore */
async function lspCodeActionsList(t, ask) {
  const i = await lspReady(t, ask); if (!i) return null;
  const a = t.ta, v = a.value, s = a.selectionStart, e = a.selectionEnd;
  const ls = v.lastIndexOf("\n", s - 1) + 1, le = v.lastIndexOf("\n", e - 1) + 1;
  try {
    const l = await callJ("lsp_query", {path: t.path, text: v, root: cwd || "", kind: "codeactions", line: lineOf(v, s) - 1, col: s - ls, end_line: lineOf(v, e) - 1, end_col: e - le, confirm: "1"});
    return {server: i.name, list: l.filter((x) => !x.disabled)};
  } catch (err) { return {server: i.name, error: err.message, list: []}; }
}
async function lspRunAction(t, server, x) {
  setMsg(server + ": preparo «" + x.title + "»…");
  let r; try { r = await callJ("lsp_query", {path: t.path, text: t.ta.value, root: cwd || "", kind: "codeaction_apply", index: String(x.i), confirm: "1"}); } catch (e) { setMsg(""); showMsg(e.message); return; } finally { setMsg(""); }
  const note = r.skipped ? "Il server chiede anche di creare, rinominare o cancellare " + r.skipped + " file: LoneCode non lo fa da solo, mostra solo le modifiche al testo." : "";
  if (!r.files.length) { toast(server + ": «" + x.title + "» non cambia il testo." + (r.skipped ? " " + note : "")); return; }
  if (await lspApplyFiles(x.title + " (" + server + ")", r.files, note)) toast("«" + x.title + "» applicata. Non salvato: Ctrl+Z annulla.");
}
async function lspCodeActions() {
  const t = curTab(); if (!t || !t.ta) { toast("Apri un file."); return; }
  const i = await lspInfo(t);
  if (!i) { toast("Per questo tipo di file non c'è un server dei linguaggi previsto: restano le correzioni rapide di LoneCode (Ctrl+.)."); return; }
  if (!i.installed) { lspServersDialog(); return; }
  setMsg(i.name + ": cerco le azioni…");
  const r = await lspCodeActionsList(t, true); setMsg("");
  if (!r) return;
  if (r.error) { showMsg(r.server + ": " + r.error); return; }
  if (!r.list.length) { toast(r.server + " non propone azioni qui (prova sulla riga di un errore o selezionando del codice)."); return; }
  const box = el("div", {className: "plist"});
  r.list.forEach((x) => box.appendChild(el("div", {onclick: () => closeModal && closeModal(x)}, [el("span", {textContent: (x.preferred ? "★ " : "") + x.title}), el("small", {textContent: x.kind})])));
  const x = await dialog("Azioni di " + r.server, [box, el("div", {className: "note", textContent: "Proposte dal server del linguaggio. Prima di applicarle vedi le differenze."})], [{label: "Chiudi", value: null}], {wide: true});
  if (x) lspRunAction(t, r.server, x);
}
async function lspOrganizeImports() {
  const t = curTab(); if (!t || !t.ta) { toast("Apri un file."); return; }
  const i = await lspInfo(t);
  if (!i || !i.installed) { toast("Serve il server dei linguaggi di questo file: intanto c'è «Organizza gli import» di LoneCode in Correzioni rapide (Ctrl+.)."); return; }
  const r = await lspAsk("organize_imports"); if (!r || r.error) return;
  if (!r.data.files.length) { toast(r.server + ": gli import sono già in ordine."); return; }
  if (await lspApplyFiles("Organizza gli import (" + r.server + ")", r.data.files)) toast("Import organizzati. Non salvato: Ctrl+Z annulla.");
}
/* server dei linguaggi: quali sono previsti, installati, accesi; ferma o riavvia; come installarli */
async function lspServersDialog() {
  let l; try { l = await callJ("lsp_servers"); } catch (e) { showMsg(e.message); return; }
  const box = el("div", {className: "plist"});
  const draw = () => {
    box.textContent = "";
    l.forEach((s) => {
      const st = s.running ? "acceso" : s.path ? "installato" : "non installato";
      const kids = [el("span", {className: "path", textContent: s.name + "  ·  ." + s.exts.join(" .") + "  ·  " + st + (s.tested ? "" : "  ·  non ancora provato da LoneCode")})];
      if (s.running) kids.push(el("button", {className: "btn sm", textContent: "Ferma", title: "Si riavvia (con la tua conferma) alla prossima richiesta", onclick: async () => { try { toast(await call("lsp_stop", {name: s.name})); LSP.ok[s.name] = false; l = await callJ("lsp_servers"); draw(); } catch (e) { showMsg(e.message); } }}));
      if (s.running && s.log) kids.push(el("button", {className: "btn sm", textContent: "Messaggi", onclick: () => showText(s.name + ": messaggi del server", s.log, false)}));
      if (!s.path) kids.push(el("button", {className: "btn sm", textContent: "Come installarlo", onclick: () => showText("Installare " + s.name, "Si installa con:\n\n" + s.install + "\n\nDopo l'installazione riapri LoneCode (o il terminale) perché trovi il programma nel PATH.", false)}));
      box.appendChild(el("div", {className: "row2"}, kids));
      if (s.path) box.appendChild(el("div", {className: "note", textContent: s.path}));
      if (s.error) box.appendChild(el("div", {className: "note", style: "color:var(--err2)", textContent: "Ultimo errore: " + s.error}));
    });
  };
  draw();
  await dialog("Server dei linguaggi (LSP)", [box, el("div", {className: "note", textContent: "Danno definizione, riferimenti, informazioni, completamento, rinomina, azioni rapide e diagnostica precisi. LoneCode usa i server veri installati sul computer e li avvia solo dopo la tua conferma; senza, resta la ricerca testuale. «Non ancora provato» vuol dire che LoneCode li sa avviare ma non li ha verificati con test automatici."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
/* diagnostica dal server: se è già acceso (o l'utente conferma, quando chiede lui il controllo) */
async function lspDiag(t, ask) {
  const i = await lspReady(t, ask); if (!i) return null;
  try {
    const r = await callJ("lsp_query", {path: t.path, text: t.ta ? t.ta.value : t.text, root: cwd || "", kind: "diagnostics", line: 0, col: 0, confirm: "1", secs: ask ? "25" : "6"});
    return {server: i.name, published: r.published, items: r.items.map((x) => ({level: x.level, line: x.line, col: x.col, msg: x.msg + (x.code ? " [" + x.code + "]" : ""), path: t.path, src: x.source || i.name}))};
  } catch (e) { return {server: i.name, error: e.message, items: []}; }
}
/* completamento: i suggerimenti del server sostituiscono quelli testuali quando arrivano (solo Ctrl+Spazio) */
let lspAcSeq = 0;
async function lspComplete(t, prefix) {
  const i = await lspInfo(t); if (!i || !i.installed || (!i.running && !LSP.ok[i.name])) return;
  const seq = ++lspAcSeq, a = t.ta, pos = a.selectionStart, p = lspPos(a);
  try {
    const r = await callJ("lsp_query", {path: t.path, text: a.value, root: cwd || "", kind: "completion", line: p.line, col: p.col, confirm: "1"});
    if (seq !== lspAcSeq || curTab() !== t || a.selectionStart !== pos) return;
    const items = r.filter((x) => x.insert.toLowerCase().startsWith(prefix.toLowerCase()) && /^[A-Za-z_$][\w$]*$/.test(x.insert)).slice(0, 12).map((x) => ({w: x.insert, src: i.name, sig: x.detail || ""}));
    if (!items.length) return;
    AC.items = items; AC.sel = 0; AC.prefix = prefix; AC.open = true; acRender(); acPlace();
  } catch (e) { /* resta la lista testuale */ }
}

/* ---------- indietro / avanti tra le posizioni (dopo «vai alla definizione» e simili) ---------- */
const NAVH = {back: [], fwd: []};
function navHere() { const t = curTab(), a = edTa(); return t && a ? {path: t.path, pos: a.selectionStart} : null; }
function pushNav() { const h = navHere(); if (!h) return; const l = NAVH.back[NAVH.back.length - 1]; if (!l || l.path !== h.path || Math.abs(l.pos - h.pos) > 0) NAVH.back.push(h); if (NAVH.back.length > 50) NAVH.back.shift(); NAVH.fwd = []; }
async function navJump(dir) {
  const from = dir < 0 ? NAVH.back : NAVH.fwd, to = dir < 0 ? NAVH.fwd : NAVH.back;
  const target = from.pop(); if (!target) { toast(dir < 0 ? "Nessuna posizione precedente." : "Nessuna posizione successiva."); return; }
  const h = navHere(); if (h) to.push(h);
  const t = await openFile(target.path); if (!t) return;
  const a = edTa(); if (a) { a.focus(); const p = Math.min(target.pos, a.value.length); a.setSelectionRange(p, p); goLine(lineOf(a.value, p)); }
}
