"use strict";
const APP_TITLE = document.title || "LoneCode";   // «LoneCode v.X.Y.Z», fissato dal server
/* ===================== LoneCode: nucleo, finestre, impostazioni, editor ===================== */
const T = new URLSearchParams(location.search).get("t") || "";
const $ = (id) => document.getElementById(id);
let cwd = "", tabs = [], cur = -1, alive = true;

async function api(name, params) {
  const r = await fetch("/api/" + name, {
    method: "POST",
    headers: {"X-LC-Token": T, "Content-Type": "application/x-www-form-urlencoded"},
    body: new URLSearchParams(params || {})
  });
  return r.json();
}
function setMsg(t) { if (t) $("msg").textContent = t; }
/* esito di un'operazione: errore vero (prima riga) oppure conferma neutra */
// Il programma risponde «CONFERMA:…» quando un'operazione riguarda una cartella enorme
// (es. la cartella personale): si chiede all'utente e, se accetta, si riprova con confirm_big=1.
async function askBig(msg) {
  return confirmBox("Cartella molto grande", String(msg).replace(/^CONFERMA:/, ""), "Continua comunque");
}
const isBig = (m) => /^CONFERMA:/.test(String(m || ""));
function doneMsg(r, okText) { setMsg(r.ok ? (okText || "Operazione completata.") : String(r.error || "").split("\n")[0]); }
/* saluto: nome letto in locale dal sistema (account.rs), senza duplicare il rilevamento */
async function greet() {
  let n = ""; try { const a = await callJ("account"); n = String(a.display || a.login || "").trim(); } catch (e) { /* senza nome resta «Ciao» */ }
  setMsg(n ? "Ciao " + n : "Ciao");
}
/* chiama un'azione e restituisce il testo; in caso di errore lancia */
async function call(name, params) {
  const r = await api(name, params);
  if (!r.ok) setMsg(String(r.error || "").split("\n")[0]);   // errore vero; nessuna conferma generica per le semplici letture
  if (!r.ok) throw new Error(r.error);
  return r.text;
}
async function callJ(name, params) { const t = await call(name, params); return t ? JSON.parse(t) : null; }

const sepOf = (p) => (p.indexOf("\\") >= 0 ? "\\" : "/");
const join = (d, n) => d + (d.endsWith("\\") || d.endsWith("/") ? "" : sepOf(d)) + n;
const baseName = (p) => p.split(/[\\/]/).pop();
const dirOf = (p) => { const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\")); return i > 0 ? p.slice(0, i) : (i === 0 ? p.slice(0, 1) : ""); };
const escH = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
function extOf(p) { const b = baseName(p || ""); const k = b.lastIndexOf("."); return k > 0 ? b.slice(k + 1).toLowerCase() : ""; }
function el(tag, props, kids) {
  const e = document.createElement(tag); Object.assign(e, props || {});
  (kids || []).forEach((k) => e.appendChild(typeof k === "string" ? document.createTextNode(k) : k));
  return e;
}
const unesc = (t) => t.replace(/\\(n|\\)/g, (m, c) => (c === "n" ? "\n" : "\\"));
function chk(label) { const i = el("input", {type: "checkbox"}); return [i, el("label", {className: "chk"}, [i, label])]; }
function fmtTime(ms) {
  const d = new Date(ms), p = (n) => String(n).padStart(2, "0");
  return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate()) + " " + p(d.getHours()) + ":" + p(d.getMinutes()) + ":" + p(d.getSeconds());
}
const fmtSize = (n) => (n < 1024 ? n + " B" : n < 1048576 ? (n / 1024).toFixed(1) + " KB" : (n / 1048576).toFixed(1) + " MB");

/* ---------- avvisi discreti ---------- */
let toastTimer = 0;
function toast(msg, label, fn, ms) {
  const t = $("toast"); t.textContent = ""; t.hidden = false;
  t.appendChild(el("span", {textContent: msg}));
  if (label) t.appendChild(el("button", {className: "btn sm", textContent: label, onclick: () => { t.hidden = true; fn(); }}));
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { t.hidden = true; }, ms || 6000);
}

/* ---------- finestre di dialogo (niente confirm/prompt del browser) ---------- */
let closeModal = null;
function dialog(title, content, buttons, opts) {
  opts = opts || {};
  if (closeModal) closeModal(null);
  return new Promise((res) => {
    const m = $("modal"); m.textContent = ""; m.hidden = false;
    const prev = document.activeElement;
    const box = el("div", {className: "mbox" + (opts.wide ? " wide" : "")});
    box.setAttribute("role", "dialog"); box.setAttribute("aria-modal", "true"); box.setAttribute("aria-label", title);
    box.appendChild(el("h3", {textContent: title}));
    box.appendChild(el("div", {className: "mbody"}, [].concat(content || [])));
    const foot = el("div", {className: "mfoot"}); box.appendChild(foot); m.appendChild(box);
    let done = false;
    const close = (v) => {
      if (done) return; done = true; closeModal = null; m.hidden = true; m.textContent = "";
      document.removeEventListener("keydown", onkey, true);
      if (prev && prev.focus && document.contains(prev)) prev.focus();
      res(v);
    };
    closeModal = close;
    let primary = null;
    (buttons || []).forEach((b) => {
      const btn = el("button", {className: "btn" + (b.cls ? " " + b.cls : ""), textContent: b.label, onclick: async () => {
        if (b.check && !(await b.check())) return;
        close(b.value);
      }});
      if (b.cls && /primary|danger/.test(b.cls)) primary = btn;
      foot.appendChild(btn);
    });
    function onkey(e) {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(null); }
      else if (e.key === "Enter" && !e.shiftKey && primary && e.target.tagName !== "TEXTAREA" && e.target.tagName !== "BUTTON" && e.target.tagName !== "SELECT") { e.preventDefault(); primary.click(); }
    }
    document.addEventListener("keydown", onkey, true);
    m.onmousedown = (e) => { if (e.target === m) close(null); };
    const first = box.querySelector("input[type=text],textarea,select") || foot.querySelector("button:last-child");
    if (first) { first.focus(); if (first.select && first.tagName === "INPUT") first.select(); }
  });
}
async function askText(title, label, def, hint) {
  const i = el("input", {type: "text", spellcheck: false, value: def || ""});
  const kids = [el("label", {className: "fld"}, [label, i])];
  if (hint) kids.push(el("div", {className: "note", textContent: hint}));
  const v = await dialog(title, kids, [{label: "Annulla", value: null}, {label: "OK", cls: "primary", value: true}]);
  return v ? i.value : null;
}
async function confirmBox(title, msg, okLabel, danger) {
  const kids = String(msg).split("\n\n").map((p) => el("p", {textContent: p}));
  return !!(await dialog(title, kids, [{label: "Annulla", value: false}, {label: okLabel || "OK", cls: danger ? "danger" : "primary", value: true}]));
}
function showText(title, text, wide) {
  return dialog(title, [el("pre", {textContent: text})], [{label: "Chiudi", cls: "primary", value: true}], {wide: wide !== false});
}
function diffNode(text) {
  const pre = el("pre", {className: "diff"});
  text.split("\n").forEach((l, i, all) => {
    const s = el("span", {textContent: l});
    if (/^\+(?!\+\+)/.test(l) || /^\+ /.test(l)) s.className = "add"; else if (/^-(?!--)/.test(l) || /^- /.test(l)) s.className = "del";
    pre.appendChild(s); if (i < all.length - 1) pre.appendChild(document.createTextNode("\n"));
  });
  return pre;
}

/* ---------- impostazioni e profili (salvati sul disco, per profilo) ---------- */
const DEF = {breadcrumbs: true, fmtOnSave: false, fmtOnSaveExts: "", liveTemplatesOn: true, fontSize: 13.5, tab: 4, autoIndent: true, autoClose: true, suggest: true, occ: true, bracket: true, lineNums: true, runSecs: 0, gitName: "", gitEmail: "", lastLang: "Python", reopenLast: true, restoreTabs: true, defaultDir: "", showWs: false, autoSave: "off", autoSaveSecs: 30, minimap: true};
let PROF = {active: "Predefinito", list: {"Predefinito": {settings: {}, keys: {}}}};
const SET = () => Object.assign({}, DEF, PROF.list[PROF.active].settings);
const USERKEYS = () => PROF.list[PROF.active].keys || {};
let profTimer = 0;
function saveProfiles() { clearTimeout(profTimer); profTimer = setTimeout(() => { api("cfg_set", {name: "profiles", data: JSON.stringify(PROF)}).catch(() => {}); }, 250); }
function setSetting(k, v) { PROF.list[PROF.active].settings[k] = v; saveProfiles(); applySettings(); }
async function loadProfiles() {
  try {
    const p = await callJ("cfg_get", {name: "profiles"});
    if (p && p.list && p.list[p.active]) PROF = p;
  } catch (e) { /* si parte con le impostazioni predefinite */ }
  applySettings();
}
function applySettings() {
  const s = SET();
  if (typeof crumbsSchedule === "function") crumbsSchedule();
  document.documentElement.style.setProperty("--fs", s.fontSize + "px");
  let st = $("dyn"); if (!st) { st = el("style", {id: "dyn"}); document.head.appendChild(st); }
  st.textContent = "#code pre,#code textarea,#splittext,#splitta{tab-size:" + s.tab + "}";
  if (typeof applyTheme === "function") applyTheme(); measure(); refreshView(); if (typeof buildKeymap === "function") buildKeymap();
  if (typeof applyMode === "function") applyMode();
}

