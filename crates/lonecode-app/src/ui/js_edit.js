/* ---------- editor in stile Notepad++: zoom, caratteri speciali, formatta, salvataggio automatico ---------- */
// Zoom: cambia la dimensione del testo dell'editor (impostazione «fontSize», resta dopo il riavvio).
function zoomBy(d) {
  const v = Math.max(8, Math.min(32, Math.round((SET().fontSize + d) * 2) / 2));
  setSetting("fontSize", v); toast("Zoom: " + v + " px" + (v === DEF.fontSize ? " (predefinito)" : ""));
}
function zoomReset() { setSetting("fontSize", DEF.fontSize); toast("Zoom ripristinato: " + DEF.fontSize + " px"); }
document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || !$("modal").hidden) return;
  if (e.key === "+" || e.key === "=" ) { e.preventDefault(); zoomBy(1); }
  else if (e.key === "-" || e.key === "_") { e.preventDefault(); zoomBy(-1); }
  else if (e.key === "0" && !e.shiftKey) { e.preventDefault(); zoomReset(); }
}, true);
document.addEventListener("wheel", (e) => {
  if (!(e.ctrlKey || e.metaKey) || !e.target.closest || !e.target.closest("#code")) return;
  e.preventDefault(); zoomBy(e.deltaY < 0 ? 1 : -1);
}, {passive: false});

// Caratteri speciali: spazi «·», tabulazioni «→», a capo «↵», disegnati sopra il testo
// senza cambiarne la larghezza (solo nel livello colorato, il testo non cambia).
function wsDecorate(html) {
  return html.split(/(<[^>]+>)/).map((part) => part.startsWith("<") ? part :
    part.replace(/ /g, '<span class="ws"> </span>').replace(/\t/g, '<span class="wt">\t</span>').replace(/\n/g, '<span class="wn"></span>\n')).join("");
}
function toggleWs() { setSetting("showWs", !SET().showWs); toast(SET().showWs ? "Caratteri speciali visibili." : "Caratteri speciali nascosti."); }

// Formatta documento: formattatore vero del linguaggio, con anteprima delle differenze.
async function formatDoc() {
  const t = curTab(); if (!t) { toast("Apri un file."); return; }
  if (t.vmap) { toast("Espandi prima i blocchi ripiegati."); return; }
  const a = t.ta, before = a.value;
  setMsg("Formattazione…");
  let r; try { r = await callJ("format_doc", {path: t.path, text: before, ext: t.ext}); } catch (e) { setMsg(""); await showMsg(e.message); return; }
  if (!r.changed) { setMsg(""); toast("Già formattato (" + r.tool + ")."); return; }
  let d; try { d = await callJ("diff2", {at: before, bt: r.text}); } catch (e) { d = null; }
  const v = await dialog("Formatta documento — " + r.tool, [el("p", {className: "note", textContent: "Anteprima delle modifiche proposte da " + r.tool + ". Il file non viene salvato: dopo «Applica» puoi annullare con Ctrl+Z."}), d ? (() => { const box = el("div", {id: "fmtprev", className: "secout", style: "max-height:55vh;overflow:auto"}); box.appendChild(diffView(d, ["Adesso", "Formattato"])); return box; })() : el("div", {textContent: "(anteprima non disponibile)"})],
    [{label: "Annulla", value: null}, {label: "Applica", cls: "primary", value: true}], {wide: true});
  if (!v) { setMsg(""); return; }
  if (a.value !== before) { toast("Il testo è cambiato nel frattempo: rifai «Formatta documento»."); return; }
  replaceRange(a, 0, a.value.length, r.text);   // un solo passo di annulla
  setMsg("Formattato con " + r.tool + ". Ctrl+Z per annullare.");
}

