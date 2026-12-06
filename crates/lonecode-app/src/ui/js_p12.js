/* ===================== Punto 12: strumenti per sviluppatori (scheda CodeFlow, gruppo Altri strumenti) =====================
   Tutto gira dentro LoneCode, senza rete e senza eseguire codice: niente eval. */

/* ---------- Calcolatrice: parser vero (precedenza, parentesi, funzioni), niente eval ---------- */
const CALC_FN = {sqrt: Math.sqrt, abs: Math.abs, sin: Math.sin, cos: Math.cos, tan: Math.tan, asin: Math.asin, acos: Math.acos, atan: Math.atan, ln: Math.log, log: Math.log10, log2: Math.log2, exp: Math.exp, round: Math.round, floor: Math.floor, ceil: Math.ceil};
const CALC_CONST = {pi: Math.PI, e: Math.E};
function calcEval(src) {
  const s = String(src).replace(/,/g, ".").replace(/×/g, "*").replace(/÷/g, "/"); let i = 0;
  const ws = () => { while (i < s.length && /\s/.test(s[i])) i++; };
  const err = (m) => { throw new Error(m + " (posizione " + (i + 1) + ")"); };
  const num = () => {
    ws(); const m = /^(0x[0-9a-f]+|0b[01]+|0o[0-7]+|(\d+\.?\d*|\.\d+)(e[+-]?\d+)?)/i.exec(s.slice(i));
    if (!m) return null; i += m[0].length; const t = m[0].toLowerCase();
    if (t.startsWith("0x")) return parseInt(t.slice(2), 16); if (t.startsWith("0b")) return parseInt(t.slice(2), 2); if (t.startsWith("0o")) return parseInt(t.slice(2), 8);
    return parseFloat(t);
  };
  const atom = () => {
    ws();
    if (s[i] === "(") { i++; const v = expr(); ws(); if (s[i] !== ")") err("manca «)»"); i++; return v; }
    if (s[i] === "-") { i++; return -factor(); }
    if (s[i] === "+") { i++; return factor(); }
    const n = num(); if (n !== null) return n;
    const m = /^[a-z_]\w*/i.exec(s.slice(i)); if (!m) err(i >= s.length ? "espressione incompleta" : "carattere non valido «" + s[i] + "»");
    i += m[0].length; const name = m[0].toLowerCase();
    if (name in CALC_CONST) return CALC_CONST[name];
    if (!(name in CALC_FN)) err("funzione sconosciuta «" + m[0] + "»");
    ws(); if (s[i] !== "(") err("dopo «" + name + "» serve «(»"); i++; const v = expr(); ws(); if (s[i] !== ")") err("manca «)»"); i++;
    return CALC_FN[name](v);
  };
  const factor = () => { let b = atom(); ws(); if (s[i] === "^" || (s[i] === "*" && s[i + 1] === "*")) { i += s[i] === "^" ? 1 : 2; return Math.pow(b, factor()); } if (s[i] === "!") { i++; if (b < 0 || b > 170 || b % 1) err("fattoriale solo di interi da 0 a 170"); let r = 1; for (let k = 2; k <= b; k++) r *= k; b = r; } return b; };
  const term = () => { let v = factor(); for (;;) { ws(); const c = s[i]; if (c === "*" && s[i + 1] !== "*") { i++; v *= factor(); } else if (c === "/") { i++; const d = factor(); if (d === 0) err("divisione per zero"); v /= d; } else if (c === "%") { i++; v %= factor(); } else return v; } };
  const expr = () => { let v = term(); for (;;) { ws(); if (s[i] === "+") { i++; v += term(); } else if (s[i] === "-") { i++; v -= term(); } else return v; } };
  const v = expr(); ws(); if (i < s.length) err("carattere inatteso «" + s[i] + "»");
  if (!isFinite(v)) throw new Error("risultato non finito");
  return v;
}
function calcFormat(v) {
  const r = Math.abs(v) >= 1e15 || (Math.abs(v) < 1e-6 && v !== 0) ? v.toExponential(10) : String(+v.toPrecision(15));
  const ints = Number.isInteger(v) && Math.abs(v) <= Number.MAX_SAFE_INTEGER ? "\nesadecimale 0x" + (v < 0 ? "-" + (-v).toString(16) : v.toString(16)).toUpperCase() + "   binario 0b" + (v < 0 ? "-" + (-v).toString(2) : v.toString(2)) + "   ottale 0o" + (v < 0 ? "-" + (-v).toString(8) : v.toString(8)) : "";
  return r + ints;
}