/* ---------- misure dell'editor ---------- */
const E = {lh: 20.9, cw: 8.1, padT: 12, padL: 16};
function measure() {
  const code = $("code"); if (!code) return;
  const p = el("span", {textContent: "M".repeat(100), style: "position:absolute;visibility:hidden;white-space:pre;font:var(--fs) Consolas,'Cascadia Mono',monospace;left:0;top:0"});
  code.appendChild(p); E.cw = p.getBoundingClientRect().width / 100 || 8.1; p.remove();
  E.lh = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--fs")) * 1.55 || 20.9;
}

/* ---------- colori del codice ---------- */
const KW_C = "if else for while do switch case default break continue return function fn func let const var mut pub struct enum impl trait use mod match loop in of as import export from class new this super extends implements interface public private protected static final void int long short float double char bool boolean byte string str true false null undefined nil async await try catch finally throw throws typeof instanceof package namespace using unsafe dyn ref move crate self Self where type delete yield defer go chan select range fallthrough goto readonly abstract override virtual operator template typename auto register volatile extern sizeof union signed unsigned val when is object companion data sealed fun lateinit suspend with get set required late".split(" ");
const KW_PY = "def class if elif else for while return import from as pass break continue try except finally raise with lambda yield global nonlocal in is not and or None True False async await del assert end do begin then module unless until rescue ensure puts defp defmodule fn nil true false function local using struct mutable".split(" ");
const KW_SH = "if then else elif fi for while do done case esac in function return exit echo export local set unset source alias cd".split(" ");
const KW_LUA = "and break do else elseif end false for function goto if in local nil not or repeat return then true until while select from where insert update delete create table join on group by order into values null".split(" ");
const LANGS = (() => {
  const m = {};
  const add = (exts, cfg) => exts.split(" ").forEach((e) => { m[e] = cfg; });
  const cl = {kw: new Set(KW_C), line: ["//"], block: ["/*", "*/"], q: "\"'`"};
  add("js mjs cjs jsx ts tsx java c h cpp cc cxx hpp cs go rs swift kt kts dart php zig scala groovy d odin proto less scss", cl);
  add("py rb exs ex jl pl r toml yaml yml ini conf cfg properties nix tf hcl cr nim raku mojo", {kw: new Set(KW_PY), line: ["#"], block: null, q: "\"'"});
  add("sh bash zsh fish ps1 psm1 awk tcl", {kw: new Set(KW_SH), line: ["#"], block: null, q: "\"'"});
  add("lua hs sql plsql adb ads vhd cypher", {kw: new Set(KW_LUA), line: ["--"], block: null, q: "\"'"});
  add("json jsonc", {kw: new Set(["true", "false", "null"]), line: [], block: null, q: "\""});
  add("css", {kw: new Set(), line: [], block: ["/*", "*/"], q: "\"'"});
  add("html htm xml svg vue svelte xsd xsl", {kw: new Set(), line: [], block: ["<!--", "-->"], q: "\"'"});
  add("ml fs fsx mli", {kw: new Set(KW_C), line: [], block: ["(*", "*)"], q: "\""});
  add("lisp scm clj cljs rkt asm s", {kw: new Set(), line: [";"], block: null, q: "\""});
  add("f90 f95 f03", {kw: new Set(KW_LUA), line: ["!"], block: null, q: "\"'"});
  add("tex sty", {kw: new Set(), line: ["%"], block: null, q: ""});
  add("bat cmd", {kw: new Set("if else for do goto call echo set exit not exist errorlevel rem".split(" ")), line: ["REM ", "::"], block: null, q: "\""});
  // altri linguaggi del Catalogo (estensioni secondarie e famiglie mancanti)
  add("pyw pm p6 coffee", {kw: new Set(KW_PY.concat(KW_C)), line: ["#"], block: null, q: "\"'"});
  add("sc gvy mts cts hh hxx m mm prisma sas", cl);
  add("ss lsp cl", {kw: new Set(), line: [";"], block: null, q: "\""});
  add("erl hrl", {kw: new Set("after and andalso band begin bnot bor bsl bsr bxor case catch cond div end fun if let not of or orelse receive rem try when xor true false module export import record define".split(" ")), line: ["%"], block: null, q: "\""});
  const ci = (w) => new Set(w.split(" ").map((x) => x.toLowerCase()));
  add("vb vbs", {kw: ci("Dim As If Then Else ElseIf End Sub Function Module Class For Next Each In To Step While Wend Do Loop Until Return True False Nothing And Or Not AndAlso OrElse New Public Private Protected Friend Shared Imports Namespace Select Case Const ByVal ByRef Call Set Exit Try Catch Finally Throw Integer String Boolean Double Long Object Property Get Let Me MyBase Of Is IsNot Mod With Option Explicit Strict On Off Console WriteLine"), ci: true, line: ["'", "REM "], block: null, q: "\""});
  add("pas pp", {kw: ci("program unit uses interface implementation begin end var const type procedure function if then else while do for to downto repeat until case of record array set string integer real boolean char and or not div mod nil true false writeln readln write read with in class object constructor destructor inherited private public property try except finally raise exit break continue"), ci: true, line: ["//"], block: ["{", "}"], q: "'"});
  add("cob cbl", {kw: ci("IDENTIFICATION DIVISION PROGRAM-ID ENVIRONMENT DATA WORKING-STORAGE LOCAL-STORAGE LINKAGE PROCEDURE SECTION DISPLAY ACCEPT MOVE TO PERFORM UNTIL VARYING FROM BY IF ELSE END-IF END-PERFORM STOP RUN COMPUTE ADD SUBTRACT MULTIPLY DIVIDE GIVING PIC PICTURE VALUE OCCURS TIMES CALL USING GOBACK EVALUATE WHEN OTHER END-EVALUATE NOT AND OR THEN"), ci: true, line: ["*>"], block: null, q: "\"'"});
  add("for f", {kw: ci(KW_LUA.join(" ") + " program subroutine call integer real character logical implicit none print write read stop contains module use"), ci: true, line: ["!"], block: null, q: "\"'"});
  add("pks pkb rq sparql cql", {kw: ci("select from where insert update delete create table join on group by order into values null and or not as distinct limit offset prefix optional filter match return merge with begin end declare procedure function package body is loop if then else"), ci: true, line: ["--", "#"], block: ["/*", "*/"], q: "\"'"});
  add("wat wast", {kw: new Set("module func param result local global memory table export import call if else end loop block br br_if return i32 i64 f32 f64 get set".split(" ")), line: [";;"], block: ["(;", ";)"], q: "\""});
  add("graphql gql", {kw: new Set("query mutation subscription fragment on type input enum interface schema scalar union extend directive implements true false null".split(" ")), line: ["#"], block: null, q: "\""});
  add("vhdl", {kw: new Set(KW_LUA), line: ["--"], block: null, q: "\""});
  add("smali", {kw: new Set(".class .super .method .end .field .line .locals .param invoke-virtual invoke-static return-void const-string move-result".split(" ")), line: ["#"], block: null, q: "\""});
  add("ahk", {kw: ci("if else return loop while for in break continue global local static class extends new true false msgbox send sleep run winactivate"), ci: true, line: [";"], block: ["/*", "*/"], q: "\""});
  add("wl wls", {kw: new Set("Module Block With If Which Switch Table Do For While Return Print True False Null Function".split(" ")), line: [], block: ["(*", "*)"], q: "\""});
  add("do ado", {kw: new Set("use generate gen replace drop keep if in summarize sum regress tabulate list display foreach forvalues program end".split(" ")), line: ["//"], block: ["/*", "*/"], q: "\""});
  add("ipynb", {kw: new Set(["true", "false", "null"]), line: [], block: null, q: "\""});
  add("md markdown", {kw: new Set(), line: ["#"], block: ["```", "```"], q: "`"});
  add("dockerfile", {kw: new Set("FROM RUN CMD COPY ADD ENV ARG WORKDIR EXPOSE ENTRYPOINT USER VOLUME LABEL HEALTHCHECK SHELL STOPSIGNAL ONBUILD AS".split(" ")), line: ["#"], block: null, q: "\"'"});
  m.xslt = m.xml; m.sass = m.scss;
  return m;
})();
function highlight(text, ext) {
  const L = LANGS[ext];
  if (!L || text.length > 200000) return escH(text);
  let out = "", i = 0; const n = text.length;
  const span = (c, t) => (out += '<span class="' + c + '">' + escH(t) + "</span>");
  while (i < n) {
    const ch = text[i];
    let hit = false;
    for (const lc of L.line) if (text.startsWith(lc, i)) { let j = text.indexOf("\n", i); if (j < 0) j = n; span("c", text.slice(i, j)); i = j; hit = true; break; }
    if (hit) continue;
    if (L.block && text.startsWith(L.block[0], i)) { let j = text.indexOf(L.block[1], i + L.block[0].length); j = j < 0 ? n : j + L.block[1].length; span("c", text.slice(i, j)); i = j; continue; }
    if (L.q.indexOf(ch) >= 0) {
      let j = i + 1;
      while (j < n && text[j] !== ch && (text[j] !== "\n" || ch === "`")) { if (text[j] === "\\") j++; j++; }
      if (j < n && text[j] === ch) j++;
      span("s", text.slice(i, Math.min(j, n))); i = Math.min(j, n); continue;
    }
    if (/[0-9]/.test(ch) && (i === 0 || !/[A-Za-z_0-9]/.test(text[i - 1]))) { let j = i + 1; while (j < n && /[0-9A-Za-z_.]/.test(text[j])) j++; span("n", text.slice(i, j)); i = j; continue; }
    if (/[A-Za-z_]/.test(ch)) {
      let j = i + 1; while (j < n && /[A-Za-z_0-9]/.test(text[j])) j++;
      const w = text.slice(i, j);
      if (L.kw.has(w) || (L.ci && L.kw.has(w.toLowerCase()))) span("k", w); else if (text[j] === "(") span("f", w); else if (/^[A-Z][a-z]/.test(w)) span("t", w); else out += escH(w);
      i = j; continue;
    }
    out += escH(ch); i++;
  }
  return out;
}

