"use strict";
/* ===================== Modelli di codice (live templates), formatta al salvataggio,
   cambia il valore di una variabile durante il debug ===================== */

/* ---------- modelli di codice: scrivi l'abbreviazione e premi Tab ----------
   ${1:testo} = punto da compilare (Tab passa al successivo; lo stesso numero ripetuto si copia),
   ${0} = dove resta il cursore alla fine, \t = un rientro, \n = a capo con il rientro della riga. */
const TPL_BUILTIN = {
  py: {
    main: "if __name__ == \"__main__\":\n\t${0:main()}",
    def: "def ${1:nome}(${2}):\n\t${0:pass}",
    cls: "class ${1:Nome}:\n\tdef __init__(self${2}):\n\t\t${0:pass}",
    for: "for ${1:elemento} in ${2:elenco}:\n\t${0:pass}",
    fori: "for ${1:i} in range(${2:n}):\n\t${0:pass}",
    while: "while ${1:condizione}:\n\t${0:pass}",
    try: "try:\n\t${1:pass}\nexcept ${2:Exception} as e:\n\t${0:raise}",
    with: "with open(${1:\"file.txt\"}, encoding=\"utf-8\") as f:\n\t${0:testo = f.read()}",
    pr: "print(${0})",
    test: "def test_${1:nome}():\n\tassert ${0:True}",
  },
  js: {
    fn: "function ${1:nome}(${2}) {\n\t${0}\n}",
    afn: "const ${1:nome} = (${2}) => {\n\t${0}\n};",
    for: "for (let ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++) {\n\t${0}\n}",
    forof: "for (const ${1:elemento} of ${2:elenco}) {\n\t${0}\n}",
    if: "if (${1:condizione}) {\n\t${0}\n}",
    cl: "console.log(${0});",
    try: "try {\n\t${1}\n} catch (${2:e}) {\n\t${0}\n}",
    cls: "class ${1:Nome} {\n\tconstructor(${2}) {\n\t\t${0}\n\t}\n}",
    imp: "import ${2:nome} from \"${1:modulo}\";",
    test: "test(\"${1:descrizione}\", () => {\n\t${0}\n});",
  },
  rs: {
    main: "fn main() {\n\t${0}\n}",
    fn: "fn ${1:nome}(${2}) {\n\t${0}\n}",
    st: "struct ${1:Nome} {\n\t${0}\n}",
    impl: "impl ${1:Tipo} {\n\t${0}\n}",
    for: "for ${1:elemento} in ${2:elenco} {\n\t${0}\n}",
    match: "match ${1:valore} {\n\t${2:_} => ${0},\n}",
    pl: "println!(\"${1:{}}\", ${0});",
    test: "#[test]\nfn ${1:nome}() {\n\t${0}\n}",
  },
  go: {
    main: "func main() {\n\t${0}\n}",
    fn: "func ${1:nome}(${2}) {\n\t${0}\n}",
    iferr: "if err != nil {\n\t${0:return err}\n}",
    for: "for ${1:i} := 0; ${1:i} < ${2:n}; ${1:i}++ {\n\t${0}\n}",
    forr: "for ${1:_}, ${2:v} := range ${3:elenco} {\n\t${0}\n}",
    pl: "fmt.Println(${0})",
    test: "func Test${1:Nome}(t *testing.T) {\n\t${0}\n}",
  },
  c: {
    main: "int main(void) {\n\t${0}\n\treturn 0;\n}",
    for: "for (int ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++) {\n\t${0}\n}",
    if: "if (${1:condizione}) {\n\t${0}\n}",
    pf: "printf(\"${1:%d}\\n\", ${0});",
    inc: "#include <${0:stdio.h}>",
  },
  cpp: {
    main: "int main() {\n\t${0}\n\treturn 0;\n}",
    for: "for (int ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++) {\n\t${0}\n}",
    forr: "for (const auto& ${1:elemento} : ${2:elenco}) {\n\t${0}\n}",
    cout: "std::cout << ${0} << std::endl;",
    cls: "class ${1:Nome} {\npublic:\n\t${0}\n};",
  },
  java: {
    main: "public static void main(String[] args) {\n\t${0}\n}",
    sout: "System.out.println(${0});",
    fori: "for (int ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++) {\n\t${0}\n}",
    for: "for (${1:var} ${2:elemento} : ${3:elenco}) {\n\t${0}\n}",
    cls: "public class ${1:Nome} {\n\t${0}\n}",
    test: "@Test\nvoid ${1:nome}() {\n\t${0}\n}",
  },
  cs: {
    main: "static void Main(string[] args)\n{\n\t${0}\n}",
    cw: "Console.WriteLine(${0});",
    for: "for (int ${1:i} = 0; ${1:i} < ${2:n}; ${1:i}++)\n{\n\t${0}\n}",
    foreach: "foreach (var ${1:elemento} in ${2:elenco})\n{\n\t${0}\n}",
    prop: "public ${1:int} ${2:Nome} { get; set; }",
    cls: "public class ${1:Nome}\n{\n\t${0}\n}",
  },
};
const TPL_LANG = {py: "py", pyw: "py", js: "js", mjs: "js", cjs: "js", jsx: "js", ts: "js", tsx: "js", rs: "rs", go: "go", c: "c", h: "c", cpp: "cpp", cc: "cpp", cxx: "cpp", hpp: "cpp", java: "java", cs: "cs"};
const TPL_LANG_NAMES = {py: "Python", js: "JavaScript / TypeScript", rs: "Rust", go: "Go", c: "C", cpp: "C++", java: "Java", cs: "C#"};
const TPL = {on: false, t: null, stops: [], cur: -1, len: 0};
function tplUser() { const u = SET().liveTemplates; return u && typeof u === "object" ? u : {}; }
/* i modelli del linguaggio: quelli inclusi più quelli dell'utente (che vincono a parità di nome) */
function tplFor(ext) {
  const k = TPL_LANG[ext]; if (!k) return {};
  return Object.assign({}, TPL_BUILTIN[k] || {}, tplUser()[k] || {});
}
/* testo da inserire + punti da compilare (posizioni relative) */
function tplExpand(body, indent, unit) {
  let out = ""; const stops = [];
  for (let i = 0; i < body.length; i++) {
    const c = body[i];
    if (c === "$" && body[i + 1] === "{") {
      const m = /^\$\{(\d+)(?::([^}]*))?\}/.exec(body.slice(i));
      if (m) { const s = out.length; out += m[2] || ""; stops.push({n: +m[1], s, e: out.length}); i += m[0].length - 1; continue; }
    }
    if (c === "\n") { out += "\n" + indent; continue; }
    if (c === "\t") { out += unit; continue; }
    out += c;
  }
  return {text: out, stops};
}
function tplInsert(t, from, to, body) {
  const a = t.ta, ls = a.value.lastIndexOf("\n", from - 1) + 1, indent = /^[ \t]*/.exec(a.value.slice(ls, from))[0];
  const x = tplExpand(body, indent, indentUnit());
  replaceRange(a, from, to, x.text);
  const stops = x.stops.map((s) => ({n: s.n, s: s.s + from, e: s.e + from}));
  const order = [...new Set(stops.filter((s) => s.n > 0).map((s) => s.n))].sort((p, q) => p - q);
  TPL.on = order.length > 0; TPL.t = t; TPL.stops = stops; TPL.order = order; TPL.cur = 0; TPL.len = a.value.length;
  if (TPL.on) tplSelect(); else { const z = stops.find((s) => s.n === 0); const p = z ? z.s : from + x.text.length; a.setSelectionRange(p, z ? z.e : p); }
  onCaret();
}
function tplPrimary(n) { return TPL.stops.find((s) => s.n === n); }
function tplSelect() { const s = tplPrimary(TPL.order[TPL.cur]); if (s) TPL.t.ta.setSelectionRange(s.s, s.e); setMsg("Modello: Tab passa al punto successivo, Esc o un clic fuori termina."); }
/* Tab durante un modello: il testo scritto nel punto attuale si copia nei punti con lo stesso numero, poi si va avanti */
function tplNext() {
  const a = TPL.t.ta, n = TPL.order[TPL.cur], p = tplPrimary(n); if (!p) { TPL.on = false; return false; }
  const delta = a.value.length - TPL.len, s = a.selectionStart;
  if (s < p.s || s > p.e + delta) { TPL.on = false; setMsg(""); return false; }
  TPL.stops.forEach((x) => { if (x !== p && x.s >= p.e) { x.s += delta; x.e += delta; } }); p.e += delta; TPL.len = a.value.length;
  const v = a.value.slice(p.s, p.e);
  TPL.stops.filter((x) => x.n === n && x !== p).sort((x, y) => y.s - x.s).forEach((m) => {
    const d = v.length - (m.e - m.s);
    if (d || a.value.slice(m.s, m.e) !== v) { replaceRange(a, m.s, m.e, v); TPL.stops.forEach((x) => { if (x !== m && x.s >= m.e) { x.s += d; x.e += d; } }); m.e = m.s + v.length; }
  });
  TPL.len = a.value.length; TPL.cur++;
  if (TPL.cur < TPL.order.length) { tplSelect(); return true; }
  const z = TPL.stops.find((x) => x.n === 0); TPL.on = false; setMsg("");
  if (z) a.setSelectionRange(z.s, z.e); else a.setSelectionRange(a.selectionEnd, a.selectionEnd);
  onCaret(); return true;
}
/* chiamata da Tab nell'editor: true se il tasto è stato usato da un modello */
function tplTab(t, onlyExpand) {
  if (!onlyExpand && TPL.on && TPL.t === t && tplNext()) return true;
  if (SET().liveTemplatesOn === false || t.vmap) return false;
  const a = t.ta, s = a.selectionStart; if (s !== a.selectionEnd) return false;
  const m = /(^|[^\w$.])([A-Za-z_]\w*)$/.exec(a.value.slice(Math.max(0, s - 40), s)); if (!m) return false;
  if (/[\w$]/.test(a.value[s] || "")) return false;
  const body = tplFor(t.ext)[m[2]]; if (body == null) return false;
  tplInsert(t, s - m[2].length, s, body); return true;
}
/* comando: scegli un modello dall'elenco */
async function tplPick() {
  const t = curTab(); if (!t || !t.ta || foldGuard()) return;
  const all = tplFor(t.ext), keys = Object.keys(all);
  if (!keys.length) { toast("Non ci sono modelli per i file «" + (t.ext || "testo") + "». Si aggiungono da «Modelli di codice…» (Python, JS/TS, Rust, Go, C, C++, Java, C#)."); return; }
  const it = await quickPick("Inserisci modello (" + TPL_LANG_NAMES[TPL_LANG[t.ext]] + ")", "Abbreviazione", keys.map((k) => ({key: k, k})),
    (x) => [el("span", {textContent: x.k}), el("small", {className: "mono", textContent: all[x.k].replace(/\$\{\d+(?::([^}]*))?\}/g, "$1").replace(/\n/g, " ⏎ ").replace(/\t/g, "").slice(0, 70)})],
    "Più veloce: scrivi l'abbreviazione nell'editor e premi Tab.");
  if (!it) return;
  const a = t.ta; a.focus(); tplInsert(t, a.selectionStart, a.selectionEnd, all[it.k]);
}
/* gestione: i modelli dell'utente si salvano nel profilo delle impostazioni */
async function tplDialog(langKey) {
  const lk = langKey || TPL_LANG[(curTab() || {}).ext] || "py";
  const sel = el("select", {}, Object.keys(TPL_LANG_NAMES).map((k) => el("option", {value: k, textContent: TPL_LANG_NAMES[k]}))); sel.value = lk;
  const list = el("div", {className: "plist", style: "max-height:40vh;overflow:auto"});
  const draw = () => {
    list.textContent = ""; const k = sel.value, user = tplUser()[k] || {}, all = Object.assign({}, TPL_BUILTIN[k], user);
    Object.keys(all).sort().forEach((ab) => {
      const mine = Object.prototype.hasOwnProperty.call(user, ab), builtin = Object.prototype.hasOwnProperty.call(TPL_BUILTIN[k] || {}, ab);
      list.appendChild(el("div", {className: "item"}, [el("span", {className: "mono", textContent: ab}),
        el("small", {className: "mono", textContent: all[ab].replace(/\n/g, " ⏎ ").slice(0, 60) + (mine ? (builtin ? "  · modificato da te" : "  · tuo") : "")}),
        el("button", {className: "btn sm", textContent: "Modifica", onclick: async () => { closeModal && closeModal(null); setTimeout(() => tplEdit(k, ab, all[ab]), 0); }}),
        mine ? el("button", {className: "btn sm danger", textContent: builtin ? "Ripristina" : "Elimina", onclick: () => { const u = JSON.parse(JSON.stringify(tplUser())); delete u[k][ab]; setSetting("liveTemplates", u); draw(); }}) : ""].filter(Boolean)));
    });
  };
  sel.onchange = draw; draw();
  await dialog("Modelli di codice", [el("label", {className: "fld"}, ["Linguaggio", sel]), list,
    el("button", {className: "btn", textContent: "+ Nuovo modello", onclick: () => { const k = sel.value; closeModal && closeModal(null); setTimeout(() => tplEdit(k, "", ""), 0); }}),
    el("div", {className: "note", textContent: "Nell'editor scrivi l'abbreviazione e premi Tab. ${1:testo} è un punto da compilare (Tab passa al successivo, lo stesso numero si ripete da solo), ${0} è dove finisce il cursore, \\t un rientro. I tuoi modelli restano nel profilo delle impostazioni."})],
  [{label: "Chiudi", value: null}], {wide: true});
}
async function tplEdit(k, ab, body) {
  const name = el("input", {type: "text", spellcheck: false, value: ab}), ta = el("textarea", {spellcheck: false, rows: 8, style: "width:100%;font-family:var(--mono)", value: body.replace(/\t/g, "\\t")});
  const v = await dialog((ab ? "Modifica" : "Nuovo") + " modello — " + TPL_LANG_NAMES[k], [el("label", {className: "fld"}, ["Abbreviazione (lettere, cifre e _)", name]), el("label", {className: "fld"}, ["Testo del modello", ta]),
    el("div", {className: "note", textContent: "Esempio: for ${1:i} in range(${2:n}):\\n\\t${0:pass} — scrivi \\t per un rientro; gli a capo sono normali."})],
  [{label: "Annulla", value: null}, {label: "Salva", cls: "primary", value: true}]);
  if (!v) { tplDialog(k); return; }
  const n = name.value.trim(); if (!/^[A-Za-z_]\w*$/.test(n)) { toast("Abbreviazione non valida: lettere, cifre e _ (non può iniziare con una cifra)."); tplEdit(k, ab, body); return; }
  const u = JSON.parse(JSON.stringify(tplUser())); u[k] = u[k] || {};
  if (ab && ab !== n) delete u[k][ab];
  u[k][n] = ta.value.replace(/\\t/g, "\t"); setSetting("liveTemplates", u); toast("Modello «" + n + "» salvato."); tplDialog(k);
}

