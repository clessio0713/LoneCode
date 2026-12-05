/* ===================== Punto 17: documentazione =====================
   - Manuale di LoneCode (docs/MANUALE.md, lo stesso file distribuito con il programma): F1, con ricerca.
   - Documentare il codice (docgen.rs): commento per la funzione sotto il cursore, documento del progetto
     (Markdown o HTML) con le funzioni non documentate, README di partenza. Mai sovrascrivere file. */
let MANUAL_TEXT = null;

/* Markdown semplice → nodi (titoli, paragrafi, elenchi, codice, **grassetto**, `codice`) */
function mdInline(s) {
  const out = []; const re = /(\*\*[^*]+\*\*|`[^`]+`|_[^_]+_)/g; let last = 0, m;
  while ((m = re.exec(s))) {
    if (m.index > last) out.push(document.createTextNode(s.slice(last, m.index)));
    const t = m[0];
    out.push(t.startsWith("**") ? el("b", {textContent: t.slice(2, -2)}) : t.startsWith("`") ? el("code", {textContent: t.slice(1, -1), style: "background:var(--panel2);padding:0 3px;border-radius:3px"}) : el("i", {textContent: t.slice(1, -1)}));
    last = m.index + t.length;
  }
  if (last < s.length) out.push(document.createTextNode(s.slice(last)));
  return out;
}
function mdRender(text) {
  const box = el("div", {style: "line-height:1.55"}), lines = text.split("\n"); let i = 0, list = null, para = [];
  const flushP = () => { if (para.length) { box.appendChild(el("p", {}, mdInline(para.join(" ")))); para = []; } };
  while (i < lines.length) {
    const l = lines[i];
    if (l.startsWith("```")) { flushP(); list = null; const code = []; i++; while (i < lines.length && !lines[i].startsWith("```")) code.push(lines[i++]); box.appendChild(el("pre", {textContent: code.join("\n"), style: "background:var(--panel2);padding:8px;border-radius:6px;white-space:pre-wrap"})); i++; continue; }
    const h = /^(#{1,4})\s+(.*)$/.exec(l);
    if (h) { flushP(); list = null; box.appendChild(el("h" + Math.min(6, h[1].length + 1), {}, mdInline(h[2]))); i++; continue; }
    const li = /^\s*(?:[-*]|\d+\.)\s+(.*)$/.exec(l);
    if (li) { flushP(); if (!list) { list = el(/^\s*\d+\./.test(l) ? "ol" : "ul", {}); box.appendChild(list); } list.appendChild(el("li", {}, mdInline(li[1]))); i++; continue; }
    if (!l.trim()) { flushP(); list = null; i++; continue; }
    if (list && /^\s{2,}\S/.test(l)) { list.lastChild.append(document.createTextNode(" "), ...mdInline(l.trim())); i++; continue; }
    list = null; para.push(l.trim()); i++;
  }
  flushP();
  return box;
}
async function manualDialog(query) {
  if (MANUAL_TEXT == null) { try { MANUAL_TEXT = await callJ("doc_manual"); } catch (e) { showMsg(e.message); return; } }
  // capitoli: «## Titolo»; l'ultimo («Scorciatoie») è completato con quelle in uso adesso
  const parts = MANUAL_TEXT.split(/\n(?=## )/), intro = parts.shift();
  const keys = CMDS.filter((c) => keyOf(c)).map((c) => "- **" + keyOf(c).replace(/\+/g, "+") + "** — " + c[1]).join("\n");
  const secs = parts.map((p) => { const nl = p.indexOf("\n"); return {title: p.slice(3, nl).trim(), body: p.slice(nl + 1)}; });
  const sc = secs.find((s) => s.title === "Scorciatoie"); if (sc) sc.body += "\n" + keys + "\n";
  const q = txt("Cerca nel manuale (es. breakpoint, zip, laboratorio)", query || ""), toc = el("div", {className: "plist", style: "max-height:60vh;overflow:auto;min-width:220px"});
  const view = el("div", {style: "flex:1;max-height:60vh;overflow:auto;padding:0 10px"});
  let cur = 0;
  const show = (k) => {
    cur = k; view.textContent = ""; const s = secs[k];
    if (k < 0) { view.appendChild(mdRender(intro)); } else { view.appendChild(el("h2", {textContent: s.title})); view.appendChild(mdRender(s.body)); }
    view.scrollTop = 0; draw();
  };
  const match = (s) => { const w = q.value.trim().toLowerCase(); return !w || (s.title + "\n" + s.body).toLowerCase().includes(w); };
  function draw() {
    toc.textContent = "";
    if (!q.value.trim()) toc.appendChild(el("div", {className: cur === -1 ? "on" : "", onclick: () => show(-1)}, [el("span", {textContent: "Introduzione"})]));
    const found = secs.map((s, k) => [s, k]).filter(([s]) => match(s));
    found.forEach(([s, k]) => toc.appendChild(el("div", {className: k === cur ? "on" : "", onclick: () => show(k)}, [el("span", {textContent: s.title})])));
    if (!found.length) toc.appendChild(el("div", {className: "note", textContent: "Nessun capitolo contiene «" + q.value.trim() + "»."}));
  }
  q.oninput = () => { const f = secs.findIndex(match); if (q.value.trim() && f >= 0) show(f); else draw(); };
  const pr = dialog("Manuale di LoneCode", [q, el("div", {style: "display:flex;gap:10px;margin-top:8px"}, [toc, view])], [{label: "Chiudi", value: null}], {wide: true});
  const mb = q.closest(".mbox"); if (mb) mb.style.width = "min(1100px, 96vw)";
  if (query) { const f = secs.findIndex(match); show(f >= 0 ? f : -1); } else show(-1);
  return pr;
}

/* ---------- file nuovi senza sovrascrivere: nome, nome-2, nome-3… ---------- */
async function createUnique(dir, name, text) {
  const dot = name.lastIndexOf("."), base = dot > 0 ? name.slice(0, dot) : name, ext = dot > 0 ? name.slice(dot) : "";
  for (let n = 1; n < 50; n++) {
    const nm = n === 1 ? name : base + "-" + n + ext;
    let path;
    try { path = await call("create", {dir, name: nm, kind: "file"}); } catch (e) { if (/esiste/i.test(e.message)) continue; showMsg(e.message); return null; }
    const r = await api("save", {path, content: text}); if (!r.ok) { showMsg(r.error); return null; }
    return path;
  }
  showMsg("Troppi file con lo stesso nome in questa cartella."); return null;
}

/* ---------- documenta la funzione sotto il cursore ---------- */
async function docFunction() {
  const t = curTab(); if (!t || !t.path) { toast("Apri il file con la funzione da documentare."); return; }
  const line = t.ta.value.slice(0, t.ta.selectionStart).split("\n").length;
  let r; try { r = await callJ("doc_stub", {name: baseName(t.path), text: t.text, line: String(line)}); } catch (e) { showMsg(e.message); return; }
  const lines = t.text.split("\n"), add = r.text.replace(/\n$/, "").split("\n");
  const cr = (lines[r.line - 1] || lines[r.line - 2] || "").endsWith("\r") ? "\r" : "";
  lines.splice(r.line - 1, 0, ...add.map((l) => l + cr));
  const ok = await applyEdit(t, lines.join("\n"), "Documenta «" + r.func + "»", "Commento di documentazione nello stile del linguaggio, con i parametri già elencati. Dopo «Applica» sostituisci le frasi «Descrivi…» e «descrizione…» con le tue.");
  if (ok) { goLine(r.line); }
}

/* ---------- documentazione del progetto ---------- */
async function docProject() {
  if (!cwd) { showMsg("Scegli prima la cartella del progetto."); return; }
  const fmt = el("select", {}, [["md", "Markdown (.md) — si legge su GitHub e in LoneCode"], ["html", "Pagina web (.html) — si apre con il browser e si stampa"]].map(([v, l]) => el("option", {value: v, textContent: l})));
  const v = await dialog("Documentazione del progetto", [el("p", {textContent: "LoneCode legge i file del progetto (Python, C, C++, Java, C#, JavaScript/TypeScript, Go, Rust, Kotlin, PHP, Swift, Dart, Scala), trova funzioni e metodi con i loro commenti di documentazione e crea un documento nuovo con indice e descrizioni. Nessun file esistente viene modificato."}),
    labelOf("Formato ", fmt), el("div", {className: "note", textContent: "Cartella: " + cwd + " (sono escluse node_modules, target, build, dist, .git e le cartelle nascoste)."})],
    [{label: "Annulla", value: null}, {label: "Analizza", cls: "primary", value: true}], {wide: true});
  if (!v) return;
  setMsg("Analisi del progetto…");
  let r; try { r = await callJ("doc_project", {dir: cwd, format: fmt.value, date: new Date().toLocaleDateString("it-IT")}); } catch (e) { showMsg(e.message); return; }
  const st = r.stats;
  setMsg(st.funcs + " funzioni, " + st.documented + " documentate.");
  const kids = [el("p", {}, [el("b", {textContent: st.files + " file · " + st.funcs + " funzioni · " + st.documented + " documentate (" + st.percent + "%)"})])];
  const bar = el("div", {style: "height:10px;border-radius:5px;background:var(--panel2);overflow:hidden;margin:4px 0 8px"}, [el("div", {style: "height:100%;width:" + st.percent + "%;background:var(--ok)"})]);
  kids.push(bar);
  if (st.missing.length) {
    kids.push(el("div", {className: "grp", textContent: "Funzioni senza documentazione (clic = apri; poi «Documenta la funzione»)"}));
    const list = el("div", {className: "plist", style: "max-height:40vh;overflow:auto"});
    st.missing.slice(0, 300).forEach((m) => list.appendChild(el("div", {onclick: () => closeModal({open: m})}, [el("span", {textContent: m.name}), el("small", {textContent: m.path + ":" + m.line})])));
    if (st.missing.length > 300) list.appendChild(el("div", {className: "note", textContent: "… e altre " + (st.missing.length - 300)}));
    kids.push(list);
  } else if (st.funcs) kids.push(el("div", {style: "color:var(--ok)", textContent: "✓ Tutte le funzioni hanno un commento di documentazione."}));
  else kids.push(el("div", {className: "note", textContent: "Nel progetto non ci sono funzioni nei linguaggi supportati."}));
  const name = "DOCUMENTAZIONE." + (fmt.value === "html" ? "html" : "md");
  const res = await dialog("Documentazione del progetto", kids, [{label: "Chiudi", value: null}, {label: "Salva " + name, cls: "primary", value: "save"}], {wide: true});
  if (res && res.open) { const sep = cwd.includes("\\") ? "\\" : "/"; await openFile(cwd.replace(/[\\/]$/, "") + sep + res.open.path.split("/").join(sep), res.open.line); toast("Cursore sulla funzione: palette → «Documentazione: documenta la funzione sotto il cursore»."); return; }
  if (res !== "save") return;
  const p = await createUnique(cwd, name, r.text); if (!p) return;
  await openFile(p);
  if (fmt.value === "html") previewOpen();
  toast("Creato " + baseName(p) + ". Per aggiornarlo rigeneralo: viene creato un file nuovo, quello vecchio resta.");
}
async function docReadme() {
  if (!cwd) { showMsg("Scegli prima la cartella del progetto."); return; }
  let text; try { text = await callJ("doc_readme", {dir: cwd, author: (SET().gitName || "").trim()}); } catch (e) { showMsg(e.message); return; }
  let path; try { path = await call("create", {dir: cwd, name: "README.md", kind: "file"}); } catch (e) {
    if (/esiste/i.test(e.message)) { const sep = cwd.includes("\\") ? "\\" : "/"; await openFile(cwd.replace(/[\\/]$/, "") + sep + "README.md"); toast("README.md esiste già: l'ho aperto, non l'ho cambiato."); return; }
    showMsg(e.message); return;
  }
  const r = await api("save", {path, content: text}); if (!r.ok) { showMsg(r.error); return; }
  await openFile(path); toast("README.md creato: completa le parti da descrivere.");
}