/* ---------- catalogo (estensione -> linguaggio), caricato all'avvio ---------- */
let CAT = {cats: [], langs: [], byExt: {}};
async function loadCatalog() {
  try {
    CAT = await callJ("cat_list");
    CAT.byExt = {};
    CAT.langs.forEach((l) => { CAT.byExt[l.ext] = l; l.more.forEach((m) => { if (!CAT.byExt[m]) CAT.byExt[m] = l; }); });
  } catch (e) { /* senza catalogo si usa solo l'estensione */ }
}
const langName = (ext) => (CAT.byExt[ext] ? CAT.byExt[ext].name : (typeof LG !== "undefined" && LG.ext[ext] ? LG.ext[ext].n : ""));

/* ---------- file e schede ---------- */
const isDirty = (t) => t.text !== t.saved || t.metaDirty;
const curTab = () => (cur >= 0 ? tabs[cur] : null);
const edTa = () => (cur >= 0 ? tabs[cur].ta : null);
let recent = {files: [], dirs: []};
async function loadRecent() { try { const r = await callJ("cfg_get", {name: "recent"}); if (r && r.files) recent = {files: r.files || [], dirs: r.dirs || []}; } catch (e) { /* niente */ } }
function pushRecent(kind, v) {
  const l = recent[kind]; const i = l.indexOf(v); if (i >= 0) l.splice(i, 1); l.unshift(v); if (l.length > 12) l.length = 12;
  api("cfg_set", {name: "recent", data: JSON.stringify(recent)}).catch(() => {});
}
let wsTimer = 0;
function wsSave() {
  clearTimeout(wsTimer);
  wsTimer = setTimeout(() => {
    api("cfg_set", {name: "workspace", data: JSON.stringify({cwd, folders: (typeof WS !== "undefined" ? WS.folders : []), files: tabs.map((t) => t.path), cur: cur >= 0 ? tabs[cur].path : ""})}).catch(() => {});
  }, 800);
}