/* ---------- formatta al salvataggio (formatter reale del linguaggio, come «Formatta documento») ---------- */
async function fmtBeforeSave(t) {
  const S = SET(); if (!S.fmtOnSave || !t || t !== curTab() || !t.ta || t.vmap) return;
  const only = String(S.fmtOnSaveExts || "").toLowerCase().split(/[\s,;.]+/).filter(Boolean);
  if (only.length && !only.includes(String(t.ext || "").toLowerCase())) return;
  const a = t.ta, before = a.value;
  let r; try { r = await callJ("format_doc", {path: t.path, text: before, ext: t.ext}); }
  catch (e) { setMsg("Formattazione al salvataggio saltata: " + e.message); return; }
  if (!r.changed || a.value !== before) return;
  const line = lineOf(before, a.selectionStart) - 1, col = a.selectionStart - (before.lastIndexOf("\n", a.selectionStart - 1) + 1), top = a.scrollTop;
  replaceRange(a, 0, a.value.length, r.text);   // un solo passo di annulla
  const p = offsetOf(a.value, line, col); a.setSelectionRange(p, p); a.scrollTop = top; onCaret();
  setMsg("Formattato con " + r.tool + " prima del salvataggio (Ctrl+Z annulla).");
}

/* ---------- debug: cambia il valore di una variabile mentre il programma è fermo ---------- */
const PDB_LOCALS = "!print('\\n'.join(f'{k} = {v!r:.200}' for k, v in locals().items() if not k.startswith('__') and not callable(v) and type(v).__name__ != 'module'))";
async function dbgSetVar(name0) {
  const on = !!(DBG.id && (DBG.kind === "node" || (procOf(DBG.id) && procOf(DBG.id).running)));
  if (!on || !DBG.line) { toast("Il programma deve essere fermo in un punto (breakpoint o passo passo)."); return; }
  const names = Object.keys(DQ.vmap || {});
  const nm = el("input", {type: "text", spellcheck: false, value: name0 || names[0] || ""}); nm.setAttribute("list", "dbgvarnames");
  const dl = el("datalist", {id: "dbgvarnames"}, names.map((n) => el("option", {value: n})));
  const val = el("input", {type: "text", spellcheck: false, value: name0 && DQ.vmap[name0] != null ? DQ.vmap[name0] : ""});
  const lang = DBG.kind === "node" ? "JavaScript" : dbgGdb() ? "C/C++/Rust (gdb)" : "Python";
  const v = await dialog("Cambia il valore di una variabile", [el("label", {className: "fld"}, ["Variabile", nm, dl]), el("label", {className: "fld"}, ["Nuovo valore (espressione " + lang + ")", val]),
    el("div", {className: "note", textContent: "Il valore cambia nel programma vero, nel punto in cui è fermo. " + (DBG.kind === "node" ? "Limite di Node.js (V8): il nuovo valore viene usato di sicuro per le variabili globali, del modulo e per quelle usate anche da funzioni interne; per una semplice variabile locale V8 può mostrare il nuovo valore ma continuare a usare quello vecchio." : dbgGdb() ? "gdb accetta solo valori compatibili con il tipo della variabile." : "Vale per le variabili locali e globali del punto in cui il programma è fermo.")})],
  [{label: "Annulla", value: null}, {label: "Cambia", cls: "primary", value: true}]);
  if (!v) return;
  const n = nm.value.trim(), x = val.value.trim();
  if (!n || !x) { toast("Servono il nome e il nuovo valore."); return; }
  if (!/^[A-Za-z_$][\w$]*(?:(?:\.|->)[A-Za-z_$][\w$]*|\[[^\]]+\])*$/.test(n)) { toast("Nome non valido: usa una variabile (anche campo o elemento, es. punto.x o lista[0])."); return; }
  DQ.log.push("» " + n + " = " + x);
  if (DBG.kind === "node") {
    const r = /^[A-Za-z_$][\w$]*$/.test(n) ? await api("ndbg_setvar", {id: String(DBG.id), name: n, value: x, frame: String(DQ.frame || 0)})
      : await api("ndbg_eval", {id: String(DBG.id), expr: n + " = (" + x + ")", frame: String(DQ.frame || 0)});
    DQ.log.push(r.ok ? r.text + "  (Node.js: per una semplice variabile locale V8 può continuare a usare il valore vecchio)" : "⚠ " + r.error);
    if (r.ok) await ndbgFrame(DQ.frame || 0);
    renderRight(); return;
  }
  const p = procOf(DBG.id), pr = dbgGdb() ? "(gdb) " : "(pdb) ", cmd = dbgGdb() ? "set var " + n + " = " + x : "!" + n + " = " + x;
  p.chunks.push([3, pr + cmd + "\n"]); appendLocal(pr + cmd + "\n");
  dbgSend(cmd, (seg) => {
    if (seg.trim() && !/^\s*$/.test(seg)) DQ.log.push(seg.trim());
    if (dbgGdb()) dbgSend("info locals", (l) => { dbgSend("info args", (a2) => { DQ.vars = (a2.trim() && !/No arguments/.test(a2) ? a2.trim() + "\n" : "") + (/No locals/.test(l) ? "" : l.trim()); DQ.vmap = dbgVarMap(DQ.vars); watchEval(); renderRight(); schedulePaint(); }); });
    else dbgSend(PDB_LOCALS, (s2) => { DQ.vars = s2.trim() || "(nessuna variabile)"; DQ.vmap = dbgVarMap(DQ.vars); watchEval(); renderRight(); schedulePaint(); });
  });
}
