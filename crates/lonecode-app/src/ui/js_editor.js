/* ===================== Editor: minimappa, vista divisa modificabile, cronologia degli appunti,
   formattazione della selezione ===================== */

/* ---------- minimappa: la forma del file a destra, con la zona visibile; clic o trascina per scorrere ---------- */
const MM = {q: false, key: "", rows: null, text: null, drag: false};
function mmOn() { return SET().minimap !== false && document.body.dataset.mode !== "beginner"; }
function mmSchedule() { if (MM.q) return; MM.q = true; requestAnimationFrame(() => { MM.q = false; mmDraw(); }); }
/* rientro e lunghezza di ogni riga (ricalcolati solo quando il testo cambia) */
function mmRows(text) {
  if (MM.text === text && MM.rows) return MM.rows;
  const tab = SET().tab, out = [];
  let i = 0;
  while (i <= text.length) {
    let j = text.indexOf("\n", i); if (j < 0) j = text.length;
    let ind = 0, k = i;
    for (; k < j; k++) { const c = text.charCodeAt(k); if (c === 32) ind++; else if (c === 9) ind += tab; else break; }
    const t = text.slice(k, Math.min(j, k + 3));
    out.push([ind, ind + (j - k), /^(#|\/\/|--|;|\*|\/\*|')/.test(t) ? 1 : 0]);
    i = j + 1; if (out.length > 400000) break;
  }
  MM.text = text; MM.rows = out; return out;
}
/* 2 pixel per riga, come negli altri IDE; se il file è più lungo della minimappa, questa scorre insieme all'editor */
function mmGeom(c, n, a) {
  const H = c.clientHeight, lh = 2, total = n * lh;
  const max = Math.max(1, a.scrollHeight - a.clientHeight), off = total > H ? Math.min(1, a.scrollTop / max) * (total - H) : 0;
  return {H, lh, off};
}
function mmDraw() {
  const c = $("minimap"); if (!c) return;
  const t = curTab(), show = mmOn() && !!t && !!t.ta;
  c.hidden = !show; if (!show) return;
  const W = c.clientWidth, dpr = window.devicePixelRatio || 1, a = t.ta;
  const rows = mmRows(a.value), g = mmGeom(c, rows.length, a);
  if (c.width !== Math.round(W * dpr) || c.height !== Math.round(g.H * dpr)) { c.width = Math.round(W * dpr); c.height = Math.round(g.H * dpr); }
  const x = c.getContext("2d"); x.setTransform(dpr, 0, 0, dpr, 0, 0); x.clearRect(0, 0, W, g.H);
  const cs = getComputedStyle(document.documentElement), txt = cs.getPropertyValue("--text").trim() || "#ddd", mut = cs.getPropertyValue("--muted").trim() || "#888";
  const cw = Math.min(1.3, (W - 8) / 80), i0 = Math.floor(g.off / g.lh), i1 = Math.min(rows.length, i0 + Math.ceil(g.H / g.lh) + 1);
  for (let i = i0; i < i1; i++) {
    const r = rows[i]; if (r[1] <= r[0]) continue;
    x.globalAlpha = r[2] ? 0.35 : 0.6; x.fillStyle = r[2] ? mut : txt;
    x.fillRect(4 + r[0] * cw, i * g.lh - g.off, Math.max(1, Math.min(W - 8 - r[0] * cw, (r[1] - r[0]) * cw)), 1.4);
  }
  x.globalAlpha = 1;
  if (DBG && DBG.id && DBG.line && samePath(DBG.path, t.path)) { x.fillStyle = "rgba(255,210,74,.8)"; x.fillRect(0, Math.max(0, lineToRow(t, DBG.line)) * g.lh - g.off, W, 3); }
  const first = Math.max(0, (a.scrollTop) / E.lh), vis = a.clientHeight / E.lh;
  x.fillStyle = "rgba(255,255,255,.10)"; x.strokeStyle = "rgba(253,130,1,.55)";
  const vy = first * g.lh - g.off, vh = Math.max(8, vis * g.lh);
  x.fillRect(0, vy, W, vh); x.strokeRect(0.5, vy + 0.5, W - 1, vh - 1);
}
function mmScrollTo(ev) {
  const c = $("minimap"), t = curTab(); if (!t || !t.ta) return;
  const rows = mmRows(t.ta.value), g = mmGeom(c, rows.length, t.ta), y = ev.clientY - c.getBoundingClientRect().top;
  const row = Math.max(0, Math.min(rows.length - 1, (y + g.off) / g.lh));
  t.ta.scrollTop = Math.max(0, row * E.lh - t.ta.clientHeight / 2); syncScroll(); mmSchedule();
}
(function () {
  const c = $("minimap"); if (!c) return;
  c.addEventListener("mousedown", (e) => { MM.drag = true; mmScrollTo(e); e.preventDefault(); });
  window.addEventListener("mousemove", (e) => { if (MM.drag) mmScrollTo(e); });
  window.addEventListener("mouseup", () => { MM.drag = false; });
  c.addEventListener("wheel", (e) => { const t = curTab(); if (t && t.ta) { t.ta.scrollTop += e.deltaY; syncScroll(); } e.preventDefault(); }, {passive: false});
  window.addEventListener("resize", mmSchedule);
})();
function mmToggle() { setSetting("minimap", !(SET().minimap !== false)); mmSchedule(); toast(SET().minimap !== false ? "Minimappa visibile." : "Minimappa nascosta."); }

/* ---------- vista divisa modificabile: lo stesso testo della scheda, scritto da due parti ---------- */
function splitTab() { return tabs.find((x) => x.path === SPLIT.path); }
/* dalla vista divisa alla scheda: si sostituisce solo il pezzo cambiato, così l'editor principale non perde posizione */
function splitInput() {
  const t = splitTab(), s = $("splitta"); if (!t || !t.ta) return;
  if (t.vmap) { s.value = t.ta.value; toast("Il file ha blocchi ripiegati: espandili per modificarlo dalla vista divisa."); return; }
  const o = t.ta.value, n = s.value; if (o === n) return;
  let p = 0; const m = Math.min(o.length, n.length);
  while (p < m && o.charCodeAt(p) === n.charCodeAt(p)) p++;
  let q = 0; while (q < m - p && o.charCodeAt(o.length - 1 - q) === n.charCodeAt(n.length - 1 - q)) q++;
  splitApply(t, p, o.length - q, n.slice(p, n.length - q));
}
/* la modifica passa dal campo della scheda con insertText: entra nel suo «annulla», così Ctrl+Z vale da tutte e due le parti */
function splitApply(t, from, to, text) {
  const s = $("splitta"), sp = s.selectionStart, sq = s.selectionEnd, stop = s.scrollTop, a = t.ta, at = a.scrollTop, as = a.selectionStart, ae = a.selectionEnd;
  if (a.offsetParent === null) {
    /* la scheda non è quella in primo piano (il suo campo è nascosto): si cambia il testo direttamente;
       Ctrl+Z nella vista divisa usa allora l'annulla della vista divisa stessa */
    a.setRangeText(text, from, to, "preserve"); onInput(t); acClose(); splitPaint(t); return;
  }
  SPLIT.busy = true;
  try {
    a.focus({preventScroll: true}); a.setSelectionRange(from, to);
    if (!document.execCommand("insertText", false, text)) { a.setRangeText(text, from, to, "end"); a.dispatchEvent(new Event("input", {bubbles: true})); }
    const d = text.length - (to - from);
    if (as >= to) a.setSelectionRange(as + d, ae + d); else if (ae <= from) a.setSelectionRange(as, ae);
    a.scrollTop = at;
  } finally {
    s.focus({preventScroll: true}); if (s.value !== a.value) s.value = a.value; s.setSelectionRange(sp, sq); s.scrollTop = stop; SPLIT.busy = false;
  }
  acClose(); splitPaint(t);
}
/* annulla / ripeti nella vista divisa: si usano quelli della scheda */
function splitUndo(redo) {
  const t = splitTab(), s = $("splitta"); if (!t || !t.ta) return;
  const sp = s.selectionStart, top = s.scrollTop;
  SPLIT.busy = true;
  try { t.ta.focus({preventScroll: true}); document.execCommand(redo ? "redo" : "undo"); }
  finally { s.focus({preventScroll: true}); s.value = t.ta.value; s.setSelectionRange(Math.min(sp, s.value.length), Math.min(sp, s.value.length)); s.scrollTop = top; SPLIT.busy = false; }
  acClose(); splitPaint(t);
}
function splitPaint(t) {
  const text = t.ta.value, n = text.split("\n").length;
  $("splittext").innerHTML = highlight(text, t.ext) + "\n ";
  const a = new Array(n); for (let i = 0; i < n; i++) a[i] = i + 1; $("splitgut").textContent = a.join("\n");
  splitSync();
}
function splitSync() { const s = $("splitta"); $("splittext").scrollTop = $("splitgut").scrollTop = s.scrollTop; $("splittext").scrollLeft = s.scrollLeft; }
(function () {
  const s = $("splitta"); if (!s) return;
  s.addEventListener("input", splitInput);
  /* Ctrl+S nella vista divisa salva il file della vista divisa (non la scheda in primo piano) */
  document.addEventListener("keydown", (e) => {
    if (e.target === s && (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") { e.preventDefault(); e.stopImmediatePropagation(); const t = splitTab(); if (t) saveTab(t); }
  }, true);
  s.addEventListener("scroll", splitSync);
  s.addEventListener("keydown", (e) => {
    if (e.key === "Tab" && !e.ctrlKey && !e.altKey) { e.preventDefault(); document.execCommand("insertText", false, " ".repeat(SET().tab)); }
    else if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === "z" || e.key.toLowerCase() === "y") && splitTab() && splitTab().ta.offsetParent !== null) { e.preventDefault(); e.stopPropagation(); splitUndo(e.key.toLowerCase() === "y" || e.shiftKey); }
  });
})();

/* ---------- cronologia degli appunti: gli ultimi 20 testi copiati o tagliati nell'editor, solo in memoria ---------- */
const CLIPS = [];
function clipNote(text) {
  if (!text || text.length > 200000) return;
  const i = CLIPS.indexOf(text); if (i >= 0) CLIPS.splice(i, 1);
  CLIPS.unshift(text); if (CLIPS.length > 20) CLIPS.length = 20;
}
document.addEventListener("copy", () => { const a = document.activeElement; if (a && a.tagName === "TEXTAREA" && a.selectionEnd > a.selectionStart) clipNote(a.value.slice(a.selectionStart, a.selectionEnd)); }, true);
document.addEventListener("cut", () => { const a = document.activeElement; if (a && a.tagName === "TEXTAREA" && a.selectionEnd > a.selectionStart) clipNote(a.value.slice(a.selectionStart, a.selectionEnd)); }, true);
async function clipHistory() {
  const t = curTab(); if (!t || !t.ta) { toast("Apri un file."); return; }
  if (!CLIPS.length) { toast("La cronologia degli appunti è vuota: copia (Ctrl+C) o taglia (Ctrl+X) del testo nell'editor."); return; }
  const box = el("div", {className: "plist"});
  CLIPS.forEach((c, i) => {
    const first = c.split("\n"), lab = first[0].trim().slice(0, 90) || "(spazi)";
    box.appendChild(el("div", {title: c.slice(0, 600), onclick: () => closeModal && closeModal(i)}, [el("span", {className: "mono", textContent: (i < 9 ? (i + 1) + ".  " : "") + lab}), el("small", {textContent: first.length > 1 ? first.length + " righe" : c.length + " caratteri"})]));
  });
  const v = await dialog("Cronologia degli appunti", [box, el("div", {className: "note", textContent: "Gli ultimi 20 testi copiati o tagliati nell'editor in questa sessione. Restano solo in memoria (non vanno sul disco, perché potrebbero contenere password) e spariscono chiudendo LoneCode."})],
    [{label: "Svuota", value: "clear"}, {label: "Chiudi", cls: "primary", value: null}], {wide: true});
  if (v === "clear") { CLIPS.length = 0; toast("Cronologia degli appunti svuotata."); return; }
  if (typeof v === "number" && CLIPS[v] != null) { const a = t.ta; a.focus(); ins(a, CLIPS[v]); }
}

/* ---------- formatta solo la selezione con il server dei linguaggi ---------- */
async function formatSelection() {
  const t = curTab(); if (!t || !t.ta) { toast("Apri un file."); return; }
  const a = t.ta, v = a.value; let s = a.selectionStart, e = a.selectionEnd;
  if (s === e) { toast("Seleziona le righe da formattare (per tutto il file c'è «Formatta il documento»)."); return; }
  const i = await lspInfo(t);
  if (!i) { toast("Per questo tipo di file non c'è un server dei linguaggi: usa «Formatta il documento»."); return; }
  if (!i.installed) { lspServersDialog(); return; }
  const ls = v.lastIndexOf("\n", s - 1) + 1, le = v.lastIndexOf("\n", e - 1) + 1;
  const r = await lspAsk("range_format", {line: lineOf(v, s) - 1, col: s - ls, end_line: lineOf(v, e) - 1, end_col: e - le, tab: String(SET().tab), spaces: "1"});
  if (!r || r.error) return;
  if (!r.data.files.length) { toast(r.server + ": la selezione è già formattata."); return; }
  if (await lspApplyFiles("Formatta la selezione (" + r.server + ")", r.data.files)) toast("Selezione formattata. Non salvato: Ctrl+Z annulla.");
}