function newTab(path, o) {
  const t = Object.assign({path, text: "", saved: "", enc: "UTF-8", eol: "LF", mtime: 0, mixed: false, metaDirty: false, missing: false, bps: new Set(), bpc: {}, words: new Set(), sy: 0, sx: 0, ss: 0, se: 0, asked: 0, draft: ""}, o || {});
  t.ext = extOf(path);
  t.ta = makeTa(t);
  return t;
}
/* stesso file? Su Windows maiuscole/minuscole e barre non contano (C:\\a\\B.py = c:/a/b.py) */
function samePath(a, b) {
  if (a === b) return true;
  if (typeof IS_WIN === "undefined" || !IS_WIN) return false;
  const n = (p) => String(p).replace(/^\\\\\?\\/, "").replace(/\//g, "\\").toLowerCase();
  return n(a) === n(b);
}
async function openFile(path, line, opts) {
  opts = opts || {};
  const have = tabs.findIndex((t) => samePath(t.path, path));
  if (have >= 0) { activate(have); if (line) goLine(line); return tabs[have]; }
  let o;
  try { o = await callJ("open", {path}); } catch (e) { if (opts.quiet) { opts.error = e.message; return null; } showMsg(e.message); return null; }
  const t0 = 0;
  const t = newTab(path, {text: o.text, saved: o.text, enc: o.enc, eol: o.eol, mtime: o.mtime, mixed: o.mixed});
  if (opts.draft != null) { t.text = opts.draft; t.ta.value = opts.draft; }
  projectBpsRestore(t); tabs.push(t); $("code").insertBefore(t.ta, $("ac"));
  pushRecent("files", path);
  activate(tabs.length - 1); if (line) goLine(line);
  if (o.mixed) toast("Il file ha fine riga miste (LF e CRLF): al salvataggio verranno uniformate a " + o.eol + ".");
  if (o.enc === "Latin-1") toast("Il file non è UTF-8: l'ho letto come Latin-1 e lo salvo allo stesso modo.");
  return t;
}
function showMsg(msg) { setMsg(msg.split("\n")[0]); return dialog("Messaggio", [el("pre", {textContent: msg})], [{label: "OK", cls: "primary", value: true}], {wide: true}); }

function activate(i) {
  const old = curTab();
  if (old) { old.sy = old.ta.scrollTop; old.sx = old.ta.scrollLeft; old.ss = old.ta.selectionStart; old.se = old.ta.selectionEnd; }
  cur = i; renderTabs(); showTab(); wsSave();
  if (typeof smartEdited === "function") smartEdited(tabs[i]);
  if (typeof sensitiveNotice === "function") sensitiveNotice(tabs[i]);
}
function showTab() {
  tabs.forEach((t, i) => t.ta.classList.toggle("on", i === cur));
  const t = curTab();
  $("welcome").hidden = !!t;
  if (t) {
    t.ta.scrollTop = t.sy; t.ta.scrollLeft = t.sx;
    try { t.ta.setSelectionRange(t.ss, t.se); } catch (e) { /* niente */ }
    t.ta.focus({preventScroll: true});
  }
  acClose(); colExit(); refreshView(); status(); splitFill(); splitRefresh();
  document.title = (t ? (isDirty(t) ? "● " : "") + baseName(t.path) + " — " : "") + APP_TITLE;
  if (typeof onTabShown === "function") onTabShown();
}
function refreshView() { $("gut").hidden = !(SET().lineNums && cur >= 0); gutN = -1; schedulePaint(); }
function renderTabs() {
  const bar = $("tabs"); bar.textContent = "";
  tabs.forEach((t, i) => {
    const d = el("div", {className: "tab" + (i === cur ? " on" : ""), title: t.path});
    d.appendChild(el("span", {textContent: (t.missing ? "⚠ " : "") + baseName(t.path)}));
    if (isDirty(t)) d.appendChild(el("span", {className: "dot", textContent: "●", title: "Modifiche non salvate"}));
    const x = el("span", {className: "x", textContent: "×", title: "Chiudi (Ctrl+W)"});
    x.onclick = (e) => { e.stopPropagation(); closeTab(i); };
    d.appendChild(x); d.onclick = () => activate(i);
    d.onauxclick = (e) => { if (e.button === 1) closeTab(i); };
    d.oncontextmenu = (e) => { e.preventDefault(); tabMenu(i, e); };
    if (typeof tabDragInstall === "function") tabDragInstall(d, i);
    bar.appendChild(d);
  });
  const t = curTab();
  document.title = (t ? (isDirty(t) ? "● " : "") + baseName(t.path) + " — " : "") + APP_TITLE;
  renderSide();
}
async function closeTab(i) {
  const t = tabs[i];
  if (isDirty(t)) {
    const v = await dialog("Modifiche non salvate", [el("p", {textContent: "«" + baseName(t.path) + "» ha modifiche non salvate."})],
      [{label: "Annulla", value: null}, {label: "Non salvare", cls: "danger", value: "no"}, {label: "Salva", cls: "primary", value: "yes"}]);
    if (!v) return;
    if (v === "yes" && !(await saveTab(t))) return;
    if (v === "no") api("draft_clear", {path: t.path}).catch(() => {});
  }
  CLOSED.push(t.path); if (CLOSED.length > 15) CLOSED.shift(); t.ta.remove(); tabs.splice(i, 1);
  if (!tabs.length) cur = -1; else if (cur > i || cur >= tabs.length) cur = Math.max(0, Math.min(cur - (cur >= i ? 1 : 0), tabs.length - 1));
  renderTabs(); showTab(); wsSave();
}

/* ---------- salvataggio ---------- */
async function saveTab(t, force) {
  if (typeof fmtBeforeSave === "function") await fmtBeforeSave(t);
  const params = {path: t.path, content: t.text, enc: t.enc, eol: t.eol};
  if (t.mtime && !force) params.mtime = String(t.mtime);
  if (force) params.force = "1";
  const r = await api("save", params);
  doneMsg(r);
  if (r.ok) {
    const j = JSON.parse(r.text);
    t.saved = t.text; t.metaDirty = false; t.mtime = j.mtime; t.missing = false; t.asked = j.mtime;
    renderTabs(); status();
    setMsg("Salvato " + baseName(t.path) + ".");
    if (typeof onSaved === "function") onSaved(t);
    return true;
  }
  if (r.error.startsWith("CAMBIATO:")) {
    const v = await dialog("Il file è cambiato sul disco", [
      el("p", {textContent: "«" + baseName(t.path) + "» è stato modificato da un altro programma dopo che l'hai aperto. Non l'ho sovrascritto."}),
      el("p", {textContent: "Se sovrascrivi, la versione che c'è ora sul disco resta nella cronologia locale (pannello Cronologia)."})
    ], [{label: "Annulla", value: null}, {label: "Confronta", value: "diff"}, {label: "Sovrascrivi", cls: "danger", value: "force"}]);
    if (v === "force") return saveTab(t, true);
    if (v === "diff") { await diffWithDisk(t); return false; }
    return false;
  }
  await showMsg(r.error);
  return false;
}
async function diffWithDisk(t) {
  try {
    const o = await callJ("open", {path: t.path});
    const d = await call("diff_text", {a: o.text, b: t.text});
    await dialog("Disco ↔ editor: " + baseName(t.path), [el("p", {className: "note", textContent: "«−» = riga sul disco, «+» = riga nel tuo editor."}), diffNode(d)], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
  } catch (e) { showMsg(e.message); }
}
async function save() { const t = curTab(); if (!t) { toast("Nessun file aperto."); return false; } return saveTab(t); }
async function saveAll() {
  let n = 0;
  for (const t of tabs) if (isDirty(t)) { if (!(await saveTab(t))) return; n++; }
  toast(n ? "Salvati " + n + " file." : "Niente da salvare.");
}
async function saveAs() {
  const t = curTab(); if (!t) return;
  const encs = ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE", "Latin-1"], eols = ["LF", "CRLF", "CR"];
  const name = el("input", {type: "text", spellcheck: false, value: t.path});
  const enc = el("select", {}, encs.map((e) => el("option", {value: e, textContent: e}))); enc.value = t.enc;
  const eol = el("select", {}, eols.map((e) => el("option", {value: e, textContent: e}))); eol.value = t.eol;
  const v = await dialog("Salva con nome", [
    el("label", {className: "fld"}, ["Percorso completo del nuovo file (o solo il nome: va nella cartella aperta)", name]),
    el("label", {className: "fld"}, ["Codifica", enc]), el("label", {className: "fld"}, ["Fine riga", eol])
  ], [{label: "Annulla", value: null}, {label: "Salva", cls: "primary", value: true}], {wide: true});
  if (!v) return;
  let p = name.value.trim(); if (!p) return;
  if (!/^([A-Za-z]:)?[\\/]/.test(p)) p = join(cwd || dirOf(t.path), p);
  const other = tabs.find((x) => x !== t && x.path === p);
  if (other) { showMsg("«" + baseName(p) + "» è già aperto in un'altra scheda: chiudila prima."); return; }
  if (p !== t.path) {
    const st = await callJ("stat_many", {paths: p});
    if (st[0] && !(await confirmBox("Il file esiste già", "«" + baseName(p) + "» esiste già: salvando lo sovrascrivi (la versione attuale resta nella cronologia locale).", "Sovrascrivi", true))) return;
  }
  const params = {path: p, content: t.text, enc: enc.value, eol: eol.value, force: "1"};
  const r = await api("save", params);
  if (!r.ok) { showMsg(r.error); return; }
  const j = JSON.parse(r.text);
  const old = t.path; t.path = p; t.ext = extOf(p); t.saved = t.text; t.enc = enc.value; t.eol = eol.value; t.metaDirty = false; t.mtime = j.mtime;
  api("draft_clear", {path: old}).catch(() => {});
  pushRecent("files", p); renderTabs(); status(); schedulePaint(); wsSave();
  setMsg("Salvato come " + baseName(p) + ".");
}

/* ---------- pannello laterale sinistro (senza albero di file) ---------- */
function renderSide() {
  const s = $("sinfo"); if (!s) return; s.textContent = "";
  s.appendChild(el("h4", {textContent: "Cartella di lavoro"}));
  s.appendChild(el("div", {textContent: cwd || "(nessuna)", title: cwd, style: "color:var(--text);word-break:break-all"}));
  if (typeof WS !== "undefined" && WS.folders.length) { s.appendChild(el("h4", {textContent: "Workspace (altre cartelle)"})); WS.folders.forEach((d) => s.appendChild(el("div", {className: "rec", textContent: d, title: d + " (clic: apri come cartella di lavoro)", onclick: () => setCwd(d)}))); }
  s.appendChild(el("h4", {textContent: "File aperti"}));
  if (!tabs.length) s.appendChild(el("div", {textContent: "Nessun file aperto."}));
  tabs.forEach((t, i) => s.appendChild(el("div", {className: "rec", textContent: (isDirty(t) ? "● " : "") + baseName(t.path), title: t.path, onclick: () => activate(i)})));
  const rf = recent.files.filter((f) => !tabs.some((t) => t.path === f)).slice(0, 6);
  if (rf.length) { s.appendChild(el("h4", {textContent: "File recenti"})); rf.forEach((f) => s.appendChild(el("div", {className: "rec", textContent: baseName(f), title: f, onclick: () => openFile(f)}))); }
  const rd = recent.dirs.filter((d) => d !== cwd).slice(0, 5);
  if (rd.length) { s.appendChild(el("h4", {textContent: "Cartelle recenti"})); rd.forEach((d) => s.appendChild(el("div", {className: "rec", textContent: d, title: d, onclick: () => setCwd(d)}))); }
}
async function setCwd(dir) {
  /* nella casella «cartella» c'è il percorso di un FILE: lo apro, e uso la sua cartella */
  try { const st = await callJ("stat_many", {paths: dir}); if (Array.isArray(st) && st[0]) { const parent = dirOf(dir); const t = await openFile(dir); if (t && parent) { await setCwd(parent); } return !!t; } } catch (e) { /* si prosegue come cartella */ }
  try {
    const t = await call("ls", {dir});
    const l = t.split("\n"); cwd = l[0]; $("cwd").value = cwd;
    pushRecent("dirs", cwd); renderSide(); wsSave();
    if (typeof onCwd === "function") onCwd();
    return true;
  } catch (e) { toast(e.message); return false; }
}
async function openDialog() {
  let dir = cwd || "";
  const path = el("input", {type: "text", spellcheck: false});
  const list = el("div", {className: "plist"});
  let selected = "";
  async function load(d) {
    let t; try { t = await call("ls", {dir: d}); } catch (e) { list.textContent = ""; list.appendChild(el("div", {textContent: e.message})); return; }
    const l = t.split("\n"); dir = l[0]; path.value = dir; selected = ""; list.textContent = "";
    if (l[1]) list.appendChild(el("div", {onclick: () => load(l[1])}, [el("span", {textContent: "📁 .."})]));
    l.slice(2).forEach((x) => {
      const k = x[0], n = x.slice(2); if (!n) return;
      const row = el("div", {}, [el("span", {textContent: (k === "d" ? "📁 " : "") + n})]);
      if (k === "d") row.onclick = () => load(join(dir, n));
      else { row.onclick = () => { selected = join(dir, n); path.value = selected; [...list.children].forEach((c) => c.classList.remove("on")); row.classList.add("on"); }; row.ondblclick = () => { selected = join(dir, n); okBtn.click(); }; }
      list.appendChild(row);
    });
  }
  let okBtn;
  const p = dialog("Apri file", [el("label", {className: "fld"}, ["Percorso (cartella o file)", path]), list, el("div", {className: "note", textContent: "Clic su una cartella per entrarci, doppio clic su un file per aprirlo."})],
    [{label: "Annulla", value: null}, {label: "Apri", cls: "primary", value: true}], {wide: true});
  okBtn = $("modal").querySelector(".mfoot .primary");
  path.onkeydown = (e) => { if (e.key === "Enter") { e.stopPropagation(); e.preventDefault(); const v = path.value.trim(); if (v === dir || v.endsWith("\\") || v.endsWith("/")) load(v); else { selected = v; okBtn.click(); } } };
  await load(dir || (recent.dirs[0] || ""));
  const v = await p;
  if (!v) return;
  const target = selected || path.value.trim();
  if (target && target !== dir) { const t = await openFile(target); if (t) { const d = dirOf(target); if (!cwd) setCwd(d); } }
}
async function newItem(kind) {
  if (!cwd) { toast("Imposta prima una cartella di lavoro (campo in alto a sinistra, poi «Vai»)."); return; }
  if (kind === "dir") {
    const name = await askText("Nuova cartella", "Nome della cartella", "");
    if (!name) return;
    try { await call("create", {dir: cwd, name, kind: "dir"}); toast("Cartella «" + name + "» creata."); } catch (e) { showMsg(e.message); }
    return;
  }
  return newFileDialog();
}
const TEMPLATES = {
  py: 'print("Ciao mondo!")\n', js: 'console.log("Ciao mondo!");\n', ts: 'const msg: string = "Ciao mondo!";\nconsole.log(msg);\n',
  c: '#include <stdio.h>\n\nint main(void) {\n    printf("Ciao mondo!\\n");\n    return 0;\n}\n',
  cpp: '#include <iostream>\n\nint main() {\n    std::cout << "Ciao mondo!" << std::endl;\n    return 0;\n}\n',
  cs: 'using System;\n\nclass Program\n{\n    static void Main(string[] args)\n    {\n        Console.WriteLine("Ciao mondo!");\n    }\n}\n',
  rs: 'fn main() {\n    println!("Ciao mondo!");\n}\n',
  java: 'public class Main {\n    public static void main(String[] args) {\n        System.out.println("Ciao mondo!");\n    }\n}\n',
  go: 'package main\n\nimport "fmt"\n\nfunc main() {\n    fmt.Println("Ciao mondo!")\n}\n',
  html: '<!doctype html>\n<html lang="it">\n<head>\n  <meta charset="utf-8">\n  <title>Ciao</title>\n</head>\n<body>\n  <h1>Ciao mondo!</h1>\n</body>\n</html>\n',
  sh: '#!/bin/sh\necho "Ciao mondo!"\n', php: '<?php\necho "Ciao mondo!\\n";\n', rb: 'puts "Ciao mondo!"\n', lua: 'print("Ciao mondo!")\n',
  bat: '@echo off\necho Ciao mondo!\n', ps1: 'Write-Output "Ciao mondo!"\n', md: "# Titolo\n\nTesto.\n", json: "{\n  \n}\n"
};
async function newFileDialog(preLang) {
  if (!cwd) { toast("Imposta prima una cartella di lavoro."); return; }
  if (!CAT.langs.length) await loadCatalog();
  const sel = el("select", {ariaLabel: "Linguaggio"});
  sel.appendChild(el("option", {value: "", textContent: "Senza linguaggio (scrivo io l'estensione)"}));
  CAT.cats.forEach((c) => {
    const g = el("optgroup", {label: c.name});
    CAT.langs.filter((l) => l.cat === c.id).sort((a, b) => a.name.localeCompare(b.name)).forEach((l) => g.appendChild(el("option", {value: l.name, textContent: l.name + "  (." + l.ext + ")"})));
    if (g.children.length) sel.appendChild(g);
  });
  sel.value = preLang || SET().lastLang || "Python";
  const name = el("input", {type: "text", spellcheck: false, placeholder: "es. main  oppure  esercizio1"});
  const prev = el("div", {className: "note"});
  const [tpl, tplL] = chk("Inserisci un piccolo esempio «Ciao mondo!» (se disponibile per il linguaggio)");
  const final = () => {
    const l = CAT.langs.find((x) => x.name === sel.value), b = name.value.trim();
    if (!b) return "";
    if (!l) return b;
    const e = extOf(b); return (e === l.ext || l.more.includes(e)) ? b : b + "." + l.ext;
  };
  const upd = () => { const f = final(); prev.textContent = f ? "Verrà creato: " + join(cwd, f) : "Scrivi il nome del file."; };
  name.oninput = upd; sel.onchange = upd; upd();
  const v = await dialog("Nuovo file", [el("label", {className: "fld"}, ["Linguaggio (decide l'estensione corretta)", sel]), el("label", {className: "fld"}, ["Nome del file", name]), prev, tplL, el("div", {className: "note", textContent: "L'estensione viene aggiunta da sola, così i colori e «Esegui» riconoscono il linguaggio."})],
    [{label: "Annulla", value: null}, {label: "Crea", cls: "primary", value: true}]);
  if (!v) return;
  const f = final(); if (!f) return;
  const l = CAT.langs.find((x) => x.name === sel.value);
  if (l) setSetting("lastLang", l.name);
  try {
    const path = await call("create", {dir: cwd, name: f, kind: "file"});
    const t = await openFile(path);
    if (t && tpl.checked && TEMPLATES[extOf(f)]) { t.text = TEMPLATES[extOf(f)]; t.ta.value = t.text; await saveTab(t); schedulePaint(); }
  } catch (e) { showMsg(e.message); }
}
async function renameCurrent() {
  const t = curTab(); if (!t) { toast("Apri il file da rinominare."); return; }
  if (isDirty(t)) { if (!(await confirmBox("Rinomina", "Il file ha modifiche non salvate: le salvo e poi lo rinomino?", "Salva e rinomina"))) return; if (!(await saveTab(t))) return; }
  const name = await askText("Rinomina file", "Nuovo nome (con l'estensione, es. cv.py)", baseName(t.path));
  if (!name || name === baseName(t.path)) return;
  try {
    const np = await call("rename", {path: t.path, name});
    const old = t.path; t.path = np; t.ext = extOf(np); t.mtime = (await callJ("stat_many", {paths: np}))[0][0];
    api("draft_clear", {path: old}).catch(() => {});
    pushRecent("files", np); renderTabs(); status(); schedulePaint(); wsSave();
  } catch (e) { showMsg(e.message); }
}
/* Pulisci codice: svuota SOLO il contenuto dell'editor; il file sul disco non cambia finché non salvi */
async function clearCode() {
  const t = curTab(); if (!t) { toast("Nessun file aperto da pulire."); return; }
  if (!t.text) { toast("L'editor è già vuoto."); return; }
  const ok = await confirmBox("Pulisci codice", "Vuoi cancellare tutto il contenuto di «" + baseName(t.path) + "» nell'editor?\n\nIl file sul disco NON cambia finché non salvi (anche il salvataggio automatico aspetta). Per tornare indietro: Ctrl+Z, oppure «Annulla» qui sotto. Una copia del contenuto resta nella bozza di recupero.", "Cancella il contenuto", true);
  if (!ok) return;
  const backup = t.text, a = t.ta;
  t.clearHold = true;
  api("draft_save", {path: t.path, content: backup}).catch(() => {});
  a.focus(); a.setSelectionRange(0, a.value.length);
  if (!document.execCommand("delete")) { a.value = ""; a.dispatchEvent(new Event("input", {bubbles: true})); }
  toast("Contenuto cancellato dall'editor (il file non è stato toccato).", "Annulla", () => {
    a.focus(); document.execCommand("undo");
    if (a.value !== backup) { a.value = backup; a.dispatchEvent(new Event("input", {bubbles: true})); }
  }, 12000);
}

/* ---------- editor: livelli, riga corrente, evidenziazioni ---------- */
let gutN = -1, paintQ = false;
function schedulePaint() { if (paintQ) return; paintQ = true; requestAnimationFrame(() => { paintQ = false; paint(); }); }
const PERF = {paint: [], input: []};
function perfNote(k, ms) { const a = PERF[k]; a.push(ms); if (a.length > 60) a.shift(); }
function paint() {
  const t0 = performance.now(); paintInner(); perfNote("paint", performance.now() - t0);
}
function paintInner() {
  const t = curTab(), h = $("hl");
  if (!t) { h.textContent = ""; $("ov").textContent = ""; $("curline").style.display = "none"; return; }
  const text = t.ta.value, w = viewWin(t); t._win = w;
  let r0 = w.r0;
  if (!w.all) {   // se la finestra comincia dentro un commento o una stringa su più righe, parto dal suo inizio
    const st = lineIndex(text);
    for (let k = 0; k < 20; k++) { const s0 = mlStart(t, text, st[r0]); if (s0 >= st[r0]) break; r0 = rowAt(st, s0); }
  }
  const part = w.all ? text : text.slice(lineIndex(text)[r0], w.o1);
  const hl = highlight(part, t.ext);
  const body = SET().showWs && part.length <= 200000 ? wsDecorate(hl) : hl;
  // le righe non disegnate sono sostituite da due spazi vuoti della stessa altezza (il padding non va bene: allungherebbe il riquadro)
  h.innerHTML = w.all ? body + "\n " : spacer(r0) + body + spacer(w.rows - w.r1 + 1);
  updateOv(); gutter(); syncScroll(); splitRefresh();
}
const spacer = (rows) => '<div style="height:' + (rows * E.lh).toFixed(2) + 'px"></div>';
/* ---------- finestra visibile: nei file lunghi si disegnano solo le righe vicine allo schermo ---------- */
const WIN = {margin: 150, minRows: 600};
function viewWin(t) {
  const a = t.ta, text = a.value;
  const rows = lineCount(text);
  if (rows <= WIN.minRows) return {r0: 0, r1: rows, o0: 0, o1: text.length, rows, all: true};
  const st = lineIndex(text), first = Math.max(0, Math.floor((a.scrollTop - E.padT) / E.lh)), vis = Math.ceil((a.clientHeight || 900) / E.lh) + 1;
  const r0 = Math.max(0, first - WIN.margin), r1 = Math.min(rows, first + vis + WIN.margin);
  return {r0, r1, o0: st[r0], o1: r1 < rows ? st[r1] - 1 : text.length, rows, all: false, first, vis};
}
/* serve ridisegnare? (lo scorrimento ha avvicinato il bordo della finestra disegnata) */
function winStale(t) {
  const w = t._win; if (!w || w.all) return false;
  const first = Math.max(0, Math.floor((t.ta.scrollTop - E.padT) / E.lh)), vis = Math.ceil((t.ta.clientHeight || 900) / E.lh) + 1;
  return (first < w.r0 + WIN.margin / 3 && w.r0 > 0) || (first + vis > w.r1 - WIN.margin / 3 && w.r1 < w.rows);
}
/* commenti a blocco e stringhe `…` su più righe (per cominciare a colorare dal punto giusto) */
const ML_RE = {};
function mlStart(t, text, off) {
  const L = LANGS[t.ext]; if (!L || (!L.block && L.q.indexOf("`") < 0)) return off;
  if (t._mlText !== text) {
    let re = ML_RE[t.ext];
    if (!re) {
      const esc = (x) => x.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), parts = [];
      L.line.forEach((lc) => parts.push((/^\w/.test(lc) ? "\\b" : "") + esc(lc) + "[^\\n]*"));
      if (L.block) parts.push(esc(L.block[0]) + "[\\s\\S]*?(?:" + esc(L.block[1]) + "|$)");
      for (const q of L.q) parts.push(q === "`" ? "`(?:\\\\[\\s\\S]|[^`\\\\])*`?" : esc(q) + "(?:\\\\[\\s\\S]|[^" + esc(q) + "\\\\\\n])*" + esc(q) + "?");
      re = ML_RE[t.ext] = new RegExp(parts.join("|"), "g");
    }
    const ranges = []; re.lastIndex = 0; let m;
    while ((m = re.exec(text))) { if (m[0].indexOf("\n") >= 0) ranges.push(m.index, m.index + m[0].length); if (!m[0].length) re.lastIndex++; }
    t._mlText = text; t._ml = ranges;
  }
  const r = t._ml; let lo = 0, hi = r.length / 2 - 1, found = -1;
  while (lo <= hi) { const k = (lo + hi) >> 1; if (r[2 * k] <= off) { found = k; lo = k + 1; } else hi = k - 1; }
  return found >= 0 && off < r[2 * found + 1] && r[2 * found] < off ? r[2 * found] : off;
}
function gutter() {
  const t = curTab(), g = $("gut"), gt = $("gutt"); if (!t) return;
  const nums = t.vmap || null, n = nums ? nums.length : lineCount(t.ta.value);
  const w = t._win && !t._win.all ? t._win : null, g0 = w ? w.r0 : 0, g1 = w ? Math.min(w.r1, n) : n;
  const key = (nums ? nums.join(",") : n) + "|" + g0 + "|" + g1;
  if (key !== gutN) {
    gutN = key; const a = new Array(g1 - g0); for (let i = g0; i < g1; i++) a[i - g0] = nums ? nums[i] : i + 1;
    if (w) gt.innerHTML = spacer(g0) + a.join("\n") + spacer(n - g1 + 1); else gt.textContent = a.join("\n");
  }
  g.querySelectorAll(".bp,.arrow,.fold,.pm,.bm").forEach((x) => x.remove());
  if (typeof bmGutter === "function") bmGutter(g, t);
  if (typeof probGutter === "function") probGutter(g, t);
  t.bps.forEach((ln) => { const r = lineToRow(t, ln); if (r >= 0 && r < n) { const c = t.bpc[ln]; g.appendChild(el("div", {className: "bp" + (c ? " cond" : ""), style: "top:" + (E.padT + r * E.lh) + "px", title: "Breakpoint alla riga " + ln + bpDesc(c)})); } });
  if (typeof dbgMark === "function") dbgMark(g, t);
  if (t.text.length < 600000) { const regs = foldRegionsLazy(t); for (let r = g0; r < g1; r++) { const ln = nums ? nums[r] : r + 1; if (regs.has(ln - 1)) { const f = t.folds && t.folds.has(ln); g.appendChild(el("div", {className: "fold", textContent: f ? "▸" : "▾", title: f ? "Espandi il blocco" : "Ripiega il blocco", style: "top:" + (E.padT + r * E.lh + 2) + "px", onclick: (ev) => { ev.stopPropagation(); foldToggleAt(t, ln); }})); } } }
  g.style.width = (String(lineCount(t.text)).length * E.cw + 56) + "px";
}
function syncScroll() {
  const a = edTa(); if (!a) return;
  const h = $("hl"), o = $("ov");
  const t = curTab(); if (t && winStale(t)) schedulePaint();
  h.scrollTop = o.scrollTop = $("gut").scrollTop = a.scrollTop; h.scrollLeft = o.scrollLeft = a.scrollLeft;
  curLine(); acPlace(); if (typeof mmSchedule === "function") mmSchedule();
}
/* indice degli inizi riga (ultimi due testi): numero di riga in tempo logaritmico anche nei file grandi */
const LIDX = [];
function lineIndex(text) {
  for (const x of LIDX) if (x.text === text) return x.starts;
  const starts = [0]; for (let i = text.indexOf("\n"); i >= 0; i = text.indexOf("\n", i + 1)) starts.push(i + 1);
  LIDX.unshift({text, starts}); if (LIDX.length > 2) LIDX.length = 2;
  return starts;
}
function rowAt(starts, pos) { let lo = 0, hi = starts.length - 1; while (lo < hi) { const m = (lo + hi + 1) >> 1; if (starts[m] <= pos) lo = m; else hi = m - 1; } return lo; }
function lineOf(text, pos) {
  if (text.length < 20000) { let n = 1; for (let i = text.indexOf("\n"); i >= 0 && i < pos; i = text.indexOf("\n", i + 1)) n++; return n; }
  return rowAt(lineIndex(text), pos) + 1;
}
const lineCount = (text) => (text.length < 20000 ? text.split("\n").length : lineIndex(text).length);
function curLine() {
  const a = edTa(), c = $("curline"); if (!a) { c.style.display = "none"; return; }
  const ln = lineOf(a.value, a.selectionStart);
  c.style.display = "block"; c.style.height = E.lh + "px"; c.style.top = (E.padT + (ln - 1) * E.lh - a.scrollTop) + "px";
}
const isW = (c) => !!c && /[A-Za-z0-9_$]/.test(c);
function wordAt(text, pos) {
  let s = pos, e = pos;
  while (s > 0 && isW(text[s - 1])) s--;
  while (e < text.length && isW(text[e])) e++;
  return s < e ? [s, e] : null;
}
function findAll(text, q, cs, ww) {
  const pos = []; if (!q) return pos;
  const hay = cs ? text : text.toLowerCase(), nd = cs ? q : q.toLowerCase();
  for (let i = hay.indexOf(nd); i >= 0 && pos.length < 100000; i = hay.indexOf(nd, i + Math.max(1, nd.length))) {
    if (ww && (isW(text[i - 1]) || isW(text[i + nd.length]))) continue;
    pos.push(i);
  }
  return pos;
}
const PAIRS = {"(": ")", "[": "]", "{": "}"}, CLOSERS = {")": "(", "]": "[", "}": "{"};
function matchBracket(text, i) {
  const c = text[i];
  if (PAIRS[c]) { const o = c, cl = PAIRS[c]; let d = 0; for (let j = i, n = Math.min(text.length, i + 60000); j < n; j++) { if (text[j] === o) d++; else if (text[j] === cl && --d === 0) return j; } }
  else if (CLOSERS[c]) { const cl = c, o = CLOSERS[c]; let d = 0; for (let j = i, n = Math.max(-1, i - 60000); j > n; j--) { if (text[j] === cl) d++; else if (text[j] === o && --d === 0) return j; } }
  return -1;
}
function updateOv() {
  const t = curTab(), ov = $("ov"); if (!t) { ov.textContent = ""; return; }
  const a = t.ta, text = a.value, w = viewWin(t);
  const S = SET(), marks = [], br = [];
  const ss = a.selectionStart, se = a.selectionEnd;
  if (S.bracket && ss === se) {
    for (const i of [ss - 1, ss]) if (i >= 0 && (PAIRS[text[i]] || CLOSERS[text[i]])) { const j = matchBracket(text, i); if (j >= 0) { br.push({s: i, e: i + 1, c: "br"}, {s: j, e: j + 1, c: "br"}); } break; }
  }
  const fq = $("find").hidden ? "" : $("fq").value;
  if (fq) {
    // nei file lunghi si cercano solo le righe disegnate (il conteggio totale lo fa la barra Trova)
    const part = w.all ? text : text.slice(w.o0, w.o1), off = w.all ? 0 : w.o0;
    findMatches(part).slice(0, 5000).forEach((m) => marks.push({s: m.s + off, e: m.e + off, c: "fm"}));
  } else if (S.occ) {
    let w = null;
    if (ss === se) w = wordAt(text, ss); else if (!/\s/.test(text.slice(ss, se)) && isW(text[ss]) && isW(text[se - 1]) && !isW(text[ss - 1]) && !isW(text[se])) w = [ss, se];
    if (w && w[1] - w[0] >= 2) {
      const word = text.slice(w[0], w[1]);
      const lo = w.all ? 0 : Math.max(0, w.o0 - word.length), all = findAll(w.all ? text : text.slice(lo, w.o1 + word.length), word, true, true).map((p) => p + lo);
      if (all.length >= 2) all.slice(0, 3000).forEach((p) => marks.push({s: p, e: p + word.length, c: "oc"}));
    }
  }
  if (typeof colOv === "function") colOv(text).forEach((m) => marks.push(m));
  if (typeof msOv === "function") msOv().forEach((m) => marks.push(m));
  if (typeof probOv === "function") probOv(t, text).forEach((m) => marks.push(m));
  const ok = marks.filter((m) => !br.some((b) => m.s <= b.s && b.s < m.e));
  const all = ok.concat(br).filter((m) => m.e > w.o0 && m.s < w.o1 + 1).sort((x, y) => x.s - y.s);
  let out = "", pos = w.o0;
  for (const m of all) { if (m.s < pos) continue; out += escH(text.slice(pos, m.s)) + '<mark class="' + m.c + '">' + escH(text.slice(m.s, m.e)) + "</mark>"; pos = m.e; }
  const rest = escH(text.slice(pos, Math.max(pos, w.o1)));
  ov.innerHTML = w.all ? out + rest + "\n " : spacer(w.r0) + out + rest + spacer(w.rows - w.r1 + 1);
  ov.scrollTop = a.scrollTop; ov.scrollLeft = a.scrollLeft;
}
let caretQ = false;
function onCaret() { if (caretQ) return; caretQ = true; requestAnimationFrame(() => { caretQ = false; status(); updateOv(); curLine(); hintUpdate(); if (typeof probCaret === "function") probCaret(); if (typeof crumbsSchedule === "function") crumbsSchedule(); }); }
function status() {
  const t = curTab();
  if (!t) { $("pos").textContent = "Nessun file"; $("slang").textContent = ""; $("senc").textContent = ""; $("seol").textContent = ""; if (typeof logoUpdate === "function") logoUpdate(); return; }
  const a = t.ta, before = a.value.slice(0, a.selectionStart);
  const ln0 = lineOf(a.value, a.selectionStart), ln = t.vmap ? (t.vmap[ln0 - 1] || ln0) : ln0, col = before.length - before.lastIndexOf("\n");
  const sel = a.selectionEnd - a.selectionStart;
  $("pos").textContent = t.path + "  ·  Riga " + ln + ", Col " + col + "  ·  " + lineCount(t.text) + " righe" + (t.vmap ? " (ripiegato, sola lettura)" : "") + (isDirty(t) ? "  ·  modificato" : "  ·  salvato") + (t.missing ? "  ·  MANCANTE sul disco" : "") + (sel ? "  ·  " + sel + " selezionati" : "");
  $("slang").textContent = langName(t.ext) || "Testo normale"; if (typeof logoUpdate === "function") logoUpdate();
  $("senc").textContent = t.enc; $("seol").textContent = t.eol;
}
function goLine(n) {
  const a = edTa(); if (!a) return; unfoldFor(curTab());
  const lines = a.value.split("\n"); n = Math.max(1, Math.min(n, lines.length));
  let pos = 0; for (let i = 0; i < n - 1; i++) pos += lines[i].length + 1;
  a.focus(); a.setSelectionRange(pos, pos + lines[n - 1].length);
  const top = (n - 1) * E.lh; if (top < a.scrollTop || top > a.scrollTop + a.clientHeight - 80) a.scrollTop = Math.max(0, top - a.clientHeight / 3);
  onCaret(); syncScroll();
}
function ins(a, text) {
  if (foldGuard()) return;
  a.focus();
  if (!document.execCommand("insertText", false, text)) { const s = a.selectionStart; a.setRangeText(text, s, a.selectionEnd, "end"); a.dispatchEvent(new Event("input", {bubbles: true})); }
}
function replaceRange(a, s, e, text) { a.focus(); a.setSelectionRange(s, e); ins(a, text); }

/* ---------- editor: un campo di testo per ogni scheda (annulla/ripeti separati) ---------- */
function makeTa(t) {
  const a = el("textarea", {spellcheck: false, value: t.text});
  a.setAttribute("autocapitalize", "off"); a.setAttribute("autocomplete", "off"); a.setAttribute("wrap", "off"); a.setAttribute("aria-label", "Editor: " + baseName(t.path));
  a.addEventListener("input", () => onInput(t));
  a.addEventListener("scroll", () => { if (t === curTab()) syncScroll(); });
  a.addEventListener("keydown", (e) => onEditorKey(e, t));
  if (typeof msInstall === "function") msInstall(a);
  ["keyup", "mouseup", "click", "select", "focus"].forEach((ev) => a.addEventListener(ev, () => { if (t === curTab()) onCaret(); }));
  a.addEventListener("blur", () => setTimeout(acClose, 150));
  colInstall(a, t);
  a.addEventListener("click", (e) => { if ((e.ctrlKey || e.metaKey) && t === curTab()) goDefinition(false); });
  a.addEventListener("mousedown", acClose);
  return a;
}
let wordsTimer = 0;
function onInput(t) {
  const t0 = performance.now(); onInputInner(t); perfNote("input", performance.now() - t0);
}
function onInputInner(t) {
  t.text = t.ta.value; if (COL.on && !COL.busy) colExit();
  renderTabs(); schedulePaint(); onCaret();
  if (typeof onEdited === "function") onEdited(t);
  clearTimeout(wordsTimer); wordsTimer = setTimeout(() => { t.words = new Set(t.text.length > 500000 ? [] : t.text.match(/[A-Za-z_$][A-Za-z0-9_$]{2,}/g) || []); }, 500);
  acUpdate(false);
}

/* ---------- editor: rientro, parentesi, commenti, righe ---------- */
const indentUnit = () => " ".repeat(SET().tab);
function lineRange(text, s, e) {
  const ls = text.lastIndexOf("\n", s - 1) + 1;
  let end = e; if (e > s && text[e - 1] === "\n") end = e - 1;
  let le = text.indexOf("\n", end); if (le < 0) le = text.length;
  return [ls, le];
}
function indentSel(a, out) {
  const text = a.value, [ls, le] = lineRange(text, a.selectionStart, a.selectionEnd), unit = indentUnit();
  const lines = text.slice(ls, le).split("\n");
  const nl = lines.map((l) => out ? (l.startsWith("\t") ? l.slice(1) : l.replace(new RegExp("^ {1," + SET().tab + "}"), "")) : (l.length ? unit + l : l));
  const joined = nl.join("\n");
  if (joined === text.slice(ls, le)) return;
  replaceRange(a, ls, le, joined); a.setSelectionRange(ls, ls + joined.length);
}
function toggleComment() {
  const t = curTab(); if (!t) return;
  const L = LANGS[t.ext], a = t.ta;
  const mark = L && L.line.length ? L.line[0].trim() : "";
  if (!mark) { toast("Per i file «" + (langName(t.ext) || t.ext || "testo") + "» non ho un commento di riga: scrivilo a mano."); return; }
  const text = a.value, [ls, le] = lineRange(text, a.selectionStart, a.selectionEnd);
  const lines = text.slice(ls, le).split("\n");
  const body = lines.filter((l) => l.trim());
  const all = body.length && body.every((l) => l.trimStart().startsWith(mark));
  const minInd = Math.min(...body.map((l) => /^[ \t]*/.exec(l)[0].length), 1e9);
  const nl = lines.map((l) => {
    if (!l.trim()) return l;
    if (all) { const i = l.indexOf(mark); return l.slice(0, i) + l.slice(i + mark.length).replace(/^ /, ""); }
    return l.slice(0, minInd) + mark + " " + l.slice(minInd);
  }).join("\n");
  replaceRange(a, ls, le, nl); a.setSelectionRange(ls, ls + nl.length);
}
function lineOp(kind) {
  const a = edTa(); if (!a) return;
  const text = a.value, [ls, le] = lineRange(text, a.selectionStart, a.selectionEnd), block = text.slice(ls, le);
  if (kind === "dup") { replaceRange(a, le, le, "\n" + block); a.setSelectionRange(le + 1, le + 1 + block.length); }
  else if (kind === "del") { const end = le < text.length ? le + 1 : le, start = end === le && ls > 0 ? ls - 1 : ls; replaceRange(a, start, end, ""); }
  else if (kind === "up" && ls > 0) { const ps = text.lastIndexOf("\n", ls - 2) + 1, prev = text.slice(ps, ls - 1); replaceRange(a, ps, le, block + "\n" + prev); a.setSelectionRange(ps, ps + block.length); }
  else if (kind === "down" && le < text.length) { let ne = text.indexOf("\n", le + 1); if (ne < 0) ne = text.length; const next = text.slice(le + 1, ne); replaceRange(a, ls, ne, next + "\n" + block); const s2 = ls + next.length + 1; a.setSelectionRange(s2, s2 + block.length); }
  onCaret();
}
async function columnInsert() {
  const t = curTab(); if (!t) return;
  const a = t.ta, text = a.value, s = a.selectionStart, e = a.selectionEnd;
  const [ls, le] = lineRange(text, s, e), col = s - ls;
  const nlines = text.slice(ls, le).split("\n").length;
  const v = await askText("Inserisci in colonna", "Testo da inserire alla colonna " + (col + 1) + " su " + nlines + " righe", "", "Inserisce lo stesso testo nella stessa colonna di ogni riga selezionata (righe più corte vengono riempite di spazi). Un solo passo di annulla. Non è una vera selezione rettangolare.");
  if (!v) return;
  const lines = text.slice(ls, le).split("\n").map((l) => (l.length < col ? l.padEnd(col, " ") : l).slice(0, col) + v + (l.length < col ? "" : l.slice(col)));
  const joined = lines.join("\n"); replaceRange(a, ls, le, joined); a.setSelectionRange(ls, ls + joined.length);
}
function onEditorKey(e, t) {
  const a = t.ta, S = SET();
  if (typeof msKey === "function" && msKey(e)) return;
  if (colKey(e)) return;
  if (t.vmap && e.key.length === 1 && !e.ctrlKey && !e.metaKey) { e.preventDefault(); foldGuard(); return; }
  if (AC.open) {
    if (e.key === "ArrowDown") { e.preventDefault(); AC.sel = (AC.sel + 1) % AC.items.length; acRender(); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); AC.sel = (AC.sel - 1 + AC.items.length) % AC.items.length; acRender(); return; }
    if (e.key === "Tab" && typeof tplTab === "function" && tplTab(t, true)) { e.preventDefault(); acClose(); return; }
    if (e.key === "Enter" || e.key === "Tab") { e.preventDefault(); acAccept(); return; }
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); acClose(); return; }
  }
  if (e.ctrlKey || e.metaKey || e.altKey) { if (e.key === " " && e.ctrlKey) { e.preventDefault(); acUpdate(true); } return; }
  const text = a.value, s = a.selectionStart, en = a.selectionEnd;
  if (e.key === "Tab") {
    e.preventDefault();
    if (!e.shiftKey && s === en && typeof tplTab === "function" && tplTab(t, false)) return;
    if (s !== en && text.slice(s, en).indexOf("\n") >= 0 || e.shiftKey) { indentSel(a, e.shiftKey); return; }
    const ls = text.lastIndexOf("\n", s - 1) + 1; let col = 0;
    for (let i = ls; i < s; i++) col += text[i] === "\t" ? S.tab - (col % S.tab) : 1;
    ins(a, " ".repeat(S.tab - (col % S.tab))); return;
  }
  if (e.key === "Enter" && S.autoIndent) {
    e.preventDefault();
    const ls = text.lastIndexOf("\n", s - 1) + 1, line = text.slice(ls, s), ind = /^[ \t]*/.exec(line)[0], tr = line.trimEnd();
    const prev = text[s - 1], next = text[s];
    let extra = "";
    if (tr && "{([".includes(tr.slice(-1))) extra = indentUnit(); else if ((t.ext === "py" || t.ext === "rb") && tr.endsWith(":") && t.ext === "py") extra = indentUnit();
    if (s === en && prev && PAIRS[prev] === next) { ins(a, "\n" + ind + extra + "\n" + ind); const p = a.selectionStart - (1 + ind.length); a.setSelectionRange(p, p); }
    else ins(a, "\n" + ind + extra);
    return;
  }
  if (e.key === "Backspace" && S.autoClose && s === en && s > 0 && text[s] && ((PAIRS[text[s - 1]] === text[s]) || (("\"'`".includes(text[s - 1])) && text[s - 1] === text[s]))) {
    e.preventDefault(); a.setSelectionRange(s - 1, s + 1); if (!document.execCommand("delete")) { a.setRangeText("", s - 1, s + 1, "end"); a.dispatchEvent(new Event("input", {bubbles: true})); } return;
  }
  if (S.autoClose && e.key.length === 1) {
    const k = e.key, nx = text[s];
    if (CLOSERS[k] && s === en && nx === k) { e.preventDefault(); a.setSelectionRange(s + 1, s + 1); return; }
    if ("\"'`".includes(k)) {
      if (s === en && nx === k) { e.preventDefault(); a.setSelectionRange(s + 1, s + 1); return; }
      if (s !== en) { e.preventDefault(); const sel = text.slice(s, en); ins(a, k + sel + k); a.setSelectionRange(s + 1, s + 1 + sel.length); return; }
      if (isW(text[s - 1]) || (nx && isW(nx))) return;
      e.preventDefault(); ins(a, k + k); a.setSelectionRange(s + 1, s + 1); return;
    }
    if (PAIRS[k]) {
      if (s !== en) { e.preventDefault(); const sel = text.slice(s, en); ins(a, k + sel + PAIRS[k]); a.setSelectionRange(s + 1, s + 1 + sel.length); return; }
      if (!nx || /\s/.test(nx) || CLOSERS[nx]) { e.preventDefault(); ins(a, k + PAIRS[k]); a.setSelectionRange(s + 1, s + 1); return; }
    }
  }
}

