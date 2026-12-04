
/* ===================== LoneCode: ripiegamento, vista divisa, macro, colonne, simboli, navigazione, correzioni ===================== */
const COL = {on: false, tab: null, a: {l: 0, c: 0}, b: {l: 0, c: 0}, busy: false, drag: false};
const MAC = {rec: null, mute: 0, play: false, last: []};
const SPLIT = {path: ""};

/* ---------- ripiegamento del codice ---------- */
/* Le regioni si ricavano dal testo (parentesi graffe, rientro, #region, titoli Markdown): è un'analisi testuale, non un parser. */
function foldRegions(t) {
  if (t.regText === t.text && t.regs) return t.regs;
  const lines = t.text.split("\n"), regs = new Map(), ext = t.ext, L = LANGS[ext];
  if (t.text.length > 600000) { t.regText = t.text; return (t.regs = regs); }
  const ind = (s) => { let n = 0; for (const c of s) { if (c === " ") n++; else if (c === "\t") n += 4; else break; } return n; };
  const blank = (s) => !s.trim();
  if (ext === "md") {
    const hs = []; lines.forEach((l, i) => { const m = /^(#{1,6})\s/.exec(l); if (m) hs.push([i, m[1].length]); });
    hs.forEach(([i, lv], k) => { let e = lines.length - 1; for (let j = k + 1; j < hs.length; j++) if (hs[j][1] <= lv) { e = hs[j][0] - 1; break; } while (e > i && blank(lines[e])) e--; if (e > i) regs.set(i, e); });
  } else if (L && L.block && L.block[0] === "/*" || ["rs", "go", "java", "c", "cpp", "h", "hpp", "cs", "js", "ts", "jsx", "tsx", "php", "kt", "swift", "dart", "scala", "css", "scss", "json"].includes(ext)) {
    const stack = []; let inBlock = false;
    lines.forEach((raw, i) => {
      let l = raw;
      if (inBlock) { const k = l.indexOf("*/"); if (k < 0) return; l = l.slice(k + 2); inBlock = false; }
      l = l.replace(/\/\*.*?\*\//g, "").replace(/"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`/g, '""');
      const k = l.indexOf("/*"); if (k >= 0) { inBlock = true; l = l.slice(0, k); }
      l = l.replace(/\/\/.*$/, "");
      for (const c of l) {
        if (c === "{" || c === "[" || c === "(") stack.push([c, i]);
        else if (c === "}" || c === "]" || c === ")") { const o = stack.pop(); if (o && o[1] < i && !regs.has(o[1])) regs.set(o[1], i); }
      }
    });
  } else {
    for (let i = 0; i < lines.length; i++) {
      if (blank(lines[i])) continue;
      let j = i + 1; while (j < lines.length && blank(lines[j])) j++;
      if (j >= lines.length || ind(lines[j]) <= ind(lines[i])) continue;
      let e = j; for (let k = j; k < lines.length; k++) { if (blank(lines[k])) continue; if (ind(lines[k]) <= ind(lines[i])) break; e = k; }
      if (e > i) regs.set(i, e);
    }
  }
  /* #region / // region … #endregion */
  const st = []; lines.forEach((l, i) => { if (/^\s*(?:#|\/\/|--|;)?\s*#?region\b/i.test(l) && /region/i.test(l) && !/endregion/i.test(l)) st.push(i); else if (/endregion/i.test(l) && st.length) { const s = st.pop(); if (!regs.has(s)) regs.set(s, i); } });
  t.regText = t.text; t.regs = regs; return regs;
}
const lineToRow = (t, ln) => (t.vmap ? t.vmap.indexOf(ln) : ln - 1);
function foldApply(t) {
  const a = t.ta;
  if (!t.folds || !t.folds.size) {
    if (t.vmap) { const sy = a.scrollTop; a.readOnly = false; a.value = t.text; t.vmap = null; a.scrollTop = sy; $("code").classList.remove("folded"); }
  } else {
    const regs = foldRegions(t), lines = t.text.split("\n"), out = [], map = [];
    for (let i = 0; i < lines.length; i++) {
      if (t.folds.has(i + 1) && regs.has(i)) { const e = regs.get(i); out.push(lines[i] + "  ⋯ " + (e - i) + " righe nascoste"); map.push(i + 1); i = e; }
      else { out.push(lines[i]); map.push(i + 1); }
    }
    t.vmap = map; const sy = a.scrollTop; a.value = out.join("\n"); a.readOnly = true; a.scrollTop = sy;
    $("code").classList.add("folded");
  }
  gutN = -1; schedulePaint(); status();
}
function foldToggleAt(t, ln) {
  const regs = foldRegions(t); if (!regs.has(ln - 1)) return false;
  if (!t.folds) t.folds = new Set();
  if (t.folds.has(ln)) t.folds.delete(ln); else t.folds.add(ln);
  foldApply(t); return true;
}
function foldCurrent(fold) {
  const t = curTab(); if (!t) return; const a = t.ta;
  let ln = t.vmap ? t.vmap[Math.min(lineOf(a.value, a.selectionStart) - 1, t.vmap.length - 1)] : lineOf(a.value, a.selectionStart);
  const regs = foldRegions(t);
  /* risale al blocco più vicino che contiene la riga */
  let best = -1;
  for (const [s, e] of regs) if (s + 1 <= ln && ln <= e + 1 && (fold ? (best < 0 || s > best) : t.folds && t.folds.has(s + 1) && (best < 0 || s > best))) best = s;
  if (best < 0) { toast(fold ? "Qui non c'è un blocco da ripiegare." : "Qui non c'è un blocco ripiegato."); return; }
  if (!t.folds) t.folds = new Set();
  if (fold) t.folds.add(best + 1); else t.folds.delete(best + 1);
  foldApply(t);
}
function foldAll(fold) {
  const t = curTab(); if (!t) return;
  if (fold) { const regs = foldRegions(t); if (!regs.size) { toast("Non trovo blocchi da ripiegare in questo file."); return; } t.folds = new Set([...regs.keys()].map((k) => k + 1)); } else t.folds = new Set();
  foldApply(t);
}
function unfoldFor(t) { if (t && t.vmap) { t.folds = new Set(); foldApply(t); } }
function foldGuard() { const t = curTab(); if (t && t.vmap) { toast("Il codice è ripiegato: per modificarlo espandi i blocchi (Ctrl+Maiusc+])."); return true; } return false; }

/* ---------- vista divisa (secondo file in sola lettura) ---------- */
function splitFill() {
  const sel = $("splitsel"); sel.textContent = "";
  tabs.forEach((t) => sel.appendChild(el("option", {value: t.path, textContent: baseName(t.path)})));
  if (!tabs.some((t) => t.path === SPLIT.path)) SPLIT.path = tabs.length ? tabs[Math.max(0, tabs.length - 1 === cur ? cur - 1 : tabs.length - 1)].path : "";
  sel.value = SPLIT.path;
}
function splitShow(on) {
  if (!on) { $("split").hidden = true; return; }
  if (!tabs.length) { toast("Apri almeno un file."); return; }
  const other = tabs.find((t, i) => i !== cur); SPLIT.path = (other || curTab()).path;
  $("split").hidden = false; splitFill(); splitRefresh();
  if (tabs.length < 2) toast("C'è un solo file aperto: la vista divisa lo mostra due volte. Apri un secondo file e scegli dal menu.");
}
function splitRefresh() {
  if ($("split").hidden) return;
  const t = tabs.find((x) => x.path === SPLIT.path); if (!t) { splitFill(); if (!tabs.some((x) => x.path === SPLIT.path)) { $("split").hidden = true; return; } return splitRefresh(); }
  const text = t.text, n = text.split("\n").length;
  $("splittext").innerHTML = highlight(text, t.ext) + "\n ";
  const a = new Array(n); for (let i = 0; i < n; i++) a[i] = i + 1; $("splitgut").textContent = a.join("\n");
}
$("splitsel").onchange = () => { SPLIT.path = $("splitsel").value; splitRefresh(); };
$("splitx").onclick = () => splitShow(false);
$("splittext").onscroll = () => { $("splitgut").scrollTop = $("splittext").scrollTop; };
function splitToggle() { splitShow($("split").hidden); }
function splitEditThis() { const i = tabs.findIndex((t) => t.path === SPLIT.path); if (i >= 0) activate(i); }

/* ---------- macro: registrano solo modifiche al testo, movimenti del cursore e pochi comandi di modifica ---------- */
const MAC_OK = new Set(["comment", "dup", "delline", "up", "down", "indent", "outdent"]);
function macroRecBadge() { $("macrec").textContent = MAC.rec ? "● REC macro (" + MAC.rec.length + ")" : ""; }
function macroRecord(step) { if (MAC.rec && !MAC.mute && !MAC.play) { MAC.rec.push(step); macroRecBadge(); } }
function macroBeforeInput(e) {
  if (!MAC.rec || MAC.mute || MAC.play) return;
  const it = e.inputType;
  if (it === "insertText" || it === "insertCompositionText") macroRecord({k: "ins", d: e.data || ""});
  else if (it === "insertLineBreak" || it === "insertParagraph") macroRecord({k: "ins", d: "\n"});
  else if (it === "insertFromPaste" || it === "insertFromDrop") macroRecord({k: "ins", d: (e.dataTransfer && e.dataTransfer.getData("text")) || e.data || ""});
  else if (it === "deleteContentBackward") macroRecord({k: "del", f: "back"});
  else if (it === "deleteContentForward") macroRecord({k: "del", f: "fwd"});
  else if (it === "deleteByCut") macroRecord({k: "del", f: "sel"});
  else if (it && it.startsWith("delete")) { toast("Questa cancellazione (" + it + ") non si può registrare nella macro: usa Backspace/Canc."); }
}
document.addEventListener("keydown", (e) => {
  if (!MAC.rec || MAC.play || !e.target || e.target.tagName !== "TEXTAREA" || !$("modal").hidden) return;
  const k = e.key;
  if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(k) && !e.altKey) macroRecord({k: "key", key: k, shift: e.shiftKey, ctrl: e.ctrlKey});
}, true);
function macroStart() {
  if (MAC.rec) { toast("Stai già registrando."); return; }
  MAC.rec = []; macroRecBadge(); setMsg("Registro la macro: scrivi, muovi il cursore, usa i comandi di modifica. Poi «Macro: ferma».");
  const a = edTa(); if (a) a.focus();
}
function macroStop() {
  if (!MAC.rec) { toast("Non stai registrando."); return; }
  MAC.last = MAC.rec; MAC.rec = null; macroRecBadge();
  toast(MAC.last.length ? "Macro registrata (" + MAC.last.length + " passi). Riproducila con «Macro: riproduci» o salvala." : "Macro vuota: non ho registrato nulla.");
}
function caretMove(a, key, shift, ctrl) {
  const v = a.value, back = a.selectionDirection === "backward";
  let pos = back ? a.selectionStart : a.selectionEnd, anchor = back ? a.selectionEnd : a.selectionStart;
  if (!shift && a.selectionStart !== a.selectionEnd && (key === "ArrowLeft" || key === "ArrowRight")) { const p = key === "ArrowLeft" ? a.selectionStart : a.selectionEnd; a.setSelectionRange(p, p); return; }
  const ls = v.lastIndexOf("\n", pos - 1) + 1; let le = v.indexOf("\n", pos); if (le < 0) le = v.length;
  if (key === "ArrowLeft") { if (ctrl) { while (pos > 0 && !isW(v[pos - 1])) pos--; while (pos > 0 && isW(v[pos - 1])) pos--; } else pos = Math.max(0, pos - 1); }
  else if (key === "ArrowRight") { if (ctrl) { while (pos < v.length && !isW(v[pos])) pos++; while (pos < v.length && isW(v[pos])) pos++; } else pos = Math.min(v.length, pos + 1); }
  else if (key === "Home") pos = ls; else if (key === "End") pos = le;
  else if (key === "ArrowUp") { if (ls > 0) { const pls = v.lastIndexOf("\n", ls - 2) + 1; pos = Math.min(pls + (pos - ls), ls - 1); } else pos = 0; }
  else if (key === "ArrowDown") { if (le < v.length) { let nle = v.indexOf("\n", le + 1); if (nle < 0) nle = v.length; pos = Math.min(le + 1 + (pos - ls), nle); } else pos = v.length; }
  if (shift) a.setSelectionRange(Math.min(anchor, pos), Math.max(anchor, pos), pos < anchor ? "backward" : "forward"); else a.setSelectionRange(pos, pos);
}
async function macroPlay(steps, times) {
  const t = curTab(); if (!t) { toast("Apri un file."); return; }
  if (foldGuard()) return;
  if (!steps || !steps.length) { toast("Nessuna macro da riprodurre: registrane una."); return; }
  if (times > 1 && !(await confirmBox("Riprodurre la macro", "La macro verrà eseguita " + times + " volte sul file «" + baseName(t.path) + "». Si può annullare con Ctrl+Z (un passo per volta).", "Riproduci"))) return;
  const a = t.ta; a.focus(); MAC.play = true;
  try {
    for (let n = 0; n < times; n++) {
      for (const s of steps) {
        if (s.k === "ins") ins(a, s.d);
        else if (s.k === "del") { if (s.f === "sel" || a.selectionStart !== a.selectionEnd) document.execCommand("delete"); else document.execCommand(s.f === "fwd" ? "forwardDelete" : "delete"); }
        else if (s.k === "key") caretMove(a, s.key, s.shift, s.ctrl);
        else if (s.k === "cmd") { const c = CMDS.find((x) => x[0] === s.id); if (c && MAC_OK.has(c[0])) c[3](); }
      }
    }
  } finally { MAC.play = false; }
  onCaret(); setMsg("Macro riprodotta" + (times > 1 ? " " + times + " volte" : "") + ".");
}
async function macroDialog() {
  const S = SET(), saved = S.macros || {}, box = el("div", {className: "plist"});
  const draw = () => {
    box.textContent = "";
    const names = Object.keys(saved);
    if (!names.length) box.appendChild(el("div", {textContent: "Nessuna macro salvata."}));
    names.forEach((n) => box.appendChild(el("div", {}, [el("span", {textContent: n + " (" + saved[n].length + " passi)"}), el("span", {}, [
      el("button", {className: "btn sm", textContent: "Riproduci", onclick: () => { closeModal && closeModal(null); macroPlay(saved[n], 1); }}),
      el("button", {className: "btn sm", textContent: "N volte…", style: "margin-left:4px", onclick: async () => { const v = await askText("Ripeti", "Quante volte (1–1000)?", "2"); if (v && /^\d+$/.test(v) && +v >= 1 && +v <= 1000) macroPlay(saved[n], +v); }}),
      el("button", {className: "btn sm danger", textContent: "×", style: "margin-left:4px", onclick: async () => { if (await confirmBox("Elimina macro", "Eliminare «" + n + "»?", "Elimina", true)) { delete saved[n]; setSetting("macros", saved); macroDialog(); } }})])])));
  };
  draw();
  const body = [el("p", {className: "note", textContent: "Una macro registra testo scritto, movimenti del cursore e i comandi: commenta, duplica/elimina/sposta riga, rientro. Non esegue mai comandi di sistema."}), box];
  if (MAC.last.length) body.push(el("button", {className: "btn", textContent: "Salva l'ultima registrata (" + MAC.last.length + " passi)…", onclick: async () => { const n = await askText("Salva macro", "Nome", ""); if (n) { saved[n] = MAC.last.slice(); setSetting("macros", saved); macroDialog(); } }}));
  await dialog("Macro", body, [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}

/* ---------- selezione/modifica a colonna (rettangolo) ---------- */
function colRange() { const l1 = Math.min(COL.a.l, COL.b.l), l2 = Math.max(COL.a.l, COL.b.l), c1 = Math.min(COL.a.c, COL.b.c), c2 = Math.max(COL.a.c, COL.b.c); return {l1, l2, c1, c2}; }
function colExit() { if (!COL.on) return; COL.on = false; COL.tab = null; $("colbadge").hidden = true; updateOv(); }
function colStart(a) {
  const v = a.value, s = a.selectionStart, ls = v.lastIndexOf("\n", s - 1) + 1, l = lineOf(v, s);
  COL.on = true; COL.tab = curTab(); COL.a = {l, c: s - ls}; COL.b = {l, c: s - ls}; $("colbadge").hidden = false; colMarks();
}
function colMarks() { updateOv(); }
function colOv(text) {
  const out = []; if (!COL.on || COL.tab !== curTab()) return out;
  const {l1, l2, c1, c2} = colRange(); let pos = 0, ln = 1;
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i++, ln++) {
    if (ln >= l1 && ln <= l2) {
      const L = lines[i].length, s = Math.min(c1, L), e = Math.min(c2, L);
      if (c2 > c1 && e > s) out.push({s: pos + s, e: pos + e, c: "col"});
      else if (c2 === c1 && s < L) out.push({s: pos + s, e: pos + s + 1, c: "col"});
    }
    pos += lines[i].length + 1; if (ln > l2) break;
  }
  return out;
}
function colApply(op, data) {
  const t = curTab(); if (!t || foldGuard()) return; const a = t.ta, text = a.value, lines = text.split("\n");
  const {l1, l2, c1, c2} = colRange();
  let ls = 0; for (let i = 0; i < l1 - 1; i++) ls += lines[i].length + 1;
  let le = ls; for (let i = l1 - 1; i < l2; i++) le += lines[i].length + (i < l2 - 1 ? 1 : 0);
  let nc = c1; const out = [];
  for (let i = l1 - 1; i < l2; i++) {
    let L = lines[i];
    if (op === "ins") { const d = Array.isArray(data) ? data[i - (l1 - 1)] || "" : data; if (L.length < c1) L = L.padEnd(c1, " "); out.push(L.slice(0, c1) + d + L.slice(c2)); nc = c1 + d.length; }
    else if (op === "back") { if (c2 > c1) { out.push(L.slice(0, c1) + L.slice(c2)); nc = c1; } else if (c1 > 0) { out.push(L.slice(0, Math.max(0, c1 - 1)) + L.slice(c1)); nc = c1 - 1; } else out.push(L); }
    else if (op === "del") { out.push(c2 > c1 ? L.slice(0, c1) + L.slice(c2) : L.slice(0, c1) + L.slice(c1 + 1)); nc = c1; }
  }
  const joined = out.join("\n"); COL.busy = true;
  if (joined !== text.slice(ls, le)) replaceRange(a, ls, le, joined);
  COL.busy = false; COL.a.c = nc; COL.b.c = nc; COL.a.l = l1; COL.b.l = l2; updateOv();
}
function colKey(e) {
  const a = edTa(); if (!a || foldGuardQuiet()) return false;
  if (e.altKey && e.shiftKey && ["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight"].includes(e.key)) {
    e.preventDefault(); if (!COL.on || COL.tab !== curTab()) colStart(a);
    const n = a.value.split("\n").length;
    if (e.key === "ArrowDown") COL.b.l = Math.min(n, COL.b.l + 1); else if (e.key === "ArrowUp") COL.b.l = Math.max(1, COL.b.l - 1);
    else if (e.key === "ArrowLeft") COL.b.c = Math.max(0, COL.b.c - 1); else COL.b.c++;
    colMarks(); return true;
  }
  if (!COL.on || COL.tab !== curTab()) return false;
  if (e.key === "Escape") { e.preventDefault(); colExit(); return true; }
  if (e.ctrlKey || e.metaKey) return false;
  if (e.key === "Backspace") { e.preventDefault(); colApply("back"); return true; }
  if (e.key === "Delete") { e.preventDefault(); colApply("del"); return true; }
  if (e.key === "Enter" || e.key === "Tab") { e.preventDefault(); return true; }
  if (e.key.length === 1 && !e.altKey) { e.preventDefault(); colApply("ins", e.key); return true; }
  if (e.key.startsWith("Arrow") || e.key === "Home" || e.key === "End") { colExit(); return false; }
  return false;
}
function foldGuardQuiet() { const t = curTab(); return !!(t && t.vmap); }
function colPaste(e) {
  if (!COL.on || COL.tab !== curTab()) return;
  const txt = (e.clipboardData && e.clipboardData.getData("text")) || ""; if (!txt) return; e.preventDefault();
  const parts = txt.replace(/\r\n?/g, "\n").split("\n"), {l1, l2} = colRange(), n = l2 - l1 + 1;
  colApply("ins", parts.length === n ? parts : txt.replace(/\n/g, " "));
}
function colMouse(e, t) {
  const a = t.ta, r = a.getBoundingClientRect();
  const pos = () => ({l: Math.max(1, Math.min(a.value.split("\n").length, Math.floor((e.clientY - r.top - E.padT + a.scrollTop) / E.lh) + 1)), c: Math.max(0, Math.round((e.clientX - r.left - E.padL + a.scrollLeft) / E.cw))});
  return pos();
}
function colInstall(a, t) {
  a.addEventListener("mousedown", (e) => {
    if (e.altKey && !e.shiftKey && e.button === 0) {
      if (foldGuardQuiet()) return; e.preventDefault(); a.focus(); const p = colMouse(e, t);
      COL.on = true; COL.tab = t; COL.a = p; COL.b = p; COL.drag = true; $("colbadge").hidden = false; colMarks();
    } else if (COL.on && !COL.busy) colExit();
  });
  a.addEventListener("mousemove", (e) => { if (COL.drag && COL.on) { COL.b = colMouse(e, t); colMarks(); } });
  window.addEventListener("mouseup", () => { COL.drag = false; });
  a.addEventListener("paste", colPaste);
  a.addEventListener("beforeinput", macroBeforeInput);
}

/* ---------- simboli del codice (per suggerimenti, parametri, navigazione) ---------- */
const SYM_RE = {
  py: [[/^\s*(?:async\s+)?def\s+(\w+)\s*\(([^)]*)\)/, "funzione"], [/^\s*class\s+(\w+)\s*(?:\(([^)]*)\))?/, "classe"], [/^([A-Za-z_]\w*)\s*=[^=]/, "variabile"]],
  js: [[/^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\*?\s+(\w+)\s*\(([^)]*)\)/, "funzione"], [/^\s*(?:export\s+)?class\s+(\w+)/, "classe"], [/^\s*(?:export\s+)?(?:const|let|var)\s+(\w+)\s*=\s*(?:async\s*)?\(([^)]*)\)\s*=>/, "funzione"], [/^\s*(?:export\s+)?(?:const|let|var)\s+(\w+)\b/, "variabile"], [/^\s*(?:async\s+)?(?:static\s+)?(\w+)\s*\(([^)]*)\)\s*\{\s*$/, "metodo"]],
  rs: [[/^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)\s*(?:<[^>]*>)?\s*\(([^)]*)\)/, "funzione"], [/^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|type|union)\s+(\w+)/, "tipo"], [/^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const|static)\s+(?:mut\s+)?(\w+)/, "costante"], [/^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)/, "modulo"]],
  go: [[/^\s*func\s+(?:\([^)]*\)\s*)?(\w+)\s*\(([^)]*)\)/, "funzione"], [/^\s*type\s+(\w+)/, "tipo"], [/^\s*(?:var|const)\s+(\w+)/, "variabile"]],
  c: [[/^[A-Za-z_][\w\s*&:<>,]*?[\s*&](\w+)\s*\(([^;{)]*)\)\s*(?:const\s*)?(?:\{|$)/, "funzione"], [/^\s*(?:class|struct|enum|interface|record)\s+(\w+)/, "tipo"], [/^\s*#define\s+(\w+)/, "macro"]],
  sh: [[/^\s*(?:function\s+)?(\w+)\s*\(\)\s*\{?/, "funzione"]], rb: [[/^\s*def\s+([\w.]+)\s*\(?([^)\n]*)\)?/, "funzione"], [/^\s*(?:class|module)\s+(\w+)/, "classe"]],
  lua: [[/^\s*(?:local\s+)?function\s+([\w.:]+)\s*\(([^)]*)\)/, "funzione"]], php: [[/^\s*(?:public\s+|private\s+|protected\s+|static\s+)*function\s+(\w+)\s*\(([^)]*)\)/, "funzione"], [/^\s*class\s+(\w+)/, "classe"]]
};
const SYM_ALIAS = {mjs: "js", cjs: "js", jsx: "js", ts: "js", tsx: "js", cpp: "c", cc: "c", cxx: "c", h: "c", hpp: "c", java: "c", cs: "c", kt: "c", swift: "c", bash: "sh", zsh: "sh"};
const NOT_SYM = /^(if|for|while|switch|return|else|catch|sizeof|do|elif|with|in|and|or|not|print|new)$/;
function symbolsOf(t) {
  if (t.symText === t.text && t.syms) return t.syms;
  const res = SYM_RE[SYM_ALIAS[t.ext] || t.ext], out = [];
  if (res && t.text.length < 800000) {
    const lines = t.text.split("\n");
    for (let i = 0; i < lines.length && out.length < 4000; i++) {
      const line = lines[i];
      for (const [re, kind] of res) {
        const m = re.exec(line); if (!m || NOT_SYM.test(m[1])) continue;
        let doc = "";
        const prev = lines[i - 1] || "", nxt = lines[i + 1] || "";
        if (/^\s*(#|\/\/\/?|\*|--)\s?/.test(prev) && !/^\s*#!/.test(prev)) doc = prev.replace(/^\s*(#|\/\/\/?|\*|--)\s?/, "").trim();
        else { const d = /^\s*(?:"""|''')\s*(.*?)(?:"""|''')?\s*$/.exec(nxt); if (d) doc = d[1].trim(); }
        out.push({name: m[1], kind, params: m[2] != null ? m[2].trim() : null, sig: line.trim().replace(/\s*\{\s*$/, "").slice(0, 120), line: i + 1, doc, path: t.path});
        break;
      }
    }
  }
  t.symText = t.text; t.syms = out; return out;
}
function memberNames() {
  const s = new Set();
  tabs.forEach((t) => { if (t.text.length < 800000) for (const m of t.text.matchAll(/\.([A-Za-z_]\w{1,})/g)) s.add(m[1]); });
  return s;
}
function importedModules() {
  const s = new Set();
  tabs.forEach((t) => { for (const m of t.text.matchAll(/^\s*(?:import|from)\s+([\w.]+)/gm)) s.add(m[1]); for (const m of t.text.matchAll(/^\s*use\s+([\w:]+)/gm)) s.add(m[1].split("::")[0]); for (const m of t.text.matchAll(/require\(['"]([^'"]+)['"]\)|from\s+['"]([^'"]+)['"]/g)) s.add(m[1] || m[2]); });
  return s;
}
/* elenco dei suggerimenti (sostituisce quello base in js1): solo cose realmente presenti */
function acItems(t, prefix, before) {
  const pl = prefix.toLowerCase(), seen = new Map(), isMember = /\.\s*$/.test(before.slice(0, before.length - prefix.length));
  const add = (w, src, sig, doc) => { if (w !== prefix && w.toLowerCase().startsWith(pl) && !seen.has(w)) seen.set(w, {w, src, sig: sig || "", doc: doc || ""}); };
  if (isMember) { memberNames().forEach((w) => add(w, "membro")); tabs.forEach((x) => symbolsOf(x).filter((s) => s.kind === "funzione" || s.kind === "metodo").forEach((s) => add(s.name, "metodo", s.sig, s.doc))); }
  else {
    const L = LANGS[t.ext]; if (L) L.kw.forEach((w) => add(w, "parola chiave"));
    tabs.forEach((x) => symbolsOf(x).forEach((s) => add(s.name, s.kind + (x === t ? "" : " · " + baseName(x.path)), s.sig, s.doc)));
    importedModules().forEach((m) => add(m, "modulo"));
    tabs.forEach((x) => x.words.forEach((w) => add(w, x === t ? "nel file" : baseName(x.path))));
  }
  const rank = (i) => (i.w.startsWith(prefix) ? 0 : 1) * 10 + (i.src === "parola chiave" ? 3 : i.sig ? 0 : 5);
  return [...seen.values()].sort((a, b) => rank(a) - rank(b) || a.w.length - b.w.length || a.w.localeCompare(b.w)).slice(0, 10);
}
/* suggerimento dei parametri mentre scrivi dentro una chiamata */
function hintUpdate() {
  const t = curTab(), h = $("hint"); if (!t || t.vmap || !SET().suggest) { h.hidden = true; return; }
  const a = t.ta; if (a.selectionStart !== a.selectionEnd) { h.hidden = true; return; }
  const s = a.selectionStart, v = a.value, lo = Math.max(0, s - 600);
  let depth = 0, i = s - 1, idx = 0;
  for (; i >= lo; i--) { const c = v[i]; if (c === "\n" && depth === 0 && false) break; if (c === ")" || c === "]" || c === "}") depth++; else if (c === "(" || c === "[" || c === "{") { if (depth === 0) break; depth--; } else if (c === "," && depth === 0) idx++; }
  if (i < lo || v[i] !== "(") { h.hidden = true; return; }
  const m = /([A-Za-z_]\w*)\s*$/.exec(v.slice(Math.max(0, i - 80), i)); if (!m || NOT_SYM.test(m[1])) { h.hidden = true; return; }
  let sym = null; for (const x of [t].concat(tabs.filter((y) => y !== t))) { sym = symbolsOf(x).find((q) => q.name === m[1] && q.params != null); if (sym) break; }
  if (!sym) { h.hidden = true; return; }
  const ps = splitParams(sym.params).filter((p) => !/^(self|cls)\b/.test(p.trim()));
  h.textContent = "";
  h.appendChild(document.createTextNode(sym.name + "("));
  ps.forEach((p, k) => { h.appendChild(k === idx ? el("b", {textContent: p.trim()}) : document.createTextNode(p.trim())); if (k < ps.length - 1) h.appendChild(document.createTextNode(", ")); });
  h.appendChild(document.createTextNode(")" + (sym.doc ? "\n" + sym.doc : "") + "\n" + baseName(sym.path) + ":" + sym.line));
  h.hidden = false;
  const ln = lineOf(v, s), gw = $("gut").hidden ? 0 : $("gut").offsetWidth;
  h.style.left = Math.max(gw + 8, gw + E.padL + (s - (v.lastIndexOf("\n", s - 1) + 1)) * E.cw - a.scrollLeft - 40) + "px";
  h.style.top = Math.max(2, E.padT + (ln - 1) * E.lh - a.scrollTop - h.offsetHeight - 2) + "px";
}
function splitParams(p) { const out = []; let d = 0, cur = ""; for (const c of p) { if ("([{<".includes(c)) d++; else if (")]}>".includes(c)) d--; if (c === "," && d === 0) { out.push(cur); cur = ""; } else cur += c; } if (cur.trim() || out.length) out.push(cur); return out; }

/* ---------- navigazione: vai alla definizione/dichiarazione, trova riferimenti, rinomina simbolo ---------- */
function wordUnderCaret() { const a = edTa(); if (!a) return ""; const w = wordAt(a.value, a.selectionStart) || (a.selectionStart > 0 ? wordAt(a.value, a.selectionStart - 1) : null); return w ? a.value.slice(w[0], w[1]) : ""; }
const DEF_PREFIX = {py: ["def", "class"], rs: ["fn", "struct", "enum", "trait", "const", "static", "type", "mod"], js: ["function", "class", "const", "let", "var", "interface", "type", "enum"], go: ["func", "type", "var", "const"], rb: ["def", "class", "module"], php: ["function", "class"], lua: ["function"], sh: ["function"]};
async function defsFor(word, decl) {
  const t = curTab(), out = [], seenK = new Set();
  const push = (path, line, preview) => { const k = path + ":" + line; if (!seenK.has(k)) { seenK.add(k); out.push({path, line, preview}); } };
  tabs.forEach((x) => symbolsOf(x).filter((s) => s.name === word && (decl || s.kind !== "variable" || x === t)).forEach((s) => push(x.path, s.line, s.sig)));
  if (cwd && !out.length) {
    const kind = SYM_ALIAS[t ? t.ext : ""] || (t ? t.ext : ""), prefixes = DEF_PREFIX[kind];
    const queries = prefixes ? prefixes.map((p) => p + " " + word) : [word + "("];
    const re = prefixes ? new RegExp("^\\s*(?:[\\w()\\s]*\\s)?(?:" + prefixes.join("|") + ")\\s+(?:\\([^)]*\\)\\s*)?" + word + "\\b") : new RegExp("^[A-Za-z_][\\w\\s*&:<>,]*?[\\s*&]" + word + "\\s*\\([^;]*\\)\\s*(?:const\\s*)?\\{?\\s*$" + (decl ? "|^[A-Za-z_][\\w\\s*&:<>,]*?[\\s*&]" + word + "\\s*\\([^)]*\\)\\s*;" : ""));
    for (const q of queries) {
      try {
        const j = await callJ("search2", {dir: cwd, q, ww: "", ci: ""});
        j.results.filter((h) => re.test(h.preview) && !SKIP_DIR.test(h.path)).forEach((h) => push(h.path, h.line, h.preview.trim()));
      } catch (e) { /* cartella non leggibile */ }
      if (out.length > 20) break;
    }
  }
  return out;
}
async function goDefinition(decl) {
  const t = curTab(); if (!t) return; const w = wordUnderCaret();
  if (!w) { toast("Metti il cursore su un nome (funzione, classe, variabile)."); return; }
  pushNav();
  if (await lspDefinition()) return;   // server dei linguaggi vero, se c'è; altrimenti ricerca testuale qui sotto
  if (!SYM_RE[SYM_ALIAS[t.ext] || t.ext] && !["c", "cpp", "h", "hpp"].includes(t.ext)) { toast("Per i file «" + (langName(t.ext) || t.ext || "testo") + "» non posso cercare le definizioni: funziono per Python, Rust, JS/TS, Go, C/C++/Java/C#, Ruby, PHP, Lua, shell."); return; }
  const defs = await defsFor(w, decl);
  if (!defs.length) { toast("Non trovo la definizione di «" + w + "» (ricerca testuale nei file aperti e nella cartella, non analisi semantica)."); return; }
  if (defs.length === 1) { const d = defs[0]; await openFile(d.path, d.line); return; }
  const box = el("div", {className: "plist"});
  defs.slice(0, 30).forEach((d) => box.appendChild(el("div", {onclick: () => { closeModal && closeModal(d); }}, [el("span", {textContent: baseName(d.path) + ":" + d.line + "  " + d.preview.slice(0, 80)}), el("small", {textContent: dirOf(d.path).split(/[\\/]/).slice(-2).join("/")})])));
  const d = await dialog("Definizioni di «" + w + "» (" + defs.length + ")", [box], [{label: "Chiudi", value: null}], {wide: true});
  if (d) openFile(d.path, d.line);
}
let SEARCH_PRESET = null;
async function findReferences() {
  const w = wordUnderCaret(); if (!w) { toast("Metti il cursore su un nome."); return; }
  if (await lspReferences()) return;
  if (!cwd) { toast("Imposta una cartella di lavoro: cerco i riferimenti nei file del progetto."); return; }
  SEARCH_PRESET = {q: w, ww: true}; openTool("search");
  setMsg("Riferimenti a «" + w + "»: ricerca testuale a parola intera nei file salvati della cartella (non analisi semantica).");
}
async function renameSymbol() {
  const t = curTab(); if (!t || foldGuard()) return; const w = wordUnderCaret();
  if (!w) { toast("Metti il cursore sul nome da rinominare."); return; }
  if (await lspRename()) return;
  const nn = el("input", {type: "text", spellcheck: false, value: w}); const [others, othersL] = chk("Rinomina anche negli altri file aperti (resta tutto da salvare)");
  const v = await dialog("Rinomina simbolo «" + w + "»", [el("label", {className: "fld"}, ["Nuovo nome", nn]), othersL, el("div", {className: "note", textContent: "Sostituzione a parola intera, anche in commenti e stringhe: non è un'analisi semantica. Vedrai le differenze prima di applicare; si annulla con Ctrl+Z."})], [{label: "Annulla", value: null}, {label: "Anteprima", cls: "primary", value: true}]);
  if (!v) return; const nw = nn.value.trim();
  if (!/^[A-Za-z_$][\w$]*$/.test(nw) || nw === w) { toast(nw === w ? "Il nome è uguale." : "Nome non valido: lettere, cifre e _ (non può iniziare con una cifra)."); return; }
  const re = new RegExp("(?<![\\w$])" + w.replace(/[$]/g, "\\$") + "(?![\\w$])", "g"), targets = [t].concat(others.checked ? tabs.filter((x) => x !== t) : []);
  const plan = targets.map((x) => ({x, nt: x.text.replace(re, nw), n: (x.text.match(re) || []).length})).filter((p) => p.n);
  if (!plan.length) { toast("Nessuna occorrenza."); return; }
  const diffs = []; for (const p of plan) { diffs.push(el("p", {textContent: baseName(p.x.path) + ": " + p.n + " occorrenze"})); diffs.push(diffNode(await call("diff_text", {a: p.x.text, b: p.nt}))); }
  if (!(await dialog("Conferma la rinomina", diffs, [{label: "Annulla", value: false}, {label: "Applica", cls: "primary", value: true}], {wide: true}))) return;
  for (const p of plan) { if (p.x !== curTab()) activate(tabs.indexOf(p.x)); replaceRange(p.x.ta, 0, p.x.ta.value.length, p.nt); }
  toast("Rinominato «" + w + "» → «" + nw + "» (" + plan.reduce((s, p) => s + p.n, 0) + " occorrenze). Non salvato.");
}

/* ---------- correzioni rapide: sempre con anteprima e conferma ---------- */
async function applyEdit(t, nt, title, note) {
  if (nt === t.text) { toast("Niente da cambiare."); return false; }
  const d = await call("diff_text", {a: t.text, b: nt});
  const ok = await dialog(title, [note ? el("p", {className: "note", textContent: note}) : "", diffNode(d)].filter(Boolean), [{label: "Annulla", value: false}, {label: "Applica", cls: "primary", value: true}], {wide: true});
  if (!ok) return false;
  if (t !== curTab()) activate(tabs.indexOf(t));
  replaceRange(t.ta, 0, t.ta.value.length, nt); setMsg("Modifica applicata (Ctrl+Z per annullare, non è ancora salvata)."); return true;
}
function organizeImports(t) {
  const kind = SYM_ALIAS[t.ext] || t.ext;
  const re = {py: /^(?:import\s+[\w., ]+|from\s+[\w.]+\s+import\s+[^(\\]+)$/, rs: /^use\s+[^{};]*;$/, js: /^import\s+.*['"];?$/, c: /^import\s+[\w.*]+;$/}[kind];
  if (!re || (kind === "c" && !["java", "kt"].includes(t.ext))) return null;
  const lines = t.text.split("\n"), out = []; let i = 0;
  while (i < lines.length) {
    if (re.test(lines[i].trimEnd()) && !/^\s/.test(lines[i])) {
      let j = i; while (j < lines.length && re.test(lines[j].trimEnd()) && !/^\s/.test(lines[j])) j++;
      const grp = [...new Set(lines.slice(i, j).map((l) => l.trimEnd()))].sort((a, b) => (kind === "py" ? (a.startsWith("import") ? 0 : 1) - (b.startsWith("import") ? 0 : 1) : 0) || a.toLowerCase().localeCompare(b.toLowerCase()));
      out.push(...grp); i = j;
    } else { out.push(lines[i]); i++; }
  }
  return out.join("\n");
}
function quickFixActions() {
  const t = curTab(); if (!t) return [];
  const acts = [], a = t.ta, sel = a.value.slice(a.selectionStart, a.selectionEnd), kind = SYM_ALIAS[t.ext] || t.ext;
  const oi = organizeImports(t);
  if (oi != null && oi !== t.text) acts.push(["Organizza gli import (ordina e toglie i doppioni)", () => applyEdit(t, oi, "Organizza import", "Cambia solo righe di import consecutive; il resto resta uguale.")]);
  const trimmed = t.text.replace(/[ \t]+$/gm, "");
  if (trimmed !== t.text) acts.push(["Togli gli spazi a fine riga", () => applyEdit(t, trimmed, "Spazi a fine riga")]);
  if (t.text && !t.text.endsWith("\n")) acts.push(["Aggiungi una riga vuota alla fine del file", () => applyEdit(t, t.text + "\n", "A capo finale")]);
  if (/^\t/m.test(t.text)) acts.push(["Converti i rientri da tab a spazi", () => applyEdit(t, t.text.replace(/^\t+/gm, (m) => indentUnit().repeat(m.length)), "Tab → spazi")]);
  if (/^ {2,}\S/m.test(t.text) && !/^\t/m.test(t.text)) acts.push(["Converti i rientri da spazi a tab", () => { const u = SET().tab; return applyEdit(t, t.text.replace(/^( +)/gm, (m) => "\t".repeat(Math.floor(m.length / u)) + " ".repeat(m.length % u)), "Spazi → tab"); }]);
  if (sel && !sel.includes("\n") && /\S/.test(sel) && ["py", "js", "rs", "go", "c", "sh", "rb"].includes(kind)) acts.push(["Estrai variabile dalla selezione", () => extractVariable(t)]);
  if (sel.includes("\n") && ["py", "js", "rb", "sh", "lua"].includes(kind)) acts.push(["Estrai funzione dalle righe selezionate", () => extractFunction(t)]);
  const w = wordUnderCaret(); if (w) acts.push(["Rinomina simbolo «" + w + "»", renameSymbol]);
  acts.push(["Correzioni proposte dal compilatore (Rust)…", () => rustFixes(t)]);
  return acts;
}
async function quickFixMenu() {
  const t = curTab(); if (!t) { toast("Apri un file."); return; }
  if (foldGuard()) return;
  const acts = quickFixActions(), box = el("div", {className: "plist"});
  acts.forEach((a, i) => box.appendChild(el("div", {onclick: () => closeModal && closeModal(i)}, [el("span", {textContent: a[0]})])));
  const i = await dialog("Correzioni rapide", [box, el("div", {className: "note", textContent: "Vedi sempre un'anteprima: niente cambia senza la tua conferma."})], [{label: "Chiudi", value: null}], {wide: true});
  if (i != null) acts[i][1]();
}
async function extractVariable(t) {
  const a = t.ta, s = a.selectionStart, e = a.selectionEnd, v = a.value, expr = v.slice(s, e);
  const name = await askText("Estrai variabile", "Nome della nuova variabile", "valore"); if (!name) return;
  if (!/^[A-Za-z_]\w*$/.test(name)) { toast("Nome non valido."); return; }
  const ls = v.lastIndexOf("\n", s - 1) + 1, ind = /^[ \t]*/.exec(v.slice(ls))[0], k = SYM_ALIAS[t.ext] || t.ext;
  const decl = k === "py" || k === "rb" || k === "sh" || k === "lua" ? name + " = " + expr : k === "js" ? "const " + name + " = " + expr + ";" : k === "rs" ? "let " + name + " = " + expr + ";" : k === "go" ? name + " := " + expr : "auto " + name + " = " + expr + ";";
  const nt = v.slice(0, ls) + ind + decl + "\n" + v.slice(ls, s) + name + v.slice(e);
  await applyEdit(t, nt, "Estrai variabile", "Controlla: se la riga è dentro un blocco senza graffe (es. condizione di un if/while) la variabile va comunque messa prima dell'istruzione.");
}
async function extractFunction(t) {
  const a = t.ta, v = a.value, [ls, le] = lineRange(v, a.selectionStart, a.selectionEnd), block = v.slice(ls, le).split("\n");
  const name = await askText("Estrai funzione", "Nome della nuova funzione", "nuova_funzione"); if (!name) return;
  if (!/^[A-Za-z_]\w*$/.test(name)) { toast("Nome non valido."); return; }
  const ind = /^[ \t]*/.exec(block[0])[0], k = SYM_ALIAS[t.ext] || t.ext, u = indentUnit(), body = block.map((l) => (l.startsWith(ind) ? l.slice(ind.length) : l));
  let fn, call;
  if (k === "py") { fn = "def " + name + "():\n" + body.map((l) => (l ? u + l : l)).join("\n") + "\n\n\n"; call = ind + name + "()"; }
  else if (k === "js") { fn = "function " + name + "() {\n" + body.map((l) => (l ? u + l : l)).join("\n") + "\n}\n\n"; call = ind + name + "();"; }
  else if (k === "rb") { fn = "def " + name + "\n" + body.map((l) => (l ? u + l : l)).join("\n") + "\nend\n\n"; call = ind + name; }
  else if (k === "lua") { fn = "function " + name + "()\n" + body.map((l) => (l ? u + l : l)).join("\n") + "\nend\n\n"; call = ind + name + "()"; }
  else { fn = name + "() {\n" + body.map((l) => (l ? u + l : l)).join("\n") + "\n}\n\n"; call = ind + name; }
  const nt = v.slice(0, ls) + call + v.slice(le);
  const first = Math.max(0, v.lastIndexOf("\n\n", ls)); const at = ind ? 0 : (first > 0 ? first + 2 : 0);
  const out = nt.slice(0, at) + fn + nt.slice(at);
  await applyEdit(t, out, "Estrai funzione", "Attenzione: non passo parametri né valori di ritorno. Le variabili usate dalle righe estratte e definite fuori non saranno visibili nella nuova funzione: sistemale a mano. La funzione viene messa in cima al file.");
}