/* ---------- Convertitore di unità ---------- */
const UNITS = {
  "Lunghezza": {mm: 0.001, cm: 0.01, m: 1, km: 1000, "in (pollici)": 0.0254, "ft (piedi)": 0.3048, "yd (iarde)": 0.9144, "mi (miglia)": 1609.344, "miglio nautico": 1852},
  "Massa": {mg: 1e-6, g: 0.001, kg: 1, t: 1000, "oz (once)": 0.028349523125, "lb (libbre)": 0.45359237},
  "Dati": {bit: 0.125, B: 1, KB: 1e3, MB: 1e6, GB: 1e9, TB: 1e12, KiB: 1024, MiB: 1048576, GiB: 1073741824, TiB: 1099511627776},
  "Tempo": {ms: 0.001, s: 1, min: 60, h: 3600, giorni: 86400, settimane: 604800},
  "Velocità": {"m/s": 1, "km/h": 1 / 3.6, "mph": 0.44704, nodi: 0.514444},
  "Area": {"m²": 1, "km²": 1e6, ettari: 1e4, "ft²": 0.09290304, acri: 4046.8564224},
  "Volume": {ml: 0.001, l: 1, "m³": 1000, "gal (USA)": 3.785411784, "gal (UK)": 4.54609},
  "Temperatura": {"°C": "C", "°F": "F", K: "K"}
};
function unitConvert(cat, from, to, v) {
  const t = UNITS[cat];
  if (cat === "Temperatura") {
    const c = t[from] === "C" ? v : t[from] === "F" ? (v - 32) * 5 / 9 : v - 273.15;
    if (c < -273.15 - 1e-9) throw new Error("sotto lo zero assoluto");
    return t[to] === "C" ? c : t[to] === "F" ? c * 9 / 5 + 32 : c + 273.15;
  }
  return v * t[from] / t[to];
}

