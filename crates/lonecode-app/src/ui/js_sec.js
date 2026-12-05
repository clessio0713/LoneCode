/* ---------- Sicurezza: 5 aree nella stessa scheda (nessuna seconda sezione) ---------- */
const SEC = {area: "scan", last: null, hideReviewed: false, dir: ""};
const SEC_AREAS = [["scan", "Scansione progetto"], ["deps", "Dipendenze"], ["sandbox", "Sandbox"], ["files", "Controllo file"], ["log", "Registro sicurezza"], ["self", "LoneCode"]];
const SEV_IT = {Critical: "Critica", High: "Alta", Medium: "Media", Low: "Bassa", Info: "Info"};
function secOut() { const o = $("out"); o.textContent = ""; o.classList.add("secout"); return o; }
function formScan(f) {
  const seg = el("div", {className: "seg"});
  SEC_AREAS.forEach(([id, label]) => seg.appendChild(el("button", {className: "btn sm" + (SEC.area === id ? " on" : ""), textContent: label, onclick: () => { SEC.area = id; buildForm(); }})));
  f.appendChild(seg);
  const dirIn = txt("(cartella aperta)", SEC.dir || cwd);
  const dirOf = () => (dirIn.value.trim() || cwd);
  const needDir = () => { if (!dirOf()) { showOut("Imposta prima una cartella di lavoro.", true); return false; } SEC.dir = dirIn.value.trim(); return true; };
  const scanBtn = (label, area, primary) => el("button", {className: "btn" + (primary ? " primary" : ""), textContent: label, onclick: () => needDir() && secScan(dirOf(), area)});
  if (SEC.area === "scan") {
    f.appendChild(labelOf("Cartella da controllare", dirIn));
    f.appendChild(scanBtn("Scansione completa", "all", true));
    f.appendChild(el("div", {className: "row"}, [scanBtn("Solo credenziali", "secrets"), scanBtn("Solo codice", "code")]));
    f.appendChild(el("div", {className: "note", textContent: "Cerca credenziali esposte (valori sempre oscurati), vulnerabilità nel codice con regole per linguaggio, problemi di dipendenze e di file. Tutto in locale: nulla viene inviato e nessun file viene modificato."}));
  } else if (SEC.area === "deps") {
    f.appendChild(labelOf("Cartella del progetto", dirIn));
    f.appendChild(scanBtn("Controlla dipendenze", "deps", true));
    f.appendChild(el("div", {className: "note", textContent: "Legge Cargo.toml/Cargo.lock, package.json/package-lock.json, requirements.txt, pyproject.toml: versioni non fissate, sorgenti git/URL, indici non sicuri, incoerenze. Le vulnerabilità note richiedono il database aggiornato: dopo il controllo puoi avviare lo strumento ufficiale (usa la rete, solo se lo chiedi)."}));
  } else if (SEC.area === "files") {
    f.appendChild(labelOf("Cartella del progetto", dirIn));
    f.appendChild(scanBtn("Controlla file", "files", true));
    f.appendChild(el("div", {className: "note", textContent: "File .env, chiavi, database di password, file temporanei, eseguibili inattesi; se la cartella è un repository Git, anche file sensibili tracciati o non esclusi dal .gitignore. Non cancella né sposta nulla."}));
  } else if (SEC.area === "sandbox") {
    f.appendChild(el("button", {className: "btn primary", textContent: "Aggiorna stato", onclick: secSandbox}));
    f.appendChild(el("div", {className: "note", textContent: "Mostra quali protezioni sono davvero attive quando esegui un programma e quali non esistono su questo sistema."}));
    secSandbox();
  } else if (SEC.area === "self") {
    f.appendChild(el("button", {className: "btn primary", textContent: "Verifica la sicurezza di LoneCode", onclick: secSelf}));
    f.appendChild(el("div", {className: "note", textContent: "Controlla LoneCode stesso su questo computer: server locale, accesso, cartella delle impostazioni, password o token salvati per sbaglio, copie di file riservati, cartelle temporanee, rete. Non cambia nulla senza la tua conferma."}));
    secSelf();
  } else {
    f.appendChild(el("button", {className: "btn primary", textContent: "Aggiorna registro", onclick: secLog}));
    f.appendChild(el("div", {className: "note", textContent: "Eventi registrati solo su questo PC (scansioni, problemi trovati, esaminati, controlli delle dipendenze, errori). Le credenziali vengono oscurate e i percorsi completi non vengono salvati. Nessuna telemetria."}));
    secLog();
  }
}
async function secScan(dir, area) {
  const o = secOut(); o.appendChild(el("div", {className: "pv", textContent: "Scansione in corso…"}));
  try {
    let r;
    try { r = await callJ("sec_scan", {dir, area}); }
    catch (e) { if (!isBig(e.message)) throw e; if (!(await askBig(e.message))) { showOut("Scansione annullata.", false); return; } r = await callJ("sec_scan", {dir, area, confirm_big: "1"}); }
    SEC.last = {dir, area, r}; secRender();
    setMsg("Scansione completata: " + r.issues.length + " segnalazioni.");
  } catch (e) { showOut(e.message, true); }
}
function secRender() {
  if (!SEC.last) return;
  const {dir, area, r} = SEC.last, o = secOut(), s = r.score;
  if (area === "all") {
    const box = el("div", {className: "secscore"});
    box.appendChild(el("div", {className: "big", textContent: s.value + "/100" + (s.partial ? " (parziale)" : "")}));
    box.appendChild(el("div", {}, [
      el("span", {className: "sev sev-Critical", textContent: "Critiche " + s.critical}), el("span", {className: "sev sev-High", textContent: "Alte " + s.high}),
      el("span", {className: "sev sev-Medium", textContent: "Medie " + s.medium}), el("span", {className: "sev sev-Low", textContent: "Basse " + s.low}), el("span", {className: "sev sev-Info", textContent: "Info " + s.info})]));
    box.appendChild(el("div", {className: "pv", textContent: "Controlli superati: " + s.passed + " · con problemi: " + s.failed + " · non verificati: " + s.notverified}));
    box.appendChild(el("details", {}, [el("summary", {textContent: "Come è calcolato"}), el("div", {className: "pv", textContent: r.explanation})]));
    o.appendChild(box);
  }
  o.appendChild(el("div", {className: "grp", textContent: "Controlli eseguiti" + (r.cut ? " (cartella molto grande: controllati i primi " + r.files + " file)" : " su " + r.files + " file")}));
  r.checks.forEach((c) => o.appendChild(el("div", {className: "row2"}, [el("span", {className: "ck ck-" + c.state, textContent: c.state === "passed" ? "✓" : c.state === "failed" ? "✗" : "?"}), el("span", {textContent: c.name}), el("span", {className: "pv", textContent: "— " + c.note})])));
  if (area === "deps" || area === "all") {
    r.ecosystems.forEach((e) => {
      const tool = {rust: "cargo audit", node: "npm audit", python: "pip-audit"}[e.eco];
      o.appendChild(el("div", {className: "row2"}, [el("span", {textContent: "Vulnerabilità note (" + e.eco + ", " + e.dir + "):"}),
        el("button", {className: "btn sm", textContent: "Controlla con " + tool + "…", onclick: () => secAuditTool(dir, e.dir, e.eco, tool)})]));
    });
  }
  const hideL = el("label", {className: "chk"}, [el("input", {type: "checkbox", checked: SEC.hideReviewed, onchange: (ev) => { SEC.hideReviewed = ev.target.checked; secRender(); }}), "Nascondi i problemi già esaminati"]);
  o.appendChild(el("div", {className: "grp", textContent: r.issues.length ? r.issues.length + " segnalazioni" : "Nessun problema trovato dai controlli eseguiti."}));
  if (r.issues.length) o.appendChild(hideL);
  r.issues.filter((i) => !(SEC.hideReviewed && i.reviewed)).slice(0, 400).forEach((i) => o.appendChild(secIssue(i)));
  if (r.issues.length > 400) o.appendChild(el("div", {className: "pv", textContent: "Mostrate le prime 400 segnalazioni (ordinate per gravità)."}));
}
function secIssue(i) {
  const where = i.file + (i.line ? ":" + i.line : "");
  const card = el("div", {className: "secissue" + (i.reviewed ? " reviewed" : "")});
  card.appendChild(el("div", {className: "row2"}, [
    el("span", {className: "sev sev-" + i.severity, textContent: SEV_IT[i.severity] || i.severity}),
    el("span", {className: "pv", textContent: i.confirmed ? "confermato" : "da verificare"}),
    el("b", {textContent: i.title}),
  ]));
  card.appendChild(el("div", {className: "row2"}, [el("span", {className: "path", title: "Apri il file in questo punto", textContent: where, onclick: () => i.abs && openFile(i.abs, i.line || 1)})]));
  if (i.preview) card.appendChild(el("div", {className: "pv mono", textContent: i.preview}));
  card.appendChild(el("div", {textContent: "Rischio: " + i.risk}));
  card.appendChild(el("div", {textContent: "Come risolvere: " + i.fix}));
  card.appendChild(el("button", {className: "btn sm", textContent: i.reviewed ? "Riapri" : "Segna come esaminato",
    title: "Non lo considera risolto: solo una nuova scansione verifica la correzione", onclick: async () => {
      try { await callJ("sec_review", {id: i.id, on: i.reviewed ? "0" : "1", what: i.rule}); i.reviewed = !i.reviewed; secRender(); } catch (e) { showMsg(e.message); }
    }}));
  if (i.reviewed) card.appendChild(el("span", {className: "pv", textContent: " Esaminato — risulterà risolto solo quando una nuova scansione non lo troverà più."}));
  return card;
}
async function secAuditTool(dir, sub, eco, tool) {
  const ok = await confirmBox("Controllo delle vulnerabilità note", "Avvio «" + tool + "» nella cartella «" + sub + "».\n\nLo strumento contatta il servizio ufficiale (" + ({rust: "RustSec", node: "registro npm", python: "PyPI / OSV"}[eco]) + ") per scaricare il database delle vulnerabilità e invia l'elenco dei nomi e delle versioni delle dipendenze. Il codice sorgente NON viene inviato.\n\nProcedere?", "Avvia");
  if (!ok) return;
  const o = secOut(); o.appendChild(el("div", {className: "pv", textContent: tool + " in corso (fino a 4 minuti)…"}));
  try { const t = await call("sec_audit_tool", {dir, sub, eco, confirm: "1"}); showOut(t, false); } catch (e) { showOut(e.message, true); }
}
async function secSelf() {
  const o = secOut(); o.appendChild(el("div", {className: "pv", textContent: "Verifica in corso…"}));
  let r; try { r = await callJ("self_report"); } catch (e) { showOut(e.message, true); return; }
  o.textContent = "";
  const bad = r.filter((c) => c.ok === false).length;
  o.appendChild(el("div", {className: "grp", textContent: bad ? "Sicurezza di LoneCode: " + bad + (bad === 1 ? " punto da sistemare" : " punti da sistemare") : "Sicurezza di LoneCode: tutto a posto (" + r.length + " controlli)"}));
  r.forEach((c) => o.appendChild(el("div", {className: "item", style: "display:block;padding:4px 0"}, [el("b", {textContent: (c.ok === true ? "✓ " : c.ok === false ? "✗ " : "? ") + c.name, style: "color:" + (c.ok === true ? "var(--ok)" : c.ok === false ? "var(--err2)" : "var(--muted)")}), el("div", {className: "pv", textContent: c.note})])));
  const copies = r.find((c) => c.name === "Copie di file riservati");
  if (copies && copies.ok === false) o.appendChild(el("button", {className: "btn danger", textContent: "Cancella le copie dei file riservati…", onclick: async () => {
    if (!(await confirmBox("Cancellare le copie?", "Vengono cancellate dalla cronologia locale e dalle bozze di LoneCode le copie di .env, chiavi e file di credenziali. I tuoi file nel progetto NON vengono toccati.\n\nL'operazione non si può annullare.", "Cancella", true))) return;
    try { const n = await call("self_clean", {confirm: "1"}); toast("Cancellate " + n + " copie."); secSelf(); } catch (e) { showMsg(e.message); }
  }}));
}
async function secSandbox() {
  const o = secOut();
  try {
    const s = await callJ("sec_sandbox", {secs: String(SET().runSecs || 0)});
    o.appendChild(el("div", {className: "grp", textContent: "Protezioni durante l'esecuzione — " + s.os}));
    s.items.forEach((x) => o.appendChild(el("div", {className: "secissue"}, [
      el("div", {className: "row2"}, [el("span", {className: "ck ck-" + (x.state === "attiva" ? "passed" : x.state === "non disponibile" || x.state === "spenta" ? "failed" : "notverified"), textContent: x.state === "attiva" ? "✓" : x.state === "non disponibile" || x.state === "spenta" ? "✗" : "~"}), el("b", {textContent: x.name}), el("span", {className: "pv", textContent: x.state})]),
      el("div", {textContent: x.detail})])));
    o.appendChild(el("div", {className: "note", textContent: "LoneCode NON offre un isolamento completo: esegui solo codice di cui ti fidi."}));
  } catch (e) { showOut(e.message, true); }
}
async function secLog() {
  const o = secOut();
  try {
    const l = await callJ("sec_log");
    o.appendChild(el("div", {className: "grp", textContent: "Registro sicurezza: " + l.total + " eventi" + (l.verified ? " — catena integra" : " — ATTENZIONE: il registro risulta modificato o danneggiato")}));
    if (!l.entries.length) o.appendChild(el("div", {className: "pv", textContent: "Nessun evento registrato."}));
    l.entries.forEach((e) => o.appendChild(el("div", {className: "row2"}, [el("span", {className: "sev sev-" + ({critical: "Critical", warning: "Medium", info: "Info"}[e.sev] || "Info"), textContent: e.sev}), el("span", {className: "pv", textContent: "#" + e.i + " " + e.actor}), el("span", {textContent: e.msg})])));
  } catch (e) { showOut(e.message, true); }
}
