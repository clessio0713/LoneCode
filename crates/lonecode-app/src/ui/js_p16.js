/* ===================== Punto 16: debugger visuale e diagrammi di flusso =====================
   - Diagramma di flusso (flow.rs): pannello destro «Flusso», si aggiorna mentre scrivi; clic su un blocco → riga.
   - Debugger visuale (visual.rs, Python): il programma viene eseguito una volta, registrando ogni passo;
     poi si va avanti e INDIETRO con variabili, funzioni in corso, output e blocco evidenziato nel diagramma. */
const FL = {BH: 34, G: 22, CW: 7.2, DH: 46};
const SVGNS = "http://www.w3.org/2000/svg";
function flColors() {
  const cs = getComputedStyle(document.body), v = (k, d) => (cs.getPropertyValue(k) || "").trim() || d;
  return {bg: v("--bg", "#111"), box: v("--panel2", "#222"), line: v("--silver", "#bbb"), text: v("--text", "#eee"), io: v("--vio", "#7a5cff"), ret: v("--acc2", "#e5a50a"), acc: v("--acc", "#ff9800"), ok: v("--ok", "#4caf50"), err: v("--err2", "#f44336"), muted: v("--muted", "#888")};
}
function sv(tag, attrs, parent) { const e = document.createElementNS(SVGNS, tag); for (const k in attrs) e.setAttribute(k, attrs[k]); if (parent) parent.appendChild(e); return e; }
function flText(g, x, y, t, C) { const e = sv("text", {x, y, "text-anchor": "middle", "dominant-baseline": "central", "font-family": "Consolas, Menlo, monospace", "font-size": 12, fill: C.text}, g); e.textContent = t; return e; }
function flArrow(g, pts, C, label) {
  sv("polyline", {points: pts.map((p) => p.join(",")).join(" "), fill: "none", stroke: C.line, "stroke-width": 1.4}, g);
  const [a, b] = pts.slice(-2), ang = Math.atan2(b[1] - a[1], b[0] - a[0]), s = 6;
  sv("polygon", {points: [b, [b[0] - s * Math.cos(ang - 0.45), b[1] - s * Math.sin(ang - 0.45)], [b[0] - s * Math.cos(ang + 0.45), b[1] - s * Math.sin(ang + 0.45)]].map((p) => p.join(",")).join(" "), fill: C.line}, g);
  if (label) { const e = sv("text", {x: pts[0][0] + (pts[1][0] < pts[0][0] ? -10 : pts[1][0] > pts[0][0] ? 10 : 12), y: pts[0][1] - 7, "font-size": 11, "font-family": "sans-serif", "text-anchor": "middle", fill: C.muted}, g); e.textContent = label; }
}
function flLine(g, pts, C) { sv("polyline", {points: pts.map((p) => p.join(",")).join(" "), fill: "none", stroke: C.line, "stroke-width": 1.4}, g); }
const flW = (t) => Math.min(340, Math.max(70, t.length * FL.CW + 26));
function flShape(g, n, x, y, w, h, C, kind) {
  const grp = sv("g", {"data-line": n.l, style: "cursor:pointer"}, g), t = sv("title", {}, grp);
  t.textContent = "Riga " + n.l + ": " + n.t;
  const st = {fill: kind === "io" ? C.io + "33" : kind === "ret" ? C.ret + "33" : C.box, stroke: kind === "io" ? C.io : kind === "ret" ? C.ret : C.line, "stroke-width": 1.4, "data-s": kind === "io" ? C.io : kind === "ret" ? C.ret : C.line};
  if (kind === "if") sv("polygon", Object.assign({points: [[x, y], [x + w / 2, y + h / 2], [x, y + h], [x - w / 2, y + h / 2]].map((p) => p.join(",")).join(" ")}, st), grp);
  else if (kind === "io") sv("polygon", Object.assign({points: [[x - w / 2 + 10, y], [x + w / 2 + 6, y], [x + w / 2 - 10, y + h], [x - w / 2 - 6, y + h]].map((p) => p.join(",")).join(" ")}, st), grp);
  else sv("rect", Object.assign({x: x - w / 2, y, width: w, height: h, rx: kind === "ret" || kind === "jump" || kind === "term" ? h / 2 : 4}, st), grp);
  // nei rombi il testo deve stare dentro: se è lungo lo accorcio (il testo intero è nel suggerimento)
  const fit = kind === "if" ? Math.max(6, Math.floor((w - 44) / (FL.CW * 1.4))) : 999;
  flText(grp, x, y + h / 2, n.t.length > fit ? n.t.slice(0, fit - 1) + "…" : n.t, C);
  return grp;
}
/* layout: ogni pezzo ha L/R (estensione a sinistra/destra dell'asse), h, term (non prosegue) e draw(g, asse, y) */
function flSeq(nodes, C) {
  const items = nodes.map((n) => flNode(n, C));
  const L = Math.max(24, ...items.map((i) => i.L)), R = Math.max(24, ...items.map((i) => i.R));
  const h = items.reduce((s, i) => s + i.h, 0) + FL.G * Math.max(0, items.length - 1);
  return {L, R, h, empty: !items.length, term: items.length > 0 && items[items.length - 1].term, draw(g, x, y) {
    let yy = y;
    items.forEach((it, k) => { it.draw(g, x, yy); yy += it.h; if (k < items.length - 1) { if (!it.term) flArrow(g, [[x, yy], [x, yy + FL.G]], C); yy += FL.G; } });
  }};
}
function flNode(n, C) {
  if (n.k === "if") {
    const dw = Math.min(480, Math.max(100, n.t.length * FL.CW * 1.4 + 44)), yes = flSeq(n.a, C), no = flSeq(n.b, C);
    const offY = Math.max(dw / 2, yes.R + 18), offN = Math.max(dw / 2, no.L + 18), hb = Math.max(yes.h, no.h);
    const h = FL.DH + FL.G + hb + FL.G;
    return {L: Math.max(dw / 2, offY + yes.L), R: Math.max(dw / 2, offN + no.R), h, term: yes.term && no.term && !no.empty, draw(g, x, y) {
      flShape(g, n, x, y, dw, FL.DH, C, "if");
      const mid = y + FL.DH / 2, top = y + FL.DH + FL.G, m = top + hb + FL.G / 2;
      if (yes.empty) flLine(g, [[x - dw / 2, mid], [x - offY, mid], [x - offY, m], [x, m]], C);
      else { flArrow(g, [[x - dw / 2, mid], [x - offY, mid], [x - offY, top]], C, "Sì"); yes.draw(g, x - offY, top); if (!yes.term) flLine(g, [[x - offY, top + yes.h], [x - offY, m], [x, m]], C); }
      if (no.empty) flLine(g, [[x + dw / 2, mid], [x + offN, mid], [x + offN, m], [x, m]], C);
      else { flArrow(g, [[x + dw / 2, mid], [x + offN, mid], [x + offN, top]], C, "No"); no.draw(g, x + offN, top); if (!no.term) flLine(g, [[x + offN, top + no.h], [x + offN, m], [x, m]], C); }
      if (yes.empty) { const e = sv("text", {x: x - dw / 2 - 10, y: mid - 7, "font-size": 11, "text-anchor": "middle", fill: C.muted, "font-family": "sans-serif"}, g); e.textContent = "Sì"; }
      if (no.empty) { const e = sv("text", {x: x + dw / 2 + 10, y: mid - 7, "font-size": 11, "text-anchor": "middle", fill: C.muted, "font-family": "sans-serif"}, g); e.textContent = "No"; }
      if (!(yes.term && no.term && !no.empty)) flLine(g, [[x, m], [x, y + h]], C);
    }};
  }
  if (n.k === "loop") {
    const dw = Math.min(480, Math.max(100, n.t.length * FL.CW * 1.4 + 44)), body = flSeq(n.a, C);
    const offL = Math.max(dw / 2, body.L) + 22, offR = Math.max(dw / 2, body.R) + 22;
    if (n.post) {   // do … while: prima il corpo, poi la condizione
      const h = FL.G / 2 + body.h + FL.G + FL.DH + FL.G / 2;
      return {L: offL + 4, R: offR + 4, h, term: false, draw(g, x, y) {
        const top = y + FL.G / 2; flLine(g, [[x, y], [x, top]], C);
        body.draw(g, x, top); const yd = top + body.h + FL.G;
        if (!body.term) flArrow(g, [[x, top + body.h], [x, yd]], C);
        flShape(g, n, x, yd, dw, FL.DH, C, "if");
        flArrow(g, [[x - dw / 2, yd + FL.DH / 2], [x - offL, yd + FL.DH / 2], [x - offL, y + FL.G / 4], [x, y + FL.G / 4]], C, "Sì");
        flLine(g, [[x, yd + FL.DH], [x, y + h]], C);
        const e = sv("text", {x: x + 12, y: yd + FL.DH + 8, "font-size": 11, fill: C.muted, "font-family": "sans-serif"}, g); e.textContent = "No";
      }};
    }
    const h = FL.DH + FL.G + body.h + FL.G + FL.G / 2;
    return {L: offL + 4, R: offR + 4, h, term: false, draw(g, x, y) {
      flShape(g, n, x, y, dw, FL.DH, C, "if");
      const mid = y + FL.DH / 2, top = y + FL.DH + FL.G, yb = top + body.h, ye = yb + FL.G;
      if (!body.empty) { flArrow(g, [[x, y + FL.DH], [x, top]], C); const e = sv("text", {x: x + 12, y: y + FL.DH + 9, "font-size": 11, fill: C.muted, "font-family": "sans-serif"}, g); e.textContent = "Sì"; body.draw(g, x, top); }
      if (!body.term) flArrow(g, [[x, body.empty ? y + FL.DH : yb], [x, yb + FL.G / 2], [x - offL, yb + FL.G / 2], [x - offL, mid], [x - dw / 2, mid]], C);
      flArrow(g, [[x + dw / 2, mid], [x + offR, mid], [x + offR, ye], [x, ye]], C, "No");
      flLine(g, [[x, ye], [x, y + h]], C);
    }};
  }
  const kind = n.k === "io" ? "io" : n.k === "ret" ? "ret" : n.k === "jump" ? "jump" : "stmt", w = flW(n.t);
  return {L: w / 2 + 6, R: w / 2 + 6, h: FL.BH, term: kind === "ret" || kind === "jump", draw(g, x, y) { flShape(g, n, x, y, w, FL.BH, C, kind); }};
}
/* diagramma completo: Inizio → blocchi → Fine */
function flowSvg(dg, onClick) {
  const C = flColors(), body = flSeq(dg.nodes, C);
  const startT = dg.name === "Programma principale" ? "Inizio" : "Inizio: " + dg.name, sw = flW(startT);
  const L = Math.max(body.L, sw / 2) + 24, R = Math.max(body.R, sw / 2) + 24;
  const H = 20 + FL.BH + FL.G + body.h + (body.term ? 0 : FL.G + FL.BH) + 20;
  const svg = sv("svg", {xmlns: SVGNS, width: L + R, height: H, viewBox: "0 0 " + (L + R) + " " + H});
  sv("rect", {x: 0, y: 0, width: L + R, height: H, fill: C.bg}, svg);
  const g = sv("g", {}, svg), x = L;
  flShape(g, {t: startT, l: dg.name === "Programma principale" ? 0 : dg.line}, x, 20, sw, FL.BH, C, "term");
  flArrow(g, [[x, 20 + FL.BH], [x, 20 + FL.BH + FL.G]], C);
  body.draw(g, x, 20 + FL.BH + FL.G);
  if (!body.term) { const y = 20 + FL.BH + FL.G + body.h; if (!body.empty) flArrow(g, [[x, y], [x, y + FL.G]], C); flShape(g, {t: "Fine", l: 0}, x, body.empty ? y : y + FL.G, 70, FL.BH, C, "term"); }
  if (onClick) svg.addEventListener("click", (e) => { const n = e.target.closest("[data-line]"); if (n && +n.dataset.line > 0) onClick(+n.dataset.line); });
  return svg;
}
function flowHighlight(svg, line) {
  if (!svg) return null; const C = flColors(); let first = null;
  svg.querySelectorAll("[data-line]").forEach((gr) => {
    const on = +gr.dataset.line === line, sh = gr.querySelector("rect,polygon");
    if (sh) { sh.setAttribute("stroke", on ? C.acc : sh.getAttribute("data-s")); sh.setAttribute("stroke-width", on ? 3.5 : 1.4); }
    if (on && !first) first = gr;
  });
  return first;
}