/* ---------- JSON ---------- */
function jsonPos(text, e) { const m = /position (\d+)/.exec(e.message); if (!m || /line \d+/.test(e.message)) return ""; const p = +m[1], before = text.slice(0, p); return " (riga " + (before.split("\n").length) + ", colonna " + (p - before.lastIndexOf("\n")) + ")"; }
function jsonParse(text) { try { return JSON.parse(text); } catch (e) { throw new Error("JSON non valido: " + e.message + jsonPos(text, e)); } }
function sortKeys(v) { if (Array.isArray(v)) return v.map(sortKeys); if (v && typeof v === "object") { const o = {}; Object.keys(v).sort().forEach((k) => { o[k] = sortKeys(v[k]); }); return o; } return v; }
/* CSV (RFC 4180: virgolette, a capo dentro i campi) */
function csvParse(text, sep) {
  sep = sep || (text.split("\n")[0].split(";").length > text.split("\n")[0].split(",").length ? ";" : ",");
  const rows = []; let row = [], f = "", q = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) { if (c === '"' && text[i + 1] === '"') { f += '"'; i++; } else if (c === '"') q = false; else f += c; }
    else if (c === '"' && f === "") q = true;
    else if (c === sep) { row.push(f); f = ""; }
    else if (c === "\n" || c === "\r") { if (c === "\r" && text[i + 1] === "\n") i++; row.push(f); rows.push(row); row = []; f = ""; }
    else f += c;
  }
  if (q) throw new Error("CSV non valido: virgolette non chiuse");
  if (f !== "" || row.length) { row.push(f); rows.push(row); }
  return rows.filter((r) => !(r.length === 1 && r[0] === ""));
}
function csvCell(v) { const s = v == null ? "" : typeof v === "object" ? JSON.stringify(v) : String(v); return /[",\n\r;]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; }
function jsonToCsv(text) {
  const d = jsonParse(text); if (!Array.isArray(d) || !d.every((x) => x && typeof x === "object" && !Array.isArray(x))) throw new Error("Per il CSV serve un elenco di oggetti: [{...}, {...}]");
  const cols = []; d.forEach((o) => Object.keys(o).forEach((k) => { if (!cols.includes(k)) cols.push(k); }));
  return [cols.map(csvCell).join(",")].concat(d.map((o) => cols.map((k) => csvCell(o[k])).join(","))).join("\n");
}
function csvToJson(text) {
  const rows = csvParse(text); if (!rows.length) throw new Error("CSV vuoto");
  const h = rows[0]; return JSON.stringify(rows.slice(1).map((r) => { const o = {}; h.forEach((k, i) => { const v = r[i] == null ? "" : r[i]; o[k] = /^-?\d+(\.\d+)?$/.test(v) && !/^0\d/.test(v) ? Number(v) : v; }); return o; }), null, 2);
}

/* ---------- XML (DOMParser del motore della finestra: non esegue nulla) ---------- */
function xmlParse(text) {
  const doc = new DOMParser().parseFromString(text, "application/xml"), pe = doc.getElementsByTagName("parsererror")[0];
  if (pe) throw new Error("XML non valido: " + pe.textContent.replace(/\s+/g, " ").trim().slice(0, 300));
  return doc;
}
const xmlEsc = (s, attr) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(attr ? /"/g : /$^/, "&quot;");
function xmlFormat(text, indent) {
  const doc = xmlParse(text), pad = indent == null ? "  " : indent, nl = indent === "" ? "" : "\n";
  const out = [];
  const decl = /^\s*<\?xml[^?]*\?>/.exec(text); if (decl) out.push(decl[0].trim());
  const walk = (n, d) => {
    const ind = pad.repeat(d);
    if (n.nodeType === 1) {
      const attrs = Array.from(n.attributes).map((a) => " " + a.name + '="' + xmlEsc(a.value, true) + '"').join("");
      const kids = Array.from(n.childNodes).filter((c) => !(c.nodeType === 3 && !c.nodeValue.trim()));
      if (!kids.length) { out.push(ind + "<" + n.nodeName + attrs + "/>"); return; }
      if (kids.length === 1 && kids[0].nodeType === 3) { out.push(ind + "<" + n.nodeName + attrs + ">" + xmlEsc(kids[0].nodeValue.trim()) + "</" + n.nodeName + ">"); return; }
      out.push(ind + "<" + n.nodeName + attrs + ">"); kids.forEach((c) => walk(c, d + 1)); out.push(ind + "</" + n.nodeName + ">");
    } else if (n.nodeType === 3) out.push(ind + xmlEsc(n.nodeValue.trim()));
    else if (n.nodeType === 4) out.push(ind + "<![CDATA[" + n.nodeValue + "]]>");
    else if (n.nodeType === 8) out.push(ind + "<!--" + n.nodeValue + "-->");
    else if (n.nodeType === 7) out.push(ind + "<?" + n.target + " " + n.data + "?>");
  };
  Array.from(doc.childNodes).forEach((c) => { if (c.nodeType !== 10) walk(c, 0); });
  return out.join(nl);
}

/* ---------- SQL: formattazione (rispetta stringhe e commenti) ---------- */
const SQL_KW = "select from where and or not in is null like between exists join inner left right full outer cross on as group by order having limit offset union all distinct insert into values update set delete create table alter drop index view primary key foreign references default unique check case when then else end asc desc count sum avg min max with returning if begin commit rollback transaction".split(" ");
const SQL_BREAK = ["select", "from", "where", "group by", "order by", "having", "limit", "offset", "union", "union all", "insert into", "values", "update", "set", "delete from", "returning", "inner join", "left join", "right join", "full join", "cross join", "join", "left outer join", "right outer join", "full outer join", "with"];
function sqlTokens(s) {
  const t = []; let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (/\s/.test(c)) { i++; continue; }
    if (c === "-" && s[i + 1] === "-") { const j = s.indexOf("\n", i); const e = j < 0 ? s.length : j; t.push({k: "c", v: s.slice(i, e)}); i = e; continue; }
    if (c === "/" && s[i + 1] === "*") { const j = s.indexOf("*/", i + 2); const e = j < 0 ? s.length : j + 2; t.push({k: "c", v: s.slice(i, e)}); i = e; continue; }
    if (c === "'" || c === '"' || c === "`") { let j = i + 1; while (j < s.length && !(s[j] === c && s[j + 1] !== c)) { if (s[j] === c) j++; j++; } t.push({k: "s", v: s.slice(i, j + 1)}); i = j + 1; continue; }
    const m = /^[A-Za-z_][\w$.]*|^\d+(\.\d+)?|^(<=|>=|<>|!=|\|\||::)|^./.exec(s.slice(i)); t.push({k: /^[A-Za-z_]/.test(m[0]) ? "w" : "p", v: m[0]}); i += m[0].length;
  }
  return t;
}
function sqlFormat(src) {
  const t = sqlTokens(src), out = []; let line = "", depth = 0;
  const flush = () => { if (line.trim()) out.push("  ".repeat(depth) + line.replace(/\s+$/, "")); line = ""; };
  for (let i = 0; i < t.length; i++) {
    const x = t[i]; let v = x.v;
    if (x.k === "w" && SQL_KW.includes(v.toLowerCase())) v = v.toUpperCase();
    if (x.k === "w") {
      const two = (v + " " + (t[i + 1] ? t[i + 1].v : "")).toLowerCase(), three = two + " " + (t[i + 2] ? t[i + 2].v : "").toLowerCase();
      const hit = SQL_BREAK.includes(three) ? 3 : SQL_BREAK.includes(two) ? 2 : SQL_BREAK.includes(v.toLowerCase()) ? 1 : 0;
      if (hit) { flush(); line = t.slice(i, i + hit).map((y) => y.v.toUpperCase()).join(" ") + " "; i += hit - 1; continue; }
      if (v === "AND" || v === "OR") { flush(); line = "  " + v + " "; continue; }
    }
    if (x.k === "c") { flush(); out.push("  ".repeat(depth) + x.v); continue; }
    if (v === ",") { line = line.replace(/\s+$/, "") + ", "; continue; }
    if (v === ";") { line = line.replace(/\s+$/, "") + ";"; flush(); out.push(""); continue; }
    if (v === "(") { line += "("; continue; }
    if (v === ")") { line = line.replace(/\s+$/, "") + ") "; continue; }
    if (v === ".") { line = line.replace(/\s+$/, "") + "."; continue; }
    line += (line.endsWith("(") || line.endsWith(".") ? "" : "") + v + " ";
  }
  flush();
  return out.join("\n").replace(/\n{3,}/g, "\n\n").trim() + "\n";
}
function sqlMinify(src) { return sqlTokens(src).filter((x) => x.k !== "c").map((x) => x.v).join(" ").replace(/\s*([,;()])\s*/g, "$1").replace(/\(/g, "(").trim(); }

/* ---------- testo e codifiche ---------- */
const b64enc = (s) => { const b = new TextEncoder().encode(s); let r = ""; for (let i = 0; i < b.length; i += 8192) r += String.fromCharCode.apply(null, b.subarray(i, i + 8192)); return btoa(r); };
const b64dec = (s) => { const r = atob(s.replace(/\s+/g, "").replace(/-/g, "+").replace(/_/g, "/")); const b = new Uint8Array(r.length); for (let i = 0; i < r.length; i++) b[i] = r.charCodeAt(i); return new TextDecoder("utf-8", {fatal: true}).decode(b); };
const htmlEnc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
const htmlDec = (s) => { const t = document.createElement("textarea"); t.innerHTML = s; return t.value; };
function caseWords(s) { return s.replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2").split(/[^A-Za-z0-9À-ÿ]+/).filter(Boolean).map((w) => w.toLowerCase()); }
const CASES = {
  "camelCase": (w) => w.map((x, i) => (i ? x[0].toUpperCase() + x.slice(1) : x)).join(""), "PascalCase": (w) => w.map((x) => x[0].toUpperCase() + x.slice(1)).join(""),
  "snake_case": (w) => w.join("_"), "kebab-case": (w) => w.join("-"), "COSTANTE": (w) => w.join("_").toUpperCase(), "Parole Separate": (w) => w.map((x) => x[0].toUpperCase() + x.slice(1)).join(" ")
};
async function hashText(algo, s) { const d = await crypto.subtle.digest(algo, new TextEncoder().encode(s)); return Array.from(new Uint8Array(d)).map((x) => x.toString(16).padStart(2, "0")).join(""); }
function uuid4() { if (crypto.randomUUID) return crypto.randomUUID(); const b = crypto.getRandomValues(new Uint8Array(16)); b[6] = (b[6] & 15) | 64; b[8] = (b[8] & 63) | 128; const h = Array.from(b, (x) => x.toString(16).padStart(2, "0")).join(""); return h.slice(0, 8) + "-" + h.slice(8, 12) + "-" + h.slice(12, 16) + "-" + h.slice(16, 20) + "-" + h.slice(20); }

/* ---------- generatore di codice: classe/struttura con campi «nome: tipo» ---------- */
const GEN_TYPES = {
  testo: {python: "str", java: "String", csharp: "string", rust: "String", ts: "string", go: "string", cpp: "std::string"},
  intero: {python: "int", java: "int", csharp: "int", rust: "i64", ts: "number", go: "int", cpp: "int"},
  decimale: {python: "float", java: "double", csharp: "double", rust: "f64", ts: "number", go: "float64", cpp: "double"},
  booleano: {python: "bool", java: "boolean", csharp: "bool", rust: "bool", ts: "boolean", go: "bool", cpp: "bool"}
};
function genFields(spec) {
  return spec.split(/[\n,]+/).map((l) => l.trim()).filter(Boolean).map((l) => {
    const m = /^([A-Za-z_]\w*)\s*(?::\s*(\w+))?$/.exec(l); if (!m) throw new Error("Campo non valido: «" + l + "» (scrivi nome: tipo, es. eta: intero)");
    const ty = (m[2] || "testo").toLowerCase(); if (!GEN_TYPES[ty]) throw new Error("Tipo sconosciuto «" + m[2] + "»: usa testo, intero, decimale o booleano");
    return {n: m[1], t: ty};
  });
}
function genClass(lang, name, spec) {
  if (!/^[A-Za-z_]\w*$/.test(name)) throw new Error("Nome della classe non valido");
  const f = genFields(spec), T = (x) => GEN_TYPES[x.t][lang], cap = (s) => s[0].toUpperCase() + s.slice(1);
  const snake = (s) => caseWords(s).join("_");
  switch (lang) {
    case "python": return "from dataclasses import dataclass\n\n\n@dataclass\nclass " + name + ":\n" + (f.length ? f.map((x) => "    " + snake(x.n) + ": " + T(x)).join("\n") : "    pass") + "\n";
    case "java": return "public class " + name + " {\n" + f.map((x) => "    private " + T(x) + " " + x.n + ";").join("\n") + "\n\n    public " + name + "(" + f.map((x) => T(x) + " " + x.n).join(", ") + ") {\n" + f.map((x) => "        this." + x.n + " = " + x.n + ";").join("\n") + "\n    }\n" + f.map((x) => "\n    public " + T(x) + " " + (x.t === "booleano" ? "is" : "get") + cap(x.n) + "() {\n        return " + x.n + ";\n    }\n\n    public void set" + cap(x.n) + "(" + T(x) + " " + x.n + ") {\n        this." + x.n + " = " + x.n + ";\n    }").join("\n") + "\n}\n";
    case "csharp": return "public class " + name + "\n{\n" + f.map((x) => "    public " + T(x) + " " + cap(x.n) + " { get; set; }" + (x.t === "testo" ? " = \"\";" : "")).join("\n") + "\n}\n";
    case "rust": return "#[derive(Debug, Clone, PartialEq)]\npub struct " + name + " {\n" + f.map((x) => "    pub " + snake(x.n) + ": " + T(x) + ",").join("\n") + "\n}\n";
    case "ts": return "export interface " + name + " {\n" + f.map((x) => "  " + x.n + ": " + T(x) + ";").join("\n") + "\n}\n";
    case "go": return "type " + name + " struct {\n" + f.map((x) => "\t" + cap(x.n) + " " + T(x) + " `json:\"" + x.n + "\"`").join("\n") + "\n}\n";
    case "cpp": return "#include <string>\n\nstruct " + name + " {\n" + f.map((x) => "    " + T(x) + " " + x.n + (x.t === "testo" ? "" : x.t === "booleano" ? " = false" : " = 0") + ";").join("\n") + "\n};\n";
  }
  throw new Error("linguaggio non previsto");
}

/* ---------- riferimenti rapidi ---------- */
const QUICKREF = {
  "Python": "Variabili: x = 5   nome = \"Ana\"   lista = [1, 2]   diz = {\"a\": 1}\nCondizioni: if x > 0:  ...  elif x == 0:  ...  else:  ...\nCicli: for i in range(10):   for x in lista:   while cond:\nFunzioni: def somma(a, b=0):\n    return a + b\nClassi: class Cane:\n    def __init__(self, nome): self.nome = nome\nInput/output: s = input(\"Nome? \")   print(f\"Ciao {s}\")\nFile: with open(\"f.txt\", encoding=\"utf-8\") as f: testo = f.read()\nEccezioni: try: ... except ValueError as e: ... finally: ...\nListe: lista.append(x)  len(lista)  sorted(lista)  [x*2 for x in lista]",
  "JavaScript": "Variabili: let x = 5; const PI = 3.14;\nCondizioni: if (x > 0) {...} else if (x === 0) {...} else {...}\nCicli: for (let i = 0; i < 10; i++) {}   for (const x of lista) {}\nFunzioni: function somma(a, b = 0) { return a + b; }   const f = (a) => a * 2;\nOggetti: const p = {nome: \"Ana\", eta: 30}; p.nome\nArray: lista.push(x); lista.map(x => x*2); lista.filter(x => x > 0)\nTesto: `Ciao ${nome}`   s.split(\",\")   s.includes(\"a\")\nAsincrono: const r = await fetch(url); const j = await r.json();\nConfronto: usa === e !== (non == e !=)",
  "C": "Programma: #include <stdio.h>\nint main(void) { printf(\"Ciao\\n\"); return 0; }\nTipi: int, double, char, char s[50]\nInput: scanf(\"%d\", &n);   Output: printf(\"%d %.2f %s\\n\", n, x, s);\nCondizioni: if (x > 0) {...} else {...}   switch (n) { case 1: ...; break; }\nCicli: for (int i = 0; i < n; i++) {}   while (c) {}\nFunzioni: int somma(int a, int b) { return a + b; }\nPuntatori: int *p = &x;  *p = 5;\nMemoria: int *v = malloc(n * sizeof *v); ... free(v);\nStringhe: strlen(s)  strcmp(a, b) == 0  strncpy(d, s, sizeof d - 1)",
  "Rust": "Variabili: let x = 5; let mut y = 0;\nFunzioni: fn somma(a: i32, b: i32) -> i32 { a + b }\nCondizioni: if x > 0 {...} else {...}   match n { 1 => ..., _ => ... }\nCicli: for i in 0..10 {}   while cond {}   loop { break; }\nVettori: let mut v = vec![1, 2]; v.push(3); v.len()\nTesto: let s = String::from(\"ciao\"); format!(\"{} {}\", a, b)\nStruct: struct P { x: i32 }   impl P { fn new() -> Self { P { x: 0 } } }\nErrori: fn f() -> Result<i32, String> { ... }   valore?   .unwrap_or(0)\nOption: Some(x) / None   if let Some(v) = opz {...}",
  "Git": "git status — cosa è cambiato\ngit add file — mette in stage   git add -A — tutto\ngit commit -m \"messaggio\" — salva le modifiche\ngit log --oneline — cronologia\ngit diff — differenze non in stage\ngit branch nome — nuovo ramo   git switch nome — cambia ramo\ngit merge ramo — unisce   git pull — scarica e unisce   git push — invia\ngit stash — mette da parte   git stash pop — riprende\ngit restore file — annulla le modifiche (attenzione: si perdono)",
  "Espressioni regolari": ".  un carattere qualsiasi     \\d  cifra     \\w  lettera/cifra/_     \\s  spazio\n*  0 o più   +  1 o più   ?  0 o 1   {2,5}  da 2 a 5\n^  inizio riga   $  fine riga   \\b  confine di parola\n[abc]  uno tra a b c   [^0-9]  tutto tranne cifre\n(gruppo)  cattura → $1 nella sostituzione   a|b  a oppure b\nEsempi: ^\\d{5}$ (CAP)   \\b[A-Z][a-z]+\\b (parola con maiuscola)   [\\w.+-]+@[\\w-]+\\.[\\w.]+ (email semplice)",
  "SQL": "SELECT colonne FROM tabella WHERE cond ORDER BY col DESC LIMIT 10;\nINSERT INTO t (a, b) VALUES (1, 'x');\nUPDATE t SET a = 2 WHERE id = 5;   (senza WHERE cambia TUTTE le righe!)\nDELETE FROM t WHERE id = 5;   (senza WHERE cancella TUTTO!)\nJOIN: SELECT * FROM a JOIN b ON a.id = b.a_id;\nRaggruppare: SELECT citta, COUNT(*) FROM p GROUP BY citta HAVING COUNT(*) > 2;\nTabelle: CREATE TABLE p (id INTEGER PRIMARY KEY, nome TEXT NOT NULL);"
};

/* ---------- finestra «Strumenti» ---------- */
const TOOLS2 = ["Calcolatrice", "Unità", "JSON", "XML", "SQL", "Testo e codifiche", "Generatore di codice", "Riferimenti rapidi"];
let TOOL2_LAST = "Calcolatrice";
/* «Prendi dall'editor» ricorda da dove ha preso il testo: «Inserisci» lo rimette al suo posto
   (se nel frattempo non è cambiato), altrimenti inserisce al cursore */
let TOOL_SRC = null;
function editorText() {
  const a = edTa(); if (!a) return "";
  const s = a.selectionStart !== a.selectionEnd ? a.selectionStart : 0, e = a.selectionStart !== a.selectionEnd ? a.selectionEnd : a.value.length;
  TOOL_SRC = {tab: curTab(), s, e, text: a.value.slice(s, e)};
  return TOOL_SRC.text;
}
function toEditor(text) {
  const a = edTa(); if (!a) { toast("Apri un file per inserire il risultato."); return; }
  if (curTab() && curTab().vmap) { foldGuard(); return; }
  const src = TOOL_SRC;
  if (src && src.tab === curTab() && a.value.slice(src.s, src.e) === src.text) {
    replaceRange(a, src.s, src.e, text); TOOL_SRC = {tab: src.tab, s: src.s, e: src.s + text.length, text};
    toast("Sostituito il testo preso dall'editor (Ctrl+Z annulla).");
  } else { replaceRange(a, a.selectionStart, a.selectionEnd, text); toast("Inserito al cursore (Ctrl+Z annulla)."); }
}
async function toolsDialog(which) {
  if (which) TOOL2_LAST = which;
  const tabsRow = el("div", {className: "row", style: "flex-wrap:wrap;gap:4px"}), body = el("div", {style: "margin-top:8px"});
  const draw = () => { tabsRow.textContent = ""; TOOLS2.forEach((n) => tabsRow.appendChild(el("button", {className: "btn sm" + (n === TOOL2_LAST ? " primary" : ""), textContent: n, onclick: () => { TOOL2_LAST = n; draw(); }}))); body.textContent = ""; TOOL_UI[TOOL2_LAST](body); };
  draw();
  await dialog("Strumenti", [tabsRow, body], [{label: "Chiudi", value: null}], {wide: true});
}
/* blocco ingresso → pulsanti → uscita, con «Prendi dall'editor», «Copia», «Inserisci nell'editor» */
function ioBlock(b, ph, actions, note) {
  const inp = el("textarea", {placeholder: ph, spellcheck: false, style: "width:100%;min-height:120px;font-family:Consolas,monospace;font-size:12.5px"});
  const out = el("textarea", {readOnly: true, spellcheck: false, style: "width:100%;min-height:120px;font-family:Consolas,monospace;font-size:12.5px"});
  const msg = el("div", {className: "note"});
  const set = (t, isErr) => { if (isErr) { out.value = ""; msg.textContent = t; msg.style.color = "var(--err2)"; } else { out.value = t; msg.textContent = ""; msg.style.color = ""; } };
  b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn sm", textContent: "Prendi dall'editor", title: "Il testo selezionato, o tutto il file", onclick: () => { inp.value = editorText(); }})]));
  b.appendChild(inp);
  const row = el("div", {className: "row", style: "flex-wrap:wrap;gap:4px;margin:6px 0"});
  actions.forEach(([label, fn]) => row.appendChild(el("button", {className: "btn sm", textContent: label, onclick: async () => { try { set(await fn(inp.value), false); } catch (e) { set(e.message, true); } }})));
  b.appendChild(row); b.appendChild(out); b.appendChild(msg);
  b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn sm", textContent: "Copia", onclick: async () => { try { await navigator.clipboard.writeText(out.value); toast("Copiato."); } catch (e) { out.select(); toast("Seleziona e premi Ctrl+C."); } }}), el("button", {className: "btn sm", textContent: "Inserisci nell'editor", onclick: () => { if (out.value) toEditor(out.value); }})]));
  if (note) b.appendChild(el("div", {className: "note", textContent: note}));
  return {inp, out};
}
const TOOL_UI = {
  "Calcolatrice": (b) => {
    const inp = txt("Espressione, es. (3 + 4) * 2^3, sqrt(2), 0xFF + 1, 5!"), out = el("pre", {style: "white-space:pre-wrap;font-size:14px"}), hist = el("div", {className: "plist", style: "max-height:160px;overflow:auto"});
    const go = () => { try { const v = calcEval(inp.value); out.textContent = "= " + calcFormat(v); out.style.color = ""; hist.prepend(el("div", {onclick: () => { inp.value = String(v); }}, [el("span", {textContent: inp.value + " = " + calcFormat(v).split("\n")[0]})])); } catch (e) { out.textContent = e.message; out.style.color = "var(--err2)"; } };
    inp.onkeydown = (e) => { if (e.key === "Enter") go(); };
    b.appendChild(inp); b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn sm primary", textContent: "Calcola (Invio)", onclick: go}), el("button", {className: "btn sm", textContent: "Inserisci il risultato", onclick: () => { try { toEditor(String(calcEval(inp.value))); } catch (e) { toast(e.message); } }})]));
    b.appendChild(out); b.appendChild(hist);
    b.appendChild(el("div", {className: "note", textContent: "Operazioni: + − * / % ^ (potenza) ! (fattoriale), parentesi. Funzioni: sqrt abs sin cos tan asin acos atan ln log log2 exp round floor ceil. Costanti: pi, e. Numeri: 0x… esadecimali, 0b… binari, 0o… ottali; la virgola vale come punto. Angoli in radianti."}));
    setTimeout(() => inp.focus(), 0);
  },
  "Unità": (b) => {
    const cat = el("select", {}, Object.keys(UNITS).map((c) => el("option", {value: c, textContent: c}))), v = txt("Valore", "1"), from = el("select"), to = el("select"), out = el("pre", {style: "font-size:14px"});
    const fill = () => { const ks = Object.keys(UNITS[cat.value]); from.textContent = ""; to.textContent = ""; ks.forEach((k) => { from.appendChild(el("option", {value: k, textContent: k})); to.appendChild(el("option", {value: k, textContent: k})); }); to.selectedIndex = Math.min(1, ks.length - 1); calc(); };
    const calc = () => { try { const x = calcEval(v.value || "0"), r = unitConvert(cat.value, from.value, to.value, x); out.textContent = v.value + " " + from.value + " = " + (+r.toPrecision(12)) + " " + to.value; out.style.color = ""; } catch (e) { out.textContent = e.message; out.style.color = "var(--err2)"; } };
    cat.onchange = fill; [v].forEach((x) => { x.oninput = calc; }); from.onchange = calc; to.onchange = calc;
    b.appendChild(labelOf("Categoria ", cat)); b.appendChild(labelOf("Valore ", v)); b.appendChild(el("div", {className: "row"}, [labelOf("Da ", from), labelOf("A ", to)])); b.appendChild(out);
    b.appendChild(el("div", {className: "note", textContent: "Il valore può essere un'espressione (es. 3*12). Dati: KB/MB/GB = potenze di 1000, KiB/MiB/GiB = potenze di 1024."}));
    fill();
  },
  "JSON": (b) => ioBlock(b, "Incolla qui il JSON (o il CSV per «CSV → JSON»)", [
    ["Controlla", (t) => { jsonParse(t); return "JSON valido ✓"; }], ["Formatta (2 spazi)", (t) => JSON.stringify(jsonParse(t), null, 2)], ["Formatta (4 spazi)", (t) => JSON.stringify(jsonParse(t), null, 4)],
    ["Compatta", (t) => JSON.stringify(jsonParse(t))], ["Ordina le chiavi", (t) => JSON.stringify(sortKeys(jsonParse(t)), null, 2)], ["JSON → CSV", jsonToCsv], ["CSV → JSON", csvToJson]
  ], "Gli errori indicano riga e colonna. Il CSV usa la virgola (o il punto e virgola, riconosciuto da solo)."),
  "XML": (b) => ioBlock(b, "Incolla qui l'XML", [["Controlla", (t) => { xmlParse(t); return "XML ben formato ✓"; }], ["Formatta", (t) => xmlFormat(t, "  ")], ["Formatta (tab)", (t) => xmlFormat(t, "\t")], ["Compatta", (t) => xmlFormat(t, "")]],
    "Controlla che l'XML sia ben formato (tag chiusi, attributi tra virgolette). Non valida contro uno schema XSD."),
  "SQL": (b) => ioBlock(b, "Incolla qui la query SQL", [["Formatta", sqlFormat], ["Compatta su una riga", sqlMinify], ["Parole chiave MAIUSCOLE", (t) => sqlTokens(t).length ? t.replace(/[A-Za-z_]\w*|'(?:[^']|'')*'|"[^"]*"|--[^\n]*|\/\*[\s\S]*?\*\//g, (w) => (/^[A-Za-z_]/.test(w) && SQL_KW.includes(w.toLowerCase()) ? w.toUpperCase() : w)) : t],
    ["Testo → stringa SQL", (t) => "'" + t.replace(/'/g, "''") + "'"]], "La formattazione non cambia il significato: stringhe e commenti restano uguali. Non esegue la query."),
  "Testo e codifiche": (b) => {
    const r = ioBlock(b, "Testo", [["Base64 →", (t) => b64enc(t)], ["← Base64", (t) => { try { return b64dec(t); } catch (e) { throw new Error("Base64 non valido o non è testo UTF-8"); } }], ["URL →", encodeURIComponent], ["← URL", (t) => { try { return decodeURIComponent(t); } catch (e) { throw new Error("Codifica URL non valida"); } }],
      ["HTML →", htmlEnc], ["← HTML", htmlDec], ["SHA-256", (t) => hashText("SHA-256", t)], ["SHA-1", (t) => hashText("SHA-1", t)], ["SHA-512", (t) => hashText("SHA-512", t)],
      ["Conta", (t) => t.length + " caratteri · " + new TextEncoder().encode(t).length + " byte UTF-8 · " + (t.match(/\S+/g) || []).length + " parole · " + (t ? t.split("\n").length : 0) + " righe"]].concat(Object.keys(CASES).map((k) => [k, (t) => t.split("\n").map((l) => { const w = caseWords(l); return w.length ? CASES[k](w) : l; }).join("\n")])), "SHA-1 è ormai debole per la sicurezza: per le password e le firme usa SHA-256 o meglio.");
    b.appendChild(el("div", {className: "grp", textContent: "Generatori", style: "margin-top:8px"}));
    const tsIn = txt("Data/ora o timestamp (vuoto = adesso)");
    b.appendChild(el("div", {className: "row", style: "flex-wrap:wrap;gap:4px"}, [el("button", {className: "btn sm", textContent: "UUID v4", onclick: () => { r.out.value = uuid4(); }}),
      el("button", {className: "btn sm", textContent: "5 UUID", onclick: () => { r.out.value = Array.from({length: 5}, uuid4).join("\n"); }}),
      tsIn, el("button", {className: "btn sm", textContent: "Timestamp ↔ data", onclick: () => {
        const v = tsIn.value.trim(); let d;
        if (!v) d = new Date(); else if (/^\d{9,13}$/.test(v)) d = new Date(v.length > 11 ? +v : +v * 1000); else d = new Date(v);
        r.out.value = isNaN(d) ? "Data non riconosciuta (es. 2026-12-05 21:30 oppure 1765000000)" : "Locale: " + d.toLocaleString("it-IT") + "\nISO 8601 (UTC): " + d.toISOString() + "\nTimestamp Unix: " + Math.floor(d / 1000) + "\nMillisecondi: " + d.getTime();
      }})]));
  },
  "Generatore di codice": (b) => {
    const lang = el("select", {}, [["python", "Python (dataclass)"], ["java", "Java (classe con get/set)"], ["csharp", "C# (classe con proprietà)"], ["rust", "Rust (struct)"], ["ts", "TypeScript (interface)"], ["go", "Go (struct con tag JSON)"], ["cpp", "C++ (struct)"]].map(([v, l]) => el("option", {value: v, textContent: l})));
    const name = txt("Nome, es. Persona", "Persona"), spec = el("textarea", {spellcheck: false, style: "width:100%;min-height:90px;font-family:Consolas,monospace", value: "nome: testo\neta: intero\naltezza: decimale\nattivo: booleano"});
    const out = el("textarea", {readOnly: true, style: "width:100%;min-height:180px;font-family:Consolas,monospace;font-size:12.5px"}), msg = el("div", {className: "note"});
    const go = () => { try { out.value = genClass(lang.value, name.value.trim(), spec.value); msg.textContent = ""; } catch (e) { out.value = ""; msg.textContent = e.message; msg.style.color = "var(--err2)"; } };
    lang.onchange = go; name.oninput = go; spec.oninput = go;
    b.appendChild(el("div", {className: "row"}, [labelOf("Linguaggio ", lang), labelOf("Nome ", name)]));
    b.appendChild(el("div", {className: "note", textContent: "Un campo per riga: nome: tipo — tipi: testo, intero, decimale, booleano."})); b.appendChild(spec); b.appendChild(out); b.appendChild(msg);
    b.appendChild(el("div", {className: "row"}, [el("button", {className: "btn sm", textContent: "Copia", onclick: async () => { try { await navigator.clipboard.writeText(out.value); toast("Copiato."); } catch (e) { out.select(); } }}), el("button", {className: "btn sm", textContent: "Inserisci nell'editor", onclick: () => { if (out.value) toEditor(out.value); }})]));
    go();
  },
  "Riferimenti rapidi": (b) => {
    const sel = el("select", {}, Object.keys(QUICKREF).map((k) => el("option", {value: k, textContent: k}))), pre = el("pre", {style: "white-space:pre-wrap;font-size:12.5px;max-height:50vh;overflow:auto"});
    const t = curTab(), guess = t && {py: "Python", js: "JavaScript", ts: "JavaScript", c: "C", h: "C", rs: "Rust", sql: "SQL"}[t.ext]; if (guess) sel.value = guess;
    const show = () => { pre.textContent = QUICKREF[sel.value]; }; sel.onchange = show; show();
    b.appendChild(labelOf("Argomento ", sel)); b.appendChild(pre);
    b.appendChild(el("div", {className: "note", textContent: "Promemoria brevi. Per ogni linguaggio la Scheda del Catalogo dice anche come eseguirlo e quali strumenti servono."}));
  }
};