// Salvataggio automatico (spento di default): dopo N secondi senza modifiche,
// oppure quando la finestra perde il fuoco. Mai sopra un file cambiato da un altro
// programma: in quel caso si sospende per quel file e lo si dice.
async function autoSaveTab(t) {
  if (!t || !t.path || t.missing || t.vmap || t.autoBlocked || !isDirty(t) || t.autoBusy) return;
  // dopo «Pulisci codice» l'editor vuoto non si salva da solo: lo decidi tu (Ctrl+S) o riprendi a scrivere
  if (t.clearHold) { if (t.text === "") return; t.clearHold = false; }
  t.autoBusy = true;
  const params = {path: t.path, content: t.text, enc: t.enc, eol: t.eol};
  if (t.mtime) params.mtime = String(t.mtime);
  const r = await api("save", params);
  t.autoBusy = false;
  if (r.ok) {
    const j = JSON.parse(r.text);
    t.saved = t.text; t.metaDirty = false; t.mtime = j.mtime; t.asked = j.mtime;
    renderTabs(); status(); if (typeof onSaved === "function") onSaved(t);
    setMsg("Salvato automaticamente: " + baseName(t.path));
  } else {
    t.autoBlocked = true;
    toast("Salvataggio automatico sospeso per «" + baseName(t.path) + "»: " + (r.error.startsWith("CAMBIATO:") ? "il file è cambiato sul disco. Salva a mano (Ctrl+S) per scegliere cosa fare." : r.error.split("\n")[0]));
  }
}
setInterval(() => {
  const S = SET(); if (S.autoSave !== "delay") return;
  const now = Date.now();
  tabs.forEach((t) => {
    if (t.text !== t._asText) { t._asText = t.text; t._asAt = now; return; }
    if (isDirty(t) && now - (t._asAt || now) >= Math.max(5, S.autoSaveSecs || 30) * 1000) autoSaveTab(t);
  });
}, 2000);
window.addEventListener("blur", () => { if (SET().autoSave === "blur") tabs.forEach((t) => autoSaveTab(t)); });

/* ---------- errori nell'editor: sottolineatura ondulata, segno nel margine, F8 / Maiusc+F8 ---------- */
// I problemi vengono dal pannello Problemi (controllo del file, Esegui, Compila, server dei linguaggi).
function probsOf(t) {
  if (!t || typeof PROB === "undefined") return [];
  return PROB.list.concat(PROB.extra).filter((p) => p.path === t.path && p.line > 0);
}
const probIsWarn = (p) => /warn|avviso|info|note|hint/i.test(p.level || "");
function probOv(t, text) {
  const out = []; if (!t || t.vmap) return out;
  const ps = probsOf(t); if (!ps.length) return out;
  const starts = [0]; for (let i = text.indexOf("\n"); i >= 0 && starts.length < 300000; i = text.indexOf("\n", i + 1)) starts.push(i + 1);
  ps.slice(0, 500).forEach((p) => {
    const ls = starts[p.line - 1]; if (ls == null) return;
    let le = text.indexOf("\n", ls); if (le < 0) le = text.length;
    let s = Math.min(le, ls + Math.max(0, (p.col || 1) - 1)), e;
    if ((p.col || 1) <= 1) { while (s < le && /\s/.test(text[s])) s++; e = le; }
    else { e = s; while (e < le && isW(text[e])) e++; if (e === s) e = Math.min(le, s + 1); }
    if (e > s) out.push({s, e, c: probIsWarn(p) ? "pw" : "pe"});
  });
  return out;
}
function probGutter(g, t) {
  probsOf(t).slice(0, 500).forEach((p) => { const r = lineToRow(t, p.line); if (r >= 0) g.appendChild(el("div", {className: "pm " + (probIsWarn(p) ? "pw" : "pe"), style: "top:" + (E.padT + r * E.lh) + "px;height:" + E.lh + "px", title: p.msg})); });
}
function probRepaint() { if (typeof gutN !== "undefined") gutN = -1; schedulePaint(); updateOv(); }
/* messaggio del problema sotto il cursore, nella barra dei messaggi */
let probLastLine = 0;
function probCaret() {
  const t = curTab(); if (!t || !t.ta) return;
  const ln = lineOf(t.ta.value, t.ta.selectionStart); if (ln === probLastLine) return; probLastLine = ln;
  const p = probsOf(t).find((x) => x.line === ln); if (p) setMsg((probIsWarn(p) ? "Avviso" : "Errore") + " alla riga " + ln + ": " + p.msg);
}
function probGo(dir) {
  const t = curTab(); if (!t) return;
  const ps = probsOf(t).slice().sort((a, b) => a.line - b.line || (a.col || 0) - (b.col || 0));
  if (!ps.length) { toast("Nessun problema segnato in questo file. «Controlla il file» o Compila per cercarli."); return; }
  const ln = lineOf(t.ta.value, t.ta.selectionStart);
  const p = dir > 0 ? (ps.find((x) => x.line > ln) || ps[0]) : (ps.slice().reverse().find((x) => x.line < ln) || ps[ps.length - 1]);
  goLine(p.line); probLastLine = 0; probCaret();
}