/* ---------- suggerimenti mentre scrivi (parole chiave + identificatori dei file aperti) ---------- */
const AC = {open: false, items: [], sel: 0, prefix: ""};
function acClose() { AC.open = false; $("ac").hidden = true; }
function acUpdate(force) {
  const t = curTab(); if (!t || (!SET().suggest && !force)) { acClose(); return; }
  const a = t.ta; if (a.selectionStart !== a.selectionEnd) { acClose(); return; }
  const before = a.value.slice(Math.max(0, a.selectionStart - 64), a.selectionStart);
  const m = /[A-Za-z_$][A-Za-z0-9_$]*$/.exec(before);
  if (!m || (m[0].length < 2 && !force)) { acClose(); return; }
  const prefix = m[0];
  const items = acItems(t, prefix, before);
  if (force && typeof lspComplete === "function") lspComplete(t, prefix);
  if (!items.length) { acClose(); return; }
  AC.items = items; AC.sel = 0; AC.prefix = prefix; AC.open = true; acRender(); acPlace();
}
function acRender() {
  const box = $("ac"); box.hidden = false; box.textContent = "";
  AC.items.forEach((it, i) => {
    const d = el("div", {className: i === AC.sel ? "on" : ""}, [el("span", {textContent: it.w}), el("small", {textContent: it.src}), it.sig ? el("small", {className: "sig", textContent: it.sig + (it.doc ? " — " + it.doc : "")}) : ""].filter(Boolean));
    d.onmousedown = (e) => { e.preventDefault(); AC.sel = i; acAccept(); };
    box.appendChild(d);
  });
}
function acPlace() {
  if (!AC.open) return;
  const a = edTa(); if (!a) return;
  const text = a.value, s = a.selectionStart, ls = text.lastIndexOf("\n", s - 1) + 1, tab = SET().tab;
  let col = 0; for (let i = ls; i < s - AC.prefix.length; i++) col += text[i] === "\t" ? tab - (col % tab) : 1;
  const ln = lineOf(text, s);
  const box = $("ac"), cw = $("code").clientWidth;
  box.style.left = Math.max(4, Math.min(E.padL + col * E.cw - a.scrollLeft, cw - 220)) + "px";
  const y = E.padT + ln * E.lh - a.scrollTop;
  box.style.top = (y + 200 > $("code").clientHeight ? Math.max(0, y - E.lh - Math.min(200, box.offsetHeight)) : y) + "px";
}
function acAccept() {
  const a = edTa(); if (!a || !AC.open) return;
  const w = AC.items[AC.sel].w, s = a.selectionStart;
  acClose(); replaceRange(a, s - AC.prefix.length, s, w);
}