/* ---------- pannello «Flusso» ---------- */
const FLOW = {path: "", list: [], sel: 0, err: "", timer: 0, text: null};
async function flowLoad(t) {
  if (!t || !t.path) { FLOW.list = []; FLOW.err = "Apri un file salvato."; return; }
  if (FLOW.path !== t.path) FLOW.sel = 0;
  FLOW.path = t.path; FLOW.text = t.text;
  try { FLOW.list = await callJ("vis_flow", {name: baseName(t.path), text: t.text}); FLOW.err = FLOW.list.length ? "" : "Nel file non ci sono istruzioni da disegnare."; }
  catch (e) { FLOW.list = []; FLOW.err = e.message; }
}
function flowEdited(t) {
  if ($("rside").hidden || rtab !== "flow" || !t || t !== curTab()) return;
  clearTimeout(FLOW.timer); FLOW.timer = setTimeout(async () => { await flowLoad(t); renderRight(); }, 900);
}
async function flowExport(dg) {
  const t = curTab(); if (!t || !t.path) return;
  const svg = flowSvg(dg); const text = '<?xml version="1.0" encoding="UTF-8"?>\n' + new XMLSerializer().serializeToString(svg);
  const nm = baseName(t.path).replace(/\.[^.]+$/, "") + "-flusso-" + (dg.name === "Programma principale" ? "programma" : dg.name.replace(/\(.*$/, "")).replace(/[^\p{L}\p{N}_-]+/gu, "_") + ".svg";
  const p = await labCreateFile(dirOf(t.path), nm, text); if (p) toast("Diagramma salvato: " + nm + " (si apre con il browser o si inserisce in un documento).");
}
function rFlow(b) {
  const t = curTab();
  if (!t || FLOW.path !== (t && t.path) || FLOW.text !== (t && t.text)) { b.appendChild(el("div", {className: "note", textContent: "Preparo il diagramma…"})); flowLoad(t).then(() => { if (rtab === "flow") renderRight(); }); return; }
  b.appendChild(el("div", {className: "note", textContent: "Diagramma di flusso del file aperto (si aggiorna mentre scrivi). Clic su un blocco = vai alla riga. Rombi: domande (Sì/No) e cicli; parallelogrammi: input/output."}));
  if (FLOW.err) { b.appendChild(el("div", {className: "note", textContent: FLOW.err})); return; }
  FLOW.sel = Math.min(FLOW.sel, FLOW.list.length - 1);
  const sel = el("select", {}, FLOW.list.map((d, i) => el("option", {value: i, textContent: d.name + " (riga " + d.line + ")"}))); sel.value = FLOW.sel;
  sel.onchange = () => { FLOW.sel = +sel.value; renderRight(); };
  const dg = FLOW.list[FLOW.sel];
  b.appendChild(el("div", {className: "row", style: "flex-wrap:wrap;gap:4px"}, [sel, el("button", {className: "btn sm", textContent: "Salva come immagine SVG", onclick: () => flowExport(dg)}),
    el("button", {className: "btn sm", textContent: "Debugger visuale…", disabled: !/\.pyw?$/i.test(t.path), title: "Solo Python", onclick: visualDebug})]));
  const wrap = el("div", {style: "overflow:auto;flex:1;min-height:50vh;border:1px solid var(--line);border-radius:6px"});
  const svg = flowSvg(dg, (l) => goLine(l)); wrap.appendChild(svg); b.appendChild(wrap);
  const line = t.ta.value.slice(0, t.ta.selectionStart).split("\n").length;
  flowHighlight(svg, line);
}

/* ---------- debugger visuale (Python) ---------- */
const VIS = {inputs: {}, steps: 1000};
async function visualDebug() {
  const t = curTab();
  if (!t || !t.path || !/\.pyw?$/i.test(t.path)) { showMsg("Il debugger visuale registra i programmi Python (.py): apri un file Python.\n\nPer C, C++ e Rust c'è il debugger normale (gdb) nel pannello Debug; il diagramma di flusso (pannello «Flusso») funziona anche per C, C++, Java, C#, JavaScript, Go e Rust."); return; }
  if (isDirty(t)) { await saveTab(t); if (isDirty(t)) return; }
  const inp = el("textarea", {spellcheck: false, value: VIS.inputs[t.path] || "", style: "width:100%;min-height:70px;font-family:Consolas,monospace"});
  const steps = el("input", {type: "number", min: 10, max: 5000, value: VIS.steps, style: "width:90px"});
  const ok = await dialog("Debugger visuale — " + baseName(t.path), [
    el("p", {textContent: "LoneCode esegue il programma una volta, per davvero, e registra ogni passo: la riga, le variabili, le funzioni in corso e l'output. Poi puoi andare avanti e indietro con calma (anche tornare indietro, cosa che un debugger normale non fa)."}),
    labelOf("Input del programma (una riga per ogni input(); facoltativo) ", inp),
    labelOf("Passi massimi registrati ", steps),
    el("div", {className: "note", textContent: "Il programma gira con i tuoi permessi, per al massimo 20 secondi. Funziona con un file Python alla volta."})],
    [{label: "Annulla", value: false}, {label: "Registra ed esplora", cls: "primary", value: true}], {wide: true});
  if (!ok) return;
  VIS.inputs[t.path] = inp.value; VIS.steps = Math.max(10, Math.min(5000, +steps.value || 1000));
  setMsg("Registrazione di " + baseName(t.path) + "…");
  let r; try { r = await callJ("vis_trace", {path: t.path, input: inp.value ? (inp.value.endsWith("\n") ? inp.value : inp.value + "\n") : "", steps: String(VIS.steps), confirm: "1"}); } catch (e) { showMsg(e.message); return; }
  let flows = []; try { flows = await callJ("vis_flow", {name: baseName(t.path), text: t.text}); } catch (e) { /* solo il codice */ }
  setMsg("Registrati " + r.steps.length + " passi.");
  visualPlayer(t, r, flows);
}
function visualPlayer(t, r, flows) {
  const lines = t.text.split("\n"), S = r.steps, N = S.length;
  const hits = {}; S.forEach((s) => { if (s.ev === "line") hits[s.line] = (hits[s.line] || 0) + 1; });
  let i = 0, view = "code";
  const head = el("div", {className: "row", style: "flex-wrap:wrap;gap:6px;align-items:center"});
  const slider = el("input", {type: "range", min: 0, max: Math.max(0, N - 1), value: 0, style: "flex:1;min-width:160px"});
  const pos = el("b", {style: "min-width:120px"}), ev = el("div", {className: "note", style: "min-height:1.4em"});
  const btn = (txt, title, fn) => el("button", {className: "btn sm", textContent: txt, title, onclick: fn});
  const tabs2 = el("span", {});
  head.append(btn("⏮", "Inizio (Home)", () => go(0)), btn("◀", "Passo indietro (←)", () => go(i - 1)), slider, btn("▶", "Passo avanti (→)", () => go(i + 1)), btn("⏭", "Fine (End)", () => go(N - 1)), pos, tabs2);
  const left = el("div", {style: "flex:1.25;min-width:0;overflow:auto;max-height:62vh;border:1px solid var(--line);border-radius:6px;background:var(--bg)"});
  const right = el("div", {style: "flex:1;min-width:0;overflow:auto;max-height:62vh"});
  const body = el("div", {style: "display:flex;gap:10px;margin-top:6px"}, [left, right]);
  const codeBox = el("div", {style: "font-family:Consolas,Menlo,monospace;font-size:13px;line-height:1.5"});
  const rows = lines.map((l, k) => {
    const row = el("div", {style: "display:flex;cursor:pointer;white-space:pre", title: "Clic: vai al prossimo passo su questa riga"}, [
      el("span", {textContent: String(k + 1).padStart(4), style: "color:var(--muted);padding:0 8px 0 4px;user-select:none"}),
      el("span", {textContent: hits[k + 1] ? "×" + hits[k + 1] : "", style: "color:var(--muted);width:46px;display:inline-block;font-size:11px", title: "Quante volte viene eseguita"}),
      el("span", {textContent: l || " "})]);
    row.onclick = () => { for (let d = 1; d <= N; d++) { const j = (i + d) % N; if (S[j].line === k + 1) { go(j); return; } } toast("La riga " + (k + 1) + " non viene mai eseguita."); };
    codeBox.appendChild(row); return row;
  });
  const flowBox = el("div", {style: "padding:6px"});
  let svg = null, svgFor = -1;
  const setView = (v) => { view = v; tabs2.textContent = ""; tabs2.append(btn(view === "code" ? "● Codice" : "Codice", "", () => setView("code")), btn(view === "flow" ? "● Diagramma" : "Diagramma", "Diagramma di flusso con il blocco in esecuzione", () => setView("flow"))); svgFor = -1; draw(); };
  const pickFlow = (s) => {
    const fn = s.stack.length ? s.stack[s.stack.length - 1].func : "programma";
    let k = flows.findIndex((d) => (fn === "programma" ? d.name === "Programma principale" : d.name.startsWith(fn + "(") || d.name.includes("." + fn + "(")));
    return k < 0 ? 0 : k;
  };
  function draw() {
    const s = S[i] || {line: 0, stack: [], out: 0, ev: "line"}, prev = S[i - 1];
    pos.textContent = N ? "Passo " + (i + 1) + " di " + N + " · riga " + s.line : "Nessun passo";
    slider.value = i;
    const top = s.stack[s.stack.length - 1];
    ev.textContent = s.ev === "return" ? "↩ " + (top ? top.func : "") + " restituisce " + s.ret : s.ev === "exception" ? "⚠ errore: " + s.exc : (top && top.func !== "programma" ? "dentro " + top.func + "() — " : "") + "sta per eseguire la riga " + s.line;
    // codice o diagramma
    left.textContent = "";
    if (view === "code") {
      left.appendChild(codeBox);
      rows.forEach((row, k) => { row.style.background = k + 1 === s.line ? "rgba(255,200,0,.22)" : prev && k + 1 === prev.line ? "rgba(255,255,255,.05)" : ""; row.style.outline = k + 1 === s.line ? "1px solid var(--acc)" : ""; });
      const cur = rows[s.line - 1]; if (cur) { const top2 = cur.offsetTop - left.clientHeight / 3; if (cur.offsetTop < left.scrollTop + 20 || cur.offsetTop > left.scrollTop + left.clientHeight - 40) left.scrollTop = top2; }
    } else {
      left.appendChild(flowBox);
      if (!flows.length) { flowBox.textContent = "Diagramma non disponibile per questo file."; }
      else {
        const k = pickFlow(s);
        if (k !== svgFor) { flowBox.textContent = ""; flowBox.appendChild(el("div", {className: "note", textContent: flows[k].name})); svg = flowSvg(flows[k], (l) => { const j = S.findIndex((x, q) => q > i && x.line === l); if (j >= 0) go(j); }); flowBox.appendChild(svg); svgFor = k; }
        const g = flowHighlight(svg, s.line); if (g && g.scrollIntoView) g.scrollIntoView({block: "nearest", inline: "nearest"});
      }
    }
    // variabili, funzioni, output
    right.textContent = "";
    right.appendChild(ev);
    right.appendChild(el("div", {className: "grp", textContent: "Funzioni in corso e variabili"}));
    s.stack.slice().reverse().forEach((f, k) => {
      const depth = s.stack.length - 1 - k, pf = prev && prev.stack[depth] && prev.stack[depth].func === f.func ? prev.stack[depth] : null;
      const old = {}; if (pf) pf.vars.forEach((v) => { old[v[0]] = v[1]; });
      const box = el("div", {style: "border:1px solid " + (k === 0 ? "var(--acc)" : "var(--line)") + ";border-radius:6px;padding:4px 6px;margin:4px 0"});
      box.appendChild(el("b", {textContent: (f.func === "programma" ? "programma principale" : f.func + "()") + " · riga " + f.line}));
      const vs = f.vars.filter((v) => v[2] !== "funzione" && v[2] !== "classe");
      if (!vs.length) box.appendChild(el("div", {className: "note", textContent: "(nessuna variabile)"}));
      vs.forEach((v) => {
        const changed = pf && old[v[0]] !== v[1], isNew = pf && !(v[0] in old);
        box.appendChild(el("div", {style: "display:flex;gap:8px;font-family:Consolas,monospace;font-size:12.5px;padding:1px 0" + (changed ? ";background:rgba(255,200,0,.18)" : "")}, [
          el("span", {textContent: v[0], style: "min-width:70px;color:var(--silver)"}), el("span", {textContent: v[1], style: "flex:1;word-break:break-all"}), el("small", {textContent: v[2] + (isNew ? " · nuova" : changed ? " · cambiata" : ""), style: "color:var(--muted)"})]));
      });
      const fns = f.vars.filter((v) => v[2] === "funzione" || v[2] === "classe");
      if (fns.length) box.appendChild(el("div", {className: "note", textContent: "Definite: " + fns.map((v) => v[0] + (v[2] === "funzione" ? "()" : "")).join(", ")}));
      right.appendChild(box);
    });
    right.appendChild(el("div", {className: "grp", textContent: "Output"}));
    const outText = r.output.slice(0, s.out), newPart = prev ? r.output.slice(prev.out, s.out) : "";
    const pre = el("pre", {style: "white-space:pre-wrap;margin:2px 0;max-height:22vh;overflow:auto;background:var(--bg);padding:6px;border-radius:6px"});
    pre.append(document.createTextNode(outText.slice(0, outText.length - newPart.length)), el("span", {textContent: newPart, style: "background:rgba(80,200,120,.25)"}));
    if (!outText) pre.textContent = "(ancora niente)";
    right.appendChild(pre);
    if (i === N - 1 || !N) {
      if (r.error) right.appendChild(el("div", {style: "color:var(--err2);margin-top:6px"}, [el("b", {textContent: "Il programma si ferma con un errore" + (r.error_line ? " alla riga " + r.error_line : "") + ": "}), document.createTextNode(r.error)]));
      if (r.error && typeof explainError === "function") { const x = explainError(r.error); if (x) right.appendChild(el("div", {className: "note", textContent: "💡 " + x})); }
      if (r.limit) right.appendChild(el("div", {className: "note", textContent: "Registrazione fermata dopo " + N + " passi (limite). Se è un ciclo infinito, guarda come cambiano le variabili del ciclo; altrimenti aumenta i passi."}));
      if (!r.error && !r.limit) right.appendChild(el("div", {style: "color:var(--ok);margin-top:6px", textContent: "✓ Programma terminato."}));
    }
  }
  function go(k) { if (!N) return; i = Math.max(0, Math.min(N - 1, k)); draw(); }
  slider.oninput = () => go(+slider.value);
  const onKey = (e) => {
    if ($("modal").hidden) { document.removeEventListener("keydown", onKey, true); return; }
    if (e.target.tagName === "INPUT" && e.target.type !== "range") return;
    const k = {ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: N - 1}[e.key];
    if (k != null) { e.preventDefault(); e.stopPropagation(); go(k); }
  };
  document.addEventListener("keydown", onKey, true);
  const kids = [head, body];
  if (!N && r.error) kids.push(el("div", {style: "color:var(--err2)", textContent: r.error + (r.error_line ? " (riga " + r.error_line + ")" : "")}));
  const pr = dialog("Debugger visuale — " + baseName(t.path) + (N ? " (" + N + " passi registrati)" : ""), kids, [{label: "Chiudi", value: null}, {label: "Vai a questa riga nell'editor", value: "go"}, {label: "Registra di nuovo…", value: "again"}]);
  const mb = head.closest(".mbox"); if (mb) mb.style.width = "min(1320px, 97vw)";
  setView(flows.length && modeNow() === "beginner" ? "flow" : "code");
  pr.then((v) => {
    document.removeEventListener("keydown", onKey, true);
    if (v === "go" && S[i]) goLine(S[i].line); else if (v === "again") visualDebug();
  });
  if (!N && r.error_line) goLine(r.error_line);
}
