/* ===================== Punto 7: funzioni in stile Notepad++ ===================== */

/* ---------- Sostituisci nei file (dalla scheda Cerca): anteprima, conferma, cronologia ---------- */
function srchRegex() {
  const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  let src = SRCH.re ? SRCH.q : esc(SRCH.q);
  if (SRCH.ww) src = "\\b(?:" + src + ")\\b";
  return new RegExp(src, "g" + (SRCH.ci ? "i" : "") + "u");
}
async function replaceInFiles() {
  if (!SRCH.last || !SRCH.last.j.results.length) { showMsg("Prima cerca il testo nella scheda Cerca: la sostituzione vale per i file trovati."); return; }
  const j = SRCH.last.j;
  if (SRCH.dirty) { showMsg("Hai salvato dei file dopo la ricerca: ripeti «Cerca nei file» prima di sostituire."); return; }
  if (j.shown < j.total || j.cancelled) { showMsg("La ricerca ha più risultati di quelli mostrati (o è stata fermata): restringi la ricerca con i filtri, così la sostituzione riguarda tutti i file trovati."); return; }
  let re; try { re = srchRegex(); } catch (e) { showMsg("Espressione regolare non valida: " + e.message); return; }
  const rep = await askText("Sostituisci nei file", "Sostituisci «" + SRCH.q + "» con (vuoto = cancella)" + (SRCH.re ? ". Con le espressioni regolari $1, $2… sono i gruppi" : ""), "", "Vedrai l'anteprima prima di cambiare qualcosa.");
  if (rep === null || rep === undefined) return;
  const paths = [...new Set(j.results.map((h) => h.path))];
  if (paths.length > 500) { showMsg("Troppi file (" + paths.length + "): restringi la ricerca."); return; }
  setMsg("Preparo l'anteprima…");
  const plan = [];
  for (const path of paths) {
    const tab = tabs.find((t) => t.path === path);
    let text, meta = null;
    if (tab) text = tab.ta ? tab.ta.value : tab.text;
    else { try { meta = await callJ("open", {path}); text = meta.text; } catch (e) { plan.push({path, error: e.message}); continue; } }
    let n = 0; re.lastIndex = 0;
    const nt = text.replace(re, (...m) => { n++; return SRCH.re ? m[0].replace(new RegExp(re.source, re.flags.replace("g", "")), rep) : rep; });
    if (n) plan.push({path, tab, meta, text, nt, n});
  }
  setMsg("");
  const ok = plan.filter((p) => !p.error), bad = plan.filter((p) => p.error), tot = ok.reduce((s, p) => s + p.n, 0);
  if (!ok.length) { showMsg("Nessuna sostituzione da fare" + (bad.length ? ": " + bad.map((b) => b.path + " — " + b.error).join("\n") : ".")); return; }
  const box = el("div", {className: "plist"});
  ok.forEach((p) => box.appendChild(el("div", {}, [el("span", {textContent: p.path}), el("small", {textContent: p.n + (p.n === 1 ? " sostituzione" : " sostituzioni") + (p.tab ? " · aperto: cambia nell'editor" : "")})])));
  const first = ok[0]; let dv = null; try { dv = diffNode(await call("diff_text", {a: first.text, b: first.nt})); } catch (e) { /* anteprima facoltativa */ }
  const v = await dialog("Sostituire in " + ok.length + " file?", [el("p", {textContent: tot + " sostituzioni di «" + SRCH.q + "» con «" + rep + "»."}), box,
    dv ? el("div", {}, [el("div", {className: "grp", textContent: "Anteprima: " + baseName(first.path)}), dv]) : "",
    el("div", {className: "note", textContent: "I file chiusi vengono salvati: la versione precedente di ognuno resta nella Cronologia del file (pannello a destra). I file aperti cambiano solo nell'editor: li salvi tu, e Ctrl+Z annulla."}),
    bad.length ? el("div", {className: "err", textContent: "Non leggibili: " + bad.map((b) => baseName(b.path)).join(", ")}) : ""].filter(Boolean),
    [{label: "Annulla", value: false}, {label: "Sostituisci", cls: "primary", value: true}], {wide: true});
  if (!v) return;
  let done = 0; const errs = []; const back = curTab();
  for (const p of ok) {
    // un file aperto si cambia nella sua scheda (attivata prima: il testo va solo lì, e Ctrl+Z lo annulla)
    if (p.tab) { activate(tabs.indexOf(p.tab)); replaceRange(p.tab.ta, 0, p.tab.ta.value.length, p.nt); done++; continue; }
    const r = await api("save", {path: p.path, content: p.nt, enc: p.meta.enc, eol: p.meta.eol, mtime: String(p.meta.mtime)});
    if (r.ok) done++; else errs.push(baseName(p.path) + ": " + r.error.replace(/^CAMBIATO:/, "cambiato da un altro programma, non toccato"));
  }
  if (back && tabs.includes(back)) activate(tabs.indexOf(back));
  SRCH.dirty = true; renderSearch();
  if (errs.length) showMsg("Sostituito in " + done + " file. Non modificati:\n" + errs.join("\n")); else toast("Sostituito in " + done + " file (" + tot + " sostituzioni).");
}