/* ---------- selezione multipla: Ctrl+D aggiunge la prossima occorrenza, Ctrl+Maiusc+L tutte; poi si scrive in tutti i punti ---------- */
const MS = {on: false, tab: null, r: [], busy: false};
function msExit() { if (!MS.on) return; MS.on = false; MS.tab = null; MS.r = []; updateOv(); setMsg(" "); }
function msOv() { return MS.on && MS.tab === curTab() ? MS.r.map((x) => (x.e > x.s ? {s: x.s, e: x.e, c: "ms"} : {s: x.s, e: x.s + 1, c: "msc"})) : []; }
function msShow() { setMsg("Selezione multipla: " + MS.r.length + (MS.r.length === 1 ? " punto" : " punti") + " — scrivi per cambiarli tutti insieme · Ctrl+D la prossima · Ctrl+Maiusc+L tutte · Esc per uscire"); updateOv(); }
function msNext(all) {
  const t = curTab(); if (!t || !t.ta) return; if (t.vmap) { foldGuard(); return; }
  const a = t.ta, v = a.value;
  if (!MS.on || MS.tab !== t) {
    let s = a.selectionStart, e = a.selectionEnd;
    if (s === e) { const w = wordAt(v, s); if (!w || w[1] === w[0]) { toast("Metti il cursore su una parola (o seleziona un testo)."); return; } s = w[0]; e = w[1]; }
    if (v.slice(s, e).includes("\n")) { toast("La selezione multipla funziona con testo su una sola riga."); return; }
    MS.on = true; MS.tab = t; MS.r = [{s, e}]; a.setSelectionRange(s, e);
    if (!all) { msShow(); return; }
  }
  const w = v.slice(MS.r[0].s, MS.r[0].e);
  if (!w) { toast("Le selezioni sono vuote: scrivi qualcosa o premi Esc."); return; }
  if (all) MS.r = findAll(v, w, true, false).map((p) => ({s: p, e: p + w.length}));
  else {
    const last = MS.r[MS.r.length - 1]; let p = v.indexOf(w, last.e); if (p < 0) p = v.indexOf(w);
    if (p < 0 || MS.r.some((x) => x.s === p)) { toast("Non ci sono altre occorrenze di «" + w + "»."); return; }
    MS.r.push({s: p, e: p + w.length}); MS.r.sort((x, y) => x.s - y.s);
    a.setSelectionRange(p, p + w.length); goLine(lineOf(v, p)); a.setSelectionRange(p, p + w.length);
  }
  msShow();
}
/* applica la stessa modifica a tutti i punti, con un solo passo di annulla */
function msApply(kind, txt) {
  const t = MS.tab, a = t.ta, v = a.value, r = MS.r.slice().sort((x, y) => x.s - y.s);
  const cuts = r.map((x) => {
    if (kind === "ins") return {s: x.s, e: x.e, t: txt};
    if (x.e > x.s) return {s: x.s, e: x.e, t: ""};
    return kind === "back" ? {s: Math.max(0, x.s - 1), e: x.s, t: ""} : {s: x.s, e: Math.min(v.length, x.s + 1), t: ""};
  });
  for (let i = 1; i < cuts.length; i++) if (cuts[i].s < cuts[i - 1].e) { toast("I punti si sovrappongono: premi Esc."); return; }
  const lo = cuts[0].s, hi = cuts[cuts.length - 1].e;
  let out = "", pos = lo, delta = 0; const nr = [];
  cuts.forEach((c) => { out += v.slice(pos, c.s) + c.t; const at = c.s + delta + c.t.length; nr.push({s: at, e: at}); delta += c.t.length - (c.e - c.s); pos = c.e; });
  out += v.slice(pos, hi);
  MS.busy = true; replaceRange(a, lo, hi, out); MS.busy = false;
  MS.r = nr; const l = nr[nr.length - 1]; a.setSelectionRange(l.s, l.s); msShow();
}
function msKey(e) {
  if (!MS.on) return false;
  if (MS.tab !== curTab()) { msExit(); return false; }
  if (/^(Shift|Control|Alt|Meta|CapsLock)$/.test(e.key)) return false;
  if (e.key === "Escape") { e.preventDefault(); msExit(); return true; }
  if (e.ctrlKey || e.metaKey || e.altKey) { if (!/^[dDlL]$/.test(e.key)) msExit(); return false; }
  if (e.key === "Backspace") { e.preventDefault(); msApply("back"); return true; }
  if (e.key === "Delete") { e.preventDefault(); msApply("del"); return true; }
  if (e.key.length === 1) { e.preventDefault(); msApply("ins", e.key); return true; }
  msExit(); return false;
}
function msInstall(a) {
  a.addEventListener("paste", (e) => { if (!MS.on || MS.tab !== curTab()) return; const x = ((e.clipboardData && e.clipboardData.getData("text")) || "").replace(/\r\n?/g, "\n"); if (!x) return; e.preventDefault(); msApply("ins", x); });
  a.addEventListener("mousedown", () => msExit());
  a.addEventListener("input", () => { if (MS.on && !MS.busy) msExit(); });
}