/* ---------- cerca e sostituisci nel file ---------- */
// Corrispondenze {s, e} nel testo secondo il pannello di ricerca (testo o espressione regolare).
function findRegex(global) {
  const q = $("fq").value; if (!q || !$("fre").checked) return null;
  const src = $("fww").checked ? "\\b(?:" + q + ")\\b" : q;
  return new RegExp(src, (global ? "g" : "") + ($("fcs").checked ? "" : "i") + "mu");
}
function findMatches(text) {
  const q = $("fq").value; if (!q) return [];
  if (!$("fre").checked) return findAll(text, q, $("fcs").checked, $("fww").checked).map((p) => ({s: p, e: p + q.length}));
  let re; try { re = findRegex(true); } catch (e) { FIND_ERR = String(e.message || e); return []; }
  FIND_ERR = "";
  const out = []; let m, guard = 0;
  while ((m = re.exec(text)) && out.length < 100000 && guard++ < 200000) {
    if (m[0].length === 0) { re.lastIndex++; continue; }
    out.push({s: m.index, e: m.index + m[0].length});
  }
  return out;
}
let FIND_ERR = "";
function findCount() {
  const a = edTa(); if (!a) { $("fcnt").textContent = ""; return []; }
  FIND_ERR = "";
  const ms = findMatches(a.value);
  $("fcnt").textContent = FIND_ERR ? "espressione non valida" : $("fq").value ? ms.length + " trovati" : "";
  $("fcnt").title = FIND_ERR;
  updateOv(); return ms;
}
function findStep(dir) {
  const ms = findCount(), a = edTa(); if (!ms.length || !a) return;
  let k;
  if (dir > 0) { k = ms.findIndex((m) => m.s >= a.selectionEnd); if (k < 0) k = 0; }
  else { k = -1; for (let i = ms.length - 1; i >= 0; i--) if (ms[i].s < a.selectionStart) { k = i; break; } if (k < 0) k = ms.length - 1; }
  a.setSelectionRange(ms[k].s, ms[k].e);
  const line = lineOf(a.value, ms[k].s);
  if (line * E.lh < a.scrollTop || line * E.lh > a.scrollTop + a.clientHeight - 60) a.scrollTop = Math.max(0, (line - 4) * E.lh);
  $("fcnt").textContent = (k + 1) + " di " + ms.length; syncScroll();
}
// Testo che sostituisce una corrispondenza: con le espressioni regolari valgono $1, $2…
function replacementFor(matched) {
  const rep = $("fr").value;
  if (!$("fre").checked) return rep;
  try { return matched.replace(findRegex(false), rep); } catch (e) { return rep; }
}
function findReplaceOne() {
  const a = edTa(), q = $("fq").value; if (!a || !q) return;
  const ms = findMatches(a.value);
  const cur = ms.find((m) => m.s === a.selectionStart && m.e === a.selectionEnd);
  if (cur) { replaceRange(a, cur.s, cur.e, replacementFor(a.value.slice(cur.s, cur.e))); $("fq").focus(); }
  findStep(1);
}
function findReplaceAll() {
  const a = edTa(), q = $("fq").value; if (!a || !q) return;
  const ms = findMatches(a.value); if (!ms.length) { $("fcnt").textContent = FIND_ERR ? "espressione non valida" : "nessuna"; return; }
  let out = "", last = 0;
  ms.forEach((m) => { out += a.value.slice(last, m.s) + replacementFor(a.value.slice(m.s, m.e)); last = m.e; });
  out += a.value.slice(last);
  replaceRange(a, 0, a.value.length, out);   // un solo passo: Ctrl+Z annulla tutto
  $("fcnt").textContent = ms.length + " sostituiti"; $("fq").focus();
}
function openFind(withReplace) {
  const a = edTa(); if (!a) return;
  $("find").hidden = false;
  const sel = a.value.slice(a.selectionStart, a.selectionEnd);
  if (sel && sel.indexOf("\n") < 0) $("fq").value = sel;
  (withReplace ? $("fr") : $("fq")).focus(); if (!withReplace) $("fq").select(); findCount();
}
function closeFind() { $("find").hidden = true; updateOv(); const a = edTa(); if (a) a.focus(); }