/* ---------- operazioni sulle righe (sulle righe selezionate, o su tutto il file) ---------- */
function linesOp(kind) {
  const t = curTab(); if (!t || !t.ta || foldGuard()) return;
  const a = t.ta, v = a.value, s = a.selectionStart, e = a.selectionEnd;
  const [ls, le] = s === e ? [0, v.length] : lineRange(v, s, e);
  const part = v.slice(ls, le), trail = part.endsWith("\n"), lines = (trail ? part.slice(0, -1) : part).split("\n");
  let out;
  const coll = new Intl.Collator("it", {numeric: true, sensitivity: "base"});
  switch (kind) {
    case "sort": out = lines.slice().sort(coll.compare); break;
    case "sortd": out = lines.slice().sort((x, y) => coll.compare(y, x)); break;
    case "dedup": { const seen = new Set(); out = lines.filter((l) => (seen.has(l) ? false : (seen.add(l), true))); break; }
    case "trim": out = lines.map((l) => l.replace(/[ \t]+$/, "")); break;
    case "join": out = [lines.map((l, i) => (i ? l.trim() : l.replace(/\s+$/, ""))).filter((l, i) => i === 0 || l).join(" ")]; break;
    case "upper": out = [lines.join("\n").toUpperCase()]; break;
    case "lower": out = [lines.join("\n").toLowerCase()]; break;
    case "title": out = [lines.join("\n").toLowerCase().replace(/(^|[\s_\-(["'])(\p{L})/gu, (m, p, c) => p + c.toUpperCase())]; break;
    case "blank": out = lines.filter((l) => l.trim() !== ""); break;
    default: return;
  }
  const nt = out.join("\n") + (trail ? "\n" : "");
  if (nt === part) { toast("Niente da cambiare."); return; }
  replaceRange(a, ls, le, nt); a.setSelectionRange(ls, ls + nt.length);
  const n = part.split("\n").length - nt.split("\n").length;
  toast((s === e ? "Tutto il file" : "Righe selezionate") + ": fatto" + (n > 0 ? " (" + n + " righe in meno)" : "") + ". Ctrl+Z annulla.");
}

/* ---------- segnalibri (come Notepad++): Ctrl+F2 mette/toglie, Alt+F2 / Alt+Maiusc+F2 per spostarsi ---------- */
function bmSet(t) { if (!t.marks) t.marks = new Set(); return t.marks; }
function bmToggle() {
  const t = curTab(); if (!t || !t.ta) return;
  const ln0 = lineOf(t.ta.value, t.ta.selectionStart), ln = t.vmap ? (t.vmap[ln0 - 1] || ln0) : ln0, m = bmSet(t);
  if (m.has(ln)) m.delete(ln); else m.add(ln);
  gutN = -1; schedulePaint(); setMsg(m.has(ln) ? "Segnalibro alla riga " + ln : "Segnalibro tolto dalla riga " + ln);
}
function bmGo(dir) {
  const t = curTab(); if (!t || !t.ta) return;
  const ls = [...bmSet(t)].sort((x, y) => x - y); if (!ls.length) { toast("Nessun segnalibro in questo file (Ctrl+F2 per metterne uno)."); return; }
  const ln = lineOf(t.ta.value, t.ta.selectionStart);
  const to = dir > 0 ? (ls.find((x) => x > ln) || ls[0]) : (ls.slice().reverse().find((x) => x < ln) || ls[ls.length - 1]);
  goLine(to);
}
function bmClear() { const t = curTab(); if (!t) return; bmSet(t).clear(); gutN = -1; schedulePaint(); toast("Segnalibri tolti."); }
async function bmList() {
  const t = curTab(); if (!t) return; const ls = [...bmSet(t)].sort((x, y) => x - y);
  if (!ls.length) { toast("Nessun segnalibro in questo file."); return; }
  const lines = t.text.split("\n"), box = el("div", {className: "plist"});
  ls.forEach((l) => box.appendChild(el("div", {onclick: () => { closeModal && closeModal(l); }}, [el("span", {textContent: "Riga " + l + ":  " + (lines[l - 1] || "").trim().slice(0, 90)})])));
  const v = await dialog("Segnalibri — " + baseName(t.path), [box], [{label: "Chiudi", value: null}]); if (v) goLine(v);
}
function bmGutter(g, t) { if (!t.marks) return; t.marks.forEach((ln) => { const r = lineToRow(t, ln); if (r >= 0) g.appendChild(el("div", {className: "bm", style: "top:" + (E.padT + r * E.lh) + "px;height:" + E.lh + "px", title: "Segnalibro"})); }); }

/* ---------- schede: trascina per riordinarle ---------- */
function tabDragInstall(d, i) {
  d.draggable = true;
  d.ondragstart = (e) => { e.dataTransfer.setData("text/x-lc-tab", String(i)); e.dataTransfer.effectAllowed = "move"; };
  d.ondragover = (e) => { if ([...e.dataTransfer.types].includes("text/x-lc-tab")) { e.preventDefault(); d.classList.add("dragover"); } };
  d.ondragleave = () => d.classList.remove("dragover");
  d.ondrop = (e) => {
    d.classList.remove("dragover"); const from = parseInt(e.dataTransfer.getData("text/x-lc-tab"), 10);
    if (isNaN(from) || from === i) return; e.preventDefault();
    const c = curTab(), t = tabs.splice(from, 1)[0]; tabs.splice(i, 0, t); cur = tabs.indexOf(c); renderTabs(); wsSave();
  };
}
