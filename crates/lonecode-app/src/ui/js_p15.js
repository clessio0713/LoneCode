/* ===================== Punto 15: Correttore intelligente =====================
   Controlli fatti da LoneCode (checker.rs) mentre scrivi, senza compilatori né rete: i risultati vanno
   nel pannello Problemi (origine «Correttore») e sottolineati nell'editor. Ogni avviso spiega il perché;
   le correzioni si applicano solo con anteprima e conferma (Ctrl+Z annulla). */
const SMART = {timer: 0, seq: 0};
const smartOn = () => !SET().smartOff;
const SMART_EXT = /\.(py|pyw|c|h|cpp|cc|cxx|hpp|hh|java|cs|js|mjs|cjs|jsx|ts|tsx|go|rs|kt|kts|swift|php|dart|scala|rb|lua)$/i;

async function smartCheck(t, show) {
  if (!t || !t.path) { if (show) toast("Salva il file con un nome: il correttore guarda l'estensione per capire il linguaggio."); return null; }
  if (!SMART_EXT.test(t.path)) { if (show) toast("Il correttore conosce Python, C, C++, Java, C#, JavaScript/TypeScript, Go, Rust, Kotlin, PHP, Ruby e Lua."); probSet("Correttore", t.path, []); return null; }
  const n = ++SMART.seq, text = t.text;
  let items; try { items = await callJ("smart_check", {name: baseName(t.path), text}); } catch (e) { if (show) showMsg(e.message); return null; }
  if (n !== SMART.seq || t.text !== text) return null;   // nel frattempo hai scritto ancora: arriva il controllo successivo
  probSet("Correttore", t.path, items.map((f) => ({path: t.path, line: f.line, col: f.col, level: f.level, msg: f.msg, why: f.why, fix: f.fix, code: f.code})));
  if (show) {
    showRight(true, "prob");
    toast(items.length ? items.length + (items.length === 1 ? " segnalazione" : " segnalazioni") + " del correttore: pannello Problemi." : "Il correttore non trova problemi in " + baseName(t.path) + ".");
  }
  return items;
}
/* chiamata dopo ogni modifica: controlla dopo una breve pausa */
function smartEdited(t) {
  if (!smartOn() || !t || !t.path) return;
  clearTimeout(SMART.timer);
  SMART.timer = setTimeout(() => { if (t === curTab()) smartCheck(t, false); }, 700);
}
const smartItems = (t) => PROB.extra.filter((p) => p.src === "Correttore" && t && samePath(p.path, t.path));

/* applica una o più correzioni (righe da sostituire), con anteprima */
async function smartApply(path, fixes, title, note) {
  const t = tabs.find((x) => samePath(x.path, path)); if (!t) { toast("Apri il file da correggere."); return false; }
  const lines = t.text.split("\n"), used = new Set(); let stale = 0, skipped = 0, done = 0;
  for (const f of fixes) {
    if (f.edits.some((e) => used.has(e.line))) { skipped++; continue; }
    if (f.edits.some((e) => lines[e.line - 1] == null || lines[e.line - 1].replace(/\r$/, "") !== e.old)) { stale++; continue; }
    f.edits.forEach((e) => {
      used.add(e.line);
      const cr = lines[e.line - 1].endsWith("\r") ? "\r" : "";
      lines[e.line - 1] = e.new == null ? null : e.new.split("\n").join(cr + "\n") + cr;
    });
    done++;
  }
  if (!done) { toast(stale ? "Il testo è cambiato dopo il controllo: lo rifaccio, poi riprova." : "Niente da correggere."); smartCheck(t, false); return false; }
  const extra = (skipped ? " " + skipped + " correzioni toccano le stesse righe: le vedrai dopo, al prossimo controllo." : "") + (stale ? " " + stale + " non corrispondono più al testo e sono state lasciate." : "");
  const ok = await applyEdit(t, lines.filter((l) => l !== null).join("\n"), title || "Correzione", (note || "") + extra);
  smartCheck(t, false);
  return ok;
}
async function smartFixAll() {
  const t = curTab(); if (!t) { toast("Apri un file."); return; }
  await smartCheck(t, false);
  const fx = smartItems(t).filter((p) => p.fix && p.fix.safe);
  if (!fx.length) { toast("Nessuna correzione sicura da applicare" + (smartItems(t).length ? ": le altre segnalazioni vanno guardate una per una nel pannello Problemi." : ".")); return; }
  await smartApply(t.path, fx.map((p) => p.fix), "Correggi tutto (" + fx.length + " correzioni sicure)", "Solo le correzioni che non cambiano quello che volevi scrivere: «:» e «;» mancanti, virgolette, refusi, include… Controlla l'anteprima.");
}
async function smartWhy(p) {
  const kids = [el("p", {}, [el("b", {textContent: p.msg})]), el("p", {textContent: p.why}), el("div", {className: "note", textContent: baseName(p.path) + ", riga " + p.line + (p.col ? ", colonna " + p.col : "") + " · " + (p.level === "error" ? "errore" : p.level === "warning" ? "avviso" : "suggerimento")})];
  if (p.fix) kids.push(el("div", {className: "note", textContent: "Correzione proposta: " + p.fix.label + (p.fix.safe ? "" : " (controlla che sia quello che volevi)")}));
  const v = await dialog("Correttore", kids, [{label: "Chiudi", value: null}, {label: "Vai alla riga", value: "go"}].concat(p.fix ? [{label: "Correggi…", cls: "primary", value: "fix"}] : []), {wide: true});
  if (v === "go") openProblem(p); else if (v === "fix") smartApply(p.path, [p.fix], p.fix.label, p.why);
}
/* correzioni del correttore per la riga del cursore (Ctrl+.) */
function smartQuickActions(t) {
  if (!t || !t.ta) return [];
  const line = t.ta.value.slice(0, t.ta.selectionStart).split("\n").length;
  const acts = smartItems(t).filter((p) => p.fix && p.line === line).map((p) => ["Correttore: " + p.fix.label + " — " + p.msg, () => smartApply(t.path, [p.fix], p.fix.label, p.why)]);
  if (smartItems(t).some((p) => p.fix && p.fix.safe)) acts.push(["Correttore: correggi tutto (solo correzioni sicure)", smartFixAll]);
  return acts;
}
function smartToggle() { setSetting("smartOff", smartOn()); toast(smartOn() ? "Correttore mentre scrivi: acceso." : "Correttore mentre scrivi: spento (resta «Controlla il file»)."); if (!smartOn()) { const t = curTab(); if (t) probSet("Correttore", t.path, []); } else smartEdited(curTab()); }

/* ---------- punto 19: file riservati ---------- */
const SENSITIVE_RE = /(^|[\\/])(\.env(\.(?!example$|sample$|template$|dist$)[^\\/]+)?|id_(rsa|dsa|ecdsa|ed25519)|credentials(\.json)?|service-account\.json|\.htpasswd|\.pgpass|[._]netrc|\.pypirc|\.git-credentials|secrets\.(json|ya?ml)|terraform\.tfstate|wp-config\.php|[^\\/]+\.(pem|key|p12|pfx|jks|keystore|ppk|kdbx?))$/i;
const SENS_TOLD = new Set();
function sensitiveNotice(t) {
  if (!t || !t.path || !SENSITIVE_RE.test(t.path) || SENS_TOLD.has(t.path)) return;
  SENS_TOLD.add(t.path);
  toast("«" + baseName(t.path) + "» contiene di solito password o chiavi: LoneCode non ne tiene copie nella cronologia né nelle bozze, e non va messo in Git.", "", null, 9000);
}
