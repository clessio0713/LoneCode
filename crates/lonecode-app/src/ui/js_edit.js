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
