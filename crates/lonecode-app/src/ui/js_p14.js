/* ===================== Punto 14: Laboratorio didattico =====================
   Raccolte di esercizi (*.lclab.json) con verifica automatica vera (lab.rs), progressi
   salvati nel progetto (.lonecode/lab.json), risultati esportabili in CSV, editor per il docente. */
const LAB = {path: "", c: null, sel: 0, prog: {}, hintN: {}, okRun: false};
const labDir = () => dirOf(LAB.path);
const labKey = () => baseName(LAB.path);
const labStudent = () => (SET().labStudent || "").trim();

async function labOpen(path) {
  try {
    const c = await callJ("lab_load", {path, teacher: "1"});
    LAB.path = path; LAB.c = c; LAB.sel = 0; LAB.hintN = {}; LAB.okRun = false;
    try { const p = await callJ("proj_get", {dir: dirOf(path), name: "lab"}); LAB.prog = p && typeof p === "object" ? p : {}; } catch (e) { LAB.prog = {}; }
    showRight(true, "lab");
  } catch (e) { showMsg(e.message); }
}
function labProg(i) { const k = labKey(); return ((LAB.prog[k] || {}).ex || {})[i] || null; }
async function labSaveProg(i, r) {
  const k = labKey(); LAB.prog[k] = LAB.prog[k] || {title: LAB.c.title, ex: {}};
  const old = LAB.prog[k].ex[i] || {best: 0, attempts: 0};
  LAB.prog[k].student = labStudent();
  LAB.prog[k].ex[i] = {best: Math.max(old.best || 0, r.score), points: r.points, passed: r.passed, total: r.total, attempts: (old.attempts || 0) + 1, last: Date.now(), done: old.done || r.passed === r.total};
  try { await call("proj_set", {dir: labDir(), name: "lab", data: JSON.stringify(LAB.prog)}); } catch (e) { toast("Progressi non salvati: " + e.message); }
}
async function labPick() {
  if (!cwd) { showMsg("Scegli prima la cartella di lavoro."); return; }
  let files = []; try { files = (await callJ("list_files", {dir: cwd})).files.filter((f) => f.endsWith(".lclab.json")); } catch (e) { /* cartella troppo grande: si scrive il percorso */ }
  const sep = cwd.includes("\\") ? "\\" : "/";
  if (!files.length) { const p = await askText("Apri raccolta di esercizi", "Percorso del file .lclab.json", "", "Nella cartella di lavoro non ci sono raccolte. Puoi creare quella di esempio o una nuova (docente)."); if (p) labOpen(p.trim()); return; }
  const box = el("div", {className: "plist"}); files.forEach((f) => box.appendChild(el("div", {onclick: () => closeModal && closeModal(f)}, [el("span", {textContent: f})])));
  const f = await dialog("Raccolte di esercizi", [box], [{label: "Chiudi", value: null}]);
  if (f) labOpen(cwd.replace(/[\\/]$/, "") + sep + f.split("/").join(sep));
}
async function labCreateFile(dir, name, text) {
  let path;
  try { path = await call("create", {dir, name, kind: "file"}); } catch (e) { showMsg(e.message.includes("esiste") ? "Esiste già «" + name + "»: aprilo con «Apri raccolta…» oppure scegli un altro nome." : e.message); return null; }
  const r = await api("save", {path, content: text}); if (!r.ok) { showMsg(r.error); return null; }
  return path;
}
const LAB_SAMPLE = {title: "Python: primi esercizi", author: "LoneCode (esempio)", exercises: [
  {title: "Ciao mondo", ext: "py", points: 1, text: "Scrivi un programma che stampa esattamente:\nCiao mondo!", starter: "# Scrivi qui il tuo programma\n", hints: ["Si usa la funzione print().", "Il testo va tra virgolette: print(\"...\")"], solution: "print(\"Ciao mondo!\")\n", tests: [{input: "", expected: "Ciao mondo!"}]},
  {title: "Somma di due numeri", ext: "py", points: 2, text: "Leggi due numeri interi (uno per riga) e stampa la loro somma.\nEsempio: con 3 e 4 stampa 7.", starter: "a = int(input())\n# leggi anche b e stampa la somma\n", hints: ["input() legge una riga come testo: int(...) la trasforma in numero.", "print(a + b)"], solution: "a = int(input())\nb = int(input())\nprint(a + b)\n", tests: [{input: "3\n4\n", expected: "7"}, {input: "-5\n5\n", expected: "0"}, {input: "100\n23\n", expected: "123"}]},
  {title: "Pari o dispari", ext: "py", points: 2, text: "Leggi un numero intero e stampa «pari» se è pari, «dispari» altrimenti.", starter: "n = int(input())\n", hints: ["Il resto della divisione per 2 si scrive n % 2.", "if n % 2 == 0: ... else: ..."], solution: "n = int(input())\nprint(\"pari\" if n % 2 == 0 else \"dispari\")\n", tests: [{input: "4\n", expected: "pari"}, {input: "7\n", expected: "dispari"}, {input: "0\n", expected: "pari"}]},
  {title: "Fattoriale", ext: "py", points: 3, text: "Leggi n (da 0 a 20) e stampa n! = 1 × 2 × … × n (0! vale 1).", starter: "n = int(input())\n", hints: ["Parti da risultato = 1 e moltiplica con un ciclo for.", "for i in range(2, n + 1): risultato *= i"], solution: "n = int(input())\nr = 1\nfor i in range(2, n + 1):\n    r *= i\nprint(r)\n", tests: [{input: "0\n", expected: "1"}, {input: "5\n", expected: "120"}, {input: "10\n", expected: "3628800"}]},
  {title: "Media dei voti", ext: "py", points: 2, text: "Leggi tre voti (uno per riga, anche con decimali) e stampa la media.", starter: "", hints: ["float(input()) legge un numero con la virgola (col punto).", "media = (a + b + c) / 3"], solution: "a = float(input())\nb = float(input())\nc = float(input())\nprint(round((a + b + c) / 3, 2))\n", tests: [{input: "6\n7\n8\n", expected: "7", mode: "numeri"}, {input: "5.5\n6\n9\n", expected: "6.83", mode: "numeri", hint: "Arrotonda a 2 decimali: round(x, 2)"}]}
]};
async function labSample() {
  if (!cwd) { showMsg("Scegli prima la cartella di lavoro."); return; }
  const p = await labCreateFile(cwd, "esempio-python.lclab.json", JSON.stringify(LAB_SAMPLE, null, 2));
  if (p) { await labOpen(p); toast("Raccolta di esempio creata: 5 esercizi di Python."); }
}
/* file di lavoro dello studente: <cartella della raccolta>/<nome raccolta>/esN.ext (mai sovrascritto) */
async function labWorkFile(i) {
  const ex = LAB.c.exercises[i], sep = LAB.path.includes("\\") ? "\\" : "/";
  const folder = labKey().replace(/\.lclab\.json$/, "");
  try { await call("create", {dir: labDir(), name: folder, kind: "dir"}); } catch (e) { /* esiste già */ }
  const dir = labDir().replace(/[\\/]$/, "") + sep + folder;
  let name = "es" + (i + 1) + "." + ex.ext;
  const m = ex.ext === "java" && /public class (\w+)/.exec(ex.starter); if (m) name = m[1] + ".java";
  const sub = ex.ext === "java" ? "es" + (i + 1) : "";
  let d = dir; if (sub) { try { await call("create", {dir, name: sub, kind: "dir"}); } catch (e) { /* esiste */ } d = dir + sep + sub; }
  const path = d + sep + name;
  try { const s = await callJ("stat_many", {paths: path}); if (s[0]) return path; } catch (e) { /* da creare */ }
  return await labCreateFile(d, name, ex.starter || "");
}
async function labStart(i) {
  const p = await labWorkFile(i); if (!p) return;
  await openFile(p); toast("Esercizio «" + LAB.c.exercises[i].title + "»: scrivi la soluzione, poi «Verifica».");
}
async function labVerify(i) {
  const ex = LAB.c.exercises[i];
  const t = curTab(); let path = t && t.path;
  if (!path || !path.toLowerCase().endsWith("." + ex.ext)) { const p = await labWorkFile(i); if (!p) return; path = p; await openFile(p); }
  const tab = tabs.find((x) => samePath(x.path, path));
  if (tab && isDirty(tab)) { await saveTab(tab); if (isDirty(tab)) return; }
  if (!LAB.okRun && !(await confirmBox("Verificare l'esercizio?", "La verifica esegue il tuo programma (" + baseName(path) + ") una volta per ogni caso di prova, con il suo input, e confronta l'output con quello atteso. Gira con i tuoi permessi.", "Verifica"))) return;
  LAB.okRun = true; setMsg("Verifica in corso…");
  let r; try { r = await callJ("lab_check", {collection: LAB.path, index: String(i), path, confirm: "1"}); } catch (e) { showMsg(e.message); return; }
  setMsg(r.passed === r.total ? "Tutti i casi superati!" : r.passed + " casi su " + r.total + " superati.");
  await labSaveProg(i, r); renderRight();
  const box = el("div", {});
  box.appendChild(el("p", {}, [el("b", {textContent: (r.passed === r.total ? "✓ Esercizio superato! " : "Casi superati: " + r.passed + " su " + r.total + ". ") + "Punti: " + r.score + " / " + r.points})]));
  r.cases.forEach((c) => {
    const d = el("div", {style: "border:1px solid var(--line);border-radius:6px;padding:6px 8px;margin:6px 0"});
    d.appendChild(el("b", {textContent: (c.ok ? "✓ " : "✗ ") + "Caso " + c.n + (c.mode !== "esatto" ? " (confronto: " + c.mode + ")" : ""), style: "color:" + (c.ok ? "var(--ok)" : "var(--err2)")}));
    if (c.input) d.appendChild(el("pre", {textContent: "Input:\n" + c.input.replace(/\n$/, ""), style: "white-space:pre-wrap;margin:4px 0"}));
    if (!c.ok) {
      d.appendChild(el("pre", {textContent: "Atteso:\n" + c.expected + "\n\nOttenuto:\n" + (c.got || "(niente)"), style: "white-space:pre-wrap;margin:4px 0"}));
      if (c.timed_out) d.appendChild(el("div", {className: "note", textContent: "Il programma ha superato il tempo massimo: forse un ciclo infinito, o aspetta un input in più."}));
      else if (c.exit !== 0 && c.stderr) { d.appendChild(el("pre", {textContent: c.stderr.trim().split("\n").slice(-6).join("\n"), style: "white-space:pre-wrap;color:var(--err2);margin:4px 0"})); const x = explainError(c.stderr); if (x) d.appendChild(el("div", {className: "note", textContent: "💡 " + x})); }
      else if (c.got && c.expected && c.got.trim().toLowerCase() === c.expected.trim().toLowerCase()) d.appendChild(el("div", {className: "note", textContent: "💡 Quasi: cambia solo qualche maiuscola o minuscola."}));
      else if (c.got && c.expected && c.got.replace(/\s+/g, "") === c.expected.replace(/\s+/g, "")) d.appendChild(el("div", {className: "note", textContent: "💡 Quasi: cambiano solo spazi o a capo."}));
      if (c.hint) d.appendChild(el("div", {className: "note", textContent: "Suggerimento del docente: " + c.hint}));
    }
    box.appendChild(d);
  });
  await dialog("Verifica — " + ex.title, [box], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
function labHint(i) {
  const ex = LAB.c.exercises[i], n = LAB.hintN[i] || 0;
  if (!ex.hints.length) { toast("Per questo esercizio non ci sono suggerimenti."); return; }
  LAB.hintN[i] = Math.min(n + 1, ex.hints.length); renderRight();
}
async function labExport() {
  const st = labStudent() || (await askText("Esporta risultati", "Nome dello studente (va nel file)", "")) || "";
  if (!st.trim()) return; if (st !== labStudent()) setSetting("labStudent", st.trim());
  const rows = [["studente", "raccolta", "n", "esercizio", "punti", "punti_massimi", "casi_superati", "casi_totali", "tentativi", "ultima_verifica"]];
  LAB.c.exercises.forEach((e, i) => { const p = labProg(i); rows.push([st.trim(), LAB.c.title, i + 1, e.title, p ? p.best : 0, e.points, p ? p.passed : 0, e.tests.length, p ? p.attempts : 0, p ? new Date(p.last).toISOString() : ""]); });
  const csv = rows.map((r) => r.map(csvCell).join(",")).join("\r\n") + "\r\n";
  const d = new Date(), stamp = d.getFullYear() + String(d.getMonth() + 1).padStart(2, "0") + String(d.getDate()).padStart(2, "0") + "-" + String(d.getHours()).padStart(2, "0") + String(d.getMinutes()).padStart(2, "0");
  const name = "risultati-" + st.trim().replace(/[^\p{L}\p{N}_-]+/gu, "_").slice(0, 40) + "-" + stamp + ".csv";
  const p = await labCreateFile(labDir(), name, csv); if (p) toast("Risultati esportati: " + name + " (si apre con Excel o LibreOffice).");
}
function rLab(b) {
  $("rside").classList.add("wide");
  if (!LAB.c) {
    b.appendChild(el("div", {className: "note", textContent: "Laboratorio: raccolte di esercizi con verifica automatica. Lo studente scrive il programma, LoneCode lo esegue con gli input del docente e confronta l'output."}));
    b.appendChild(el("button", {className: "btn primary", textContent: "Apri raccolta…", onclick: labPick}));
    b.appendChild(el("button", {className: "btn", textContent: "Crea la raccolta di esempio (Python)", onclick: labSample}));
    b.appendChild(el("button", {className: "btn", textContent: "Nuova raccolta (docente)…", onclick: () => labEditor(null)}));
    return;
  }
  const c = LAB.c, tot = c.exercises.reduce((s, e) => s + e.points, 0), got = c.exercises.reduce((s, e, i) => s + ((labProg(i) || {}).best || 0), 0);
  b.appendChild(el("div", {className: "grp", textContent: c.title || labKey()}));
  if (c.author) b.appendChild(el("div", {className: "note", textContent: "Docente: " + c.author}));
  const stIn = txt("Il tuo nome (per i risultati)", labStudent()); stIn.onchange = () => setSetting("labStudent", stIn.value.trim()); b.appendChild(el("label", {className: "fld"}, ["Studente", stIn]));
  b.appendChild(el("div", {className: "note", textContent: "Punteggio: " + (Math.round(got * 100) / 100) + " / " + tot + " · superati " + c.exercises.filter((e, i) => (labProg(i) || {}).done).length + " su " + c.exercises.length}));
  c.exercises.forEach((e, i) => {
    const p = labProg(i), mark = !p ? "○" : p.done ? "✓" : "◐";
    b.appendChild(el("div", {className: "item" + (i === LAB.sel ? " on" : ""), style: i === LAB.sel ? "background:var(--panel2)" : "", onclick: () => { LAB.sel = i; renderRight(); }}, [el("span", {textContent: mark + " " + (i + 1) + ". " + e.title}), el("small", {textContent: (p ? p.best : 0) + "/" + e.points + " pt"})]));
  });
  const e = c.exercises[LAB.sel];
  if (e) {
    b.appendChild(el("div", {className: "grp", textContent: (LAB.sel + 1) + ". " + e.title + " (." + e.ext + ", " + e.points + " pt, " + e.tests.length + " casi di prova)", style: "margin-top:8px"}));
    b.appendChild(el("pre", {textContent: e.text || "(nessun testo)", style: "white-space:pre-wrap;font-size:12.5px"}));
    for (let k = 0; k < (LAB.hintN[LAB.sel] || 0); k++) b.appendChild(el("div", {className: "note", textContent: "💡 " + e.hints[k]}));
    b.appendChild(el("div", {className: "row", style: "flex-wrap:wrap;gap:4px"}, [
      el("button", {className: "btn sm", textContent: "Apri / inizia", onclick: () => labStart(LAB.sel)}),
      el("button", {className: "btn sm primary", textContent: "Verifica", onclick: () => labVerify(LAB.sel)}),
      el("button", {className: "btn sm", textContent: "Suggerimento (" + (LAB.hintN[LAB.sel] || 0) + "/" + e.hints.length + ")", disabled: !e.hints.length, onclick: () => labHint(LAB.sel)})]));
  }
  b.appendChild(el("div", {className: "row", style: "flex-wrap:wrap;gap:4px;margin-top:8px"}, [
    el("button", {className: "btn sm", textContent: "Esporta risultati (CSV)", onclick: labExport}),
    el("button", {className: "btn sm", textContent: "Modifica (docente)…", onclick: () => labEditor(LAB.path)}),
    el("button", {className: "btn sm", textContent: "Chiudi raccolta", onclick: () => { LAB.c = null; LAB.path = ""; renderRight(); }})]));
}

/* ---------- editor del docente ---------- */
const LAB_LANGS = [["py", "Python"], ["c", "C"], ["cpp", "C++"], ["java", "Java"], ["js", "JavaScript"], ["cs", "C#"], ["rs", "Rust"], ["go", "Go"], ["rb", "Ruby"], ["php", "PHP"], ["lua", "Lua"], ["pas", "Pascal"], ["kt", "Kotlin"], ["ts", "TypeScript"]];
async function labEditExercise(ex) {
  const ta = (v, h) => el("textarea", {spellcheck: false, value: v || "", style: "width:100%;min-height:" + (h || 70) + "px;font-family:Consolas,monospace;font-size:12.5px"});
  const title = txt("Titolo", ex.title), lang = el("select", {}, LAB_LANGS.map(([v, l]) => el("option", {value: v, textContent: l}))), pts = txt("Punti", String(ex.points == null ? 1 : ex.points));
  lang.value = ex.ext || "py";
  const text = ta(ex.text, 70), starter = ta(ex.starter, 60), sol = ta(ex.solution, 80), hints = ta((ex.hints || []).join("\n"), 40);
  const tests = (ex.tests || []).map((t) => Object.assign({mode: "esatto", hint: ""}, t)); const tbox = el("div", {});
  const drawTests = () => {
    tbox.textContent = "";
    tests.forEach((t, k) => {
      const i = ta(t.input, 40), o = ta(t.expected, 40), m = el("select", {}, [["esatto", "esatto (spazi finali ignorati)"], ["contiene", "contiene"], ["numeri", "solo i numeri"], ["maiuscole", "ignora maiuscole"]].map(([v, l]) => el("option", {value: v, textContent: l}))), h = txt("Suggerimento se sbaglia (facoltativo)", t.hint);
      m.value = t.mode; i.oninput = () => { t.input = i.value; }; o.oninput = () => { t.expected = o.value; }; m.onchange = () => { t.mode = m.value; }; h.oninput = () => { t.hint = h.value; };
      tbox.appendChild(el("div", {style: "border:1px solid var(--line);border-radius:6px;padding:6px;margin:4px 0"}, [el("b", {textContent: "Caso " + (k + 1)}), labelOf("Input (una riga per ogni input()) ", i), labelOf("Output atteso ", o), labelOf("Confronto ", m), h,
        el("button", {className: "btn sm danger", textContent: "Togli il caso", onclick: () => { tests.splice(k, 1); drawTests(); }})]));
    });
    tbox.appendChild(el("button", {className: "btn sm", textContent: "+ Caso di prova", onclick: () => { tests.push({input: "", expected: "", mode: "esatto", hint: ""}); drawTests(); }}));
  };
  drawTests();
  const v = await dialog("Esercizio", [labelOf("Titolo ", title), el("div", {className: "row"}, [labelOf("Linguaggio ", lang), labelOf("Punti ", pts)]), labelOf("Testo per lo studente ", text), labelOf("Codice di partenza ", starter),
    labelOf("Suggerimenti (uno per riga, mostrati uno alla volta) ", hints), labelOf("Soluzione (solo per il docente: serve a provare i casi) ", sol), el("div", {className: "grp", textContent: "Casi di prova"}), tbox],
    [{label: "Annulla", value: null}, {label: "OK", cls: "primary", value: true}], {wide: true});
  if (!v) return null;
  return {title: title.value.trim() || "Esercizio", ext: lang.value, points: Math.max(0, parseFloat(pts.value.replace(",", ".")) || 1), text: text.value, starter: starter.value, solution: sol.value, hints: hints.value.split("\n").map((x) => x.trim()).filter(Boolean), tests};
}
async function labEditor(path, draft) {
  let c = draft || {title: "", author: SET().gitName || "", exercises: []};
  if (path && !draft) { try { c = await callJ("lab_load", {path, teacher: "1"}); } catch (e) { showMsg(e.message); return; } }
  for (;;) {
    const title = txt("Titolo della raccolta", c.title), author = txt("Docente", c.author), list = el("div", {className: "plist"});
    const draw = () => {
      list.textContent = "";
      if (!c.exercises.length) list.appendChild(el("div", {className: "note", textContent: "Nessun esercizio: aggiungine uno."}));
      c.exercises.forEach((e, i) => list.appendChild(el("div", {}, [el("span", {textContent: (i + 1) + ". " + e.title + " (." + e.ext + ", " + e.points + " pt, " + e.tests.length + " casi)"}),
        el("span", {}, [el("button", {className: "btn sm", textContent: "Modifica", onclick: (ev) => { ev.stopPropagation(); closeModal({edit: i}); }}),
          el("button", {className: "btn sm", textContent: "↑", disabled: !i, onclick: (ev) => { ev.stopPropagation(); [c.exercises[i - 1], c.exercises[i]] = [c.exercises[i], c.exercises[i - 1]]; draw(); }}),
          el("button", {className: "btn sm danger", textContent: "×", title: "Togli l'esercizio (si salva solo con «Salva»)", onclick: (ev) => { ev.stopPropagation(); c.exercises.splice(i, 1); draw(); }})])])));
    };
    draw();
    const v = await dialog(path ? "Modifica raccolta" : "Nuova raccolta di esercizi", [labelOf("Titolo ", title), labelOf("Docente ", author), list,
      el("button", {className: "btn sm", textContent: "+ Esercizio", onclick: () => closeModal({edit: -1})}),
      el("div", {className: "note", textContent: "Le soluzioni restano nel file del docente: agli studenti dai la «Copia per gli studenti», che le toglie. «Prova le soluzioni» salva ed esegue ogni soluzione sui suoi casi di prova."})],
      [{label: "Annulla", value: null}, {label: "Copia per gli studenti", value: "stud"}, {label: "Salva e prova le soluzioni", value: "try"}, {label: "Salva", cls: "primary", value: "save"}], {wide: true});
    c.title = title.value.trim(); c.author = author.value.trim();
    if (v && typeof v === "object") {
      const r = await labEditExercise(v.edit >= 0 ? c.exercises[v.edit] : {});
      if (r) { if (v.edit >= 0) c.exercises[v.edit] = r; else c.exercises.push(r); }
      continue;
    }
    if (!v) return;
    if (!c.exercises.length) { await showMsg("Aggiungi almeno un esercizio."); continue; }
    const bad = c.exercises.findIndex((e) => !e.tests.length);
    if (bad >= 0) { await showMsg("L'esercizio " + (bad + 1) + " («" + c.exercises[bad].title + "») non ha casi di prova: senza, la verifica automatica non può dare un voto."); continue; }
    const data = {title: c.title, author: c.author, exercises: c.exercises.map((e) => ({title: e.title, ext: e.ext, points: e.points, text: e.text, starter: e.starter, hints: e.hints, solution: e.solution, tests: e.tests.map((t) => ({input: t.input, expected: t.expected, mode: t.mode || "esatto", hint: t.hint || ""}))}))};
    const slug = (c.title || "raccolta").replace(/[^\p{L}\p{N}_-]+/gu, "-").replace(/^-+|-+$/g, "").toLowerCase() || "raccolta";
    if (v === "stud") {
      data.exercises.forEach((e) => { e.solution = ""; });
      const nm = (path ? baseName(path).replace(/\.lclab\.json$/, "") : slug) + "-studenti.lclab.json";
      if (!path && !cwd) { showMsg("Scegli prima la cartella di lavoro."); return; }
      const p = await labCreateFile(path ? dirOf(path) : cwd, nm, JSON.stringify(data, null, 2));
      if (p) toast("Copia per gli studenti (senza soluzioni): " + nm);
      continue;
    }
    let target = path;
    if (!target) {
      if (!cwd) { showMsg("Scegli prima la cartella di lavoro."); return; }
      const nm = await askText("Salva raccolta", "Nome del file", slug + ".lclab.json");
      if (!nm) continue;
      target = await labCreateFile(cwd, nm.endsWith(".lclab.json") ? nm : nm + ".lclab.json", JSON.stringify(data, null, 2)); if (!target) continue;
      path = target;
    } else { const r = await api("save", {path: target, content: JSON.stringify(data, null, 2)}); if (!r.ok) { showMsg(r.error); return; } }
    if (v === "try") {
      setMsg("Prova delle soluzioni…");
      const lines = [];
      for (let i = 0; i < data.exercises.length; i++) {
        const e = data.exercises[i];
        if (!e.solution.trim()) { lines.push("– " + (i + 1) + ". " + e.title + ": nessuna soluzione da provare"); continue; }
        try {
          const r = await callJ("lab_check", {collection: target, index: String(i), solution: "1", confirm: "1"});
          lines.push((r.passed === r.total ? "✓ " : "✗ ") + (i + 1) + ". " + e.title + ": " + r.passed + "/" + r.total + " casi" + (r.passed < r.total ? "\n     " + r.cases.filter((x) => !x.ok).map((x) => "caso " + x.n + ": atteso «" + x.expected + "», ottenuto «" + (x.got || x.stderr || "").trim().slice(0, 120) + "»").join("\n     ") : ""));
        } catch (err) { lines.push("✗ " + (i + 1) + ". " + e.title + ": " + err.message); }
      }
      setMsg("Prova delle soluzioni finita.");
      await showText("Prova delle soluzioni", lines.join("\n"), true);
      continue;
    }
    toast("Raccolta salvata: " + baseName(target));
    await labOpen(target);
    return;
  }
}
