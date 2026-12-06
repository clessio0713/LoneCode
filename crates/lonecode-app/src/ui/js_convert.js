/* ===================== CodeFlow: Converti codice (Universal Code Converter) =====================
   Il motore sta nel programma (convert/: parser → rappresentazione intermedia → analisi dei tipi →
   generatore → verifica con i compilatori veri). Qui c'è solo l'interfaccia, dentro CodeFlow:
   prende il documento aperto nell'editor, chiede il linguaggio di destinazione (solo quelli che il
   motore converte davvero, con i nomi del Catalogo) e apre il risultato in una nuova scheda. */
const CONV = {last: {keep_names: true, keep_comments: true, doc_changes: false, diff: false, compare: false, input: "", max_fix: 3}};

function convDir(p) { const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\")); return i >= 0 ? p.slice(0, i) : (cwd || ""); }

/* nome libero accanto all'originale: mai sovrascrivere un file che esiste o è aperto */
async function convFreeName(dir, name) {
  const dot = name.lastIndexOf("."), stem = name.slice(0, dot), ext = name.slice(dot);
  const java = ext === ".java";
  for (let i = 0; i < 50; i++) {
    const n = i === 0 ? name : java ? stem + "Convertito" + (i > 1 ? i : "") + ext : stem + "_convertito" + (i > 1 ? i : "") + ext;
    const p = join(dir, n);
    if (tabs.some((t) => samePath(t.path, p))) continue;
    let st; try { st = await callJ("stat_many", {paths: p}); } catch (e) { st = [null]; }
    if (!st[0]) return n;
  }
  return null;
}

async function convertCode() {
  const t = curTab();
  if (!t || !t.ta) { toast("Apri o scrivi un programma nell'editor: Converti codice usa il documento aperto."); return; }
  const text = t.ta.value;
  if (!text.trim()) { toast("Il documento è vuoto: scrivi o apri un programma da convertire."); return; }
  if (t.vmap) { toast("Il file ha blocchi ripiegati: espandili prima di convertirlo."); return; }
  let info; try { info = await callJ("conv_targets", {path: t.path}); } catch (e) { showMsg(e.message); return; }
  if (!info.targets.length) {
    showMsg("Converti codice non sa ancora convertire " + (info.lang ? "il linguaggio " + info.lang : "i file «." + info.ext + "»") + ".\n\nConversioni disponibili: " + info.pairs + ".\n\nLe altre verranno aggiunte solo quando funzionano e sono verificate.");
    return;
  }
  const o = CONV.last;
  const sel = el("select", {ariaLabel: "Linguaggio di destinazione"}, info.targets.map((x) => el("option", {value: x.ext, textContent: x.name + "  (." + x.ext + ")" + (x.installed ? "" : "  · " + x.tool + " non installato: niente verifica")})));
  if (o.to && info.targets.some((x) => x.ext === o.to)) sel.value = o.to;
  const extNew = el("b", {}), fileNew = el("b", {});
  // nome libero per ogni destinazione (mai sovrascrivere un file che c'è già)
  const dir = convDir(t.path), free = {};
  for (const x of info.targets) free[x.ext] = await convFreeName(dir, x.file);
  const upd = () => { const x = info.targets.find((y) => y.ext === sel.value); extNew.textContent = "." + x.ext; fileNew.textContent = (free[x.ext] || "nessun nome libero") + (free[x.ext] && free[x.ext] !== x.file ? "  (" + x.file + " esiste già)" : ""); };
  sel.onchange = upd; upd();
  const [kn, knL] = chk("Mantieni i nomi originali di variabili e funzioni (se togli la spunta: nomi adattati alle convenzioni, es. somma_totale → sommaTotale)"); kn.checked = o.keep_names;
  const [kc, kcL] = chk("Mantieni i commenti e la documentazione"); kc.checked = o.keep_comments;
  const [dc, dcL] = chk("Scrivi in testa al nuovo file cosa è stato cambiato e cosa controllare"); dc.checked = o.doc_changes;
  const [df, dfL] = chk("Mostra le differenze tra il codice originale e quello convertito"); df.checked = o.diff;
  const [cm, cmL] = chk("Verifica il comportamento: esegui i due programmi e confronta l'output"); cm.checked = o.compare;
  const inp = el("textarea", {rows: 3, spellcheck: false, placeholder: "Input da tastiera per i due programmi (una riga per ogni input())", style: "width:100%;font-family:Consolas,monospace"}); inp.value = o.input;
  const fix = el("input", {type: "number", min: "0", max: "10", value: String(o.max_fix), style: "width:5em"});
  const adv = el("details", {}, [el("summary", {textContent: "Opzioni avanzate"}), knL, kcL, dcL, dfL, cmL, labelOf("Input per il confronto", inp),
    el("div", {className: "note", textContent: "Il confronto esegue il tuo programma e quello convertito con i tuoi permessi, in una cartella temporanea, per al massimo 15 secondi ciascuno: attivalo solo se il programma non cancella o modifica file."}),
    labelOf("Tentativi di correzione automatica degli errori del compilatore", fix)]);
  const kids = [
    el("div", {className: "row2"}, [el("span", {textContent: "Linguaggio originale (rilevato): "}), el("b", {textContent: info.lang || "?"})]),
    el("div", {className: "row2"}, [el("span", {textContent: "File originale: "}), el("b", {textContent: baseName(t.path) + (isDirty(t) ? " (con le modifiche non salvate)" : "")}), el("span", {textContent: "  estensione "}), el("b", {textContent: "." + info.ext})]),
    labelOf("Linguaggio di destinazione", sel),
    el("div", {className: "row2"}, [el("span", {textContent: "Nuovo file: "}), fileNew, el("span", {textContent: "  estensione "}), extNew]),
    adv,
    el("div", {className: "note", textContent: "Il programma viene analizzato (struttura, tipi, librerie) e riscritto nel nuovo linguaggio; poi il risultato viene controllato con il compilatore vero. L'originale non viene toccato. Quello che non si può convertire viene segnalato con il numero di riga, senza inventare niente."})
  ];
  const v = await dialog("Converti il tuo codice", kids, [{label: "Annulla", value: null}, {label: "OK", cls: "primary", value: true}], {wide: true});
  if (!v) return;
  Object.assign(CONV.last, {to: sel.value, keep_names: kn.checked, keep_comments: kc.checked, doc_changes: dc.checked, diff: df.checked, compare: cm.checked, input: inp.value, max_fix: Math.max(0, Math.min(10, parseInt(fix.value, 10) || 0))});
  const target = info.targets.find((x) => x.ext === sel.value);
  const newName = free[target.ext];
  if (!newName) { showMsg("Non trovo un nome libero per il nuovo file nella cartella " + dir + "."); return; }
  setMsg("Converti codice: analisi e conversione…");
  showOut("Converti codice: " + baseName(t.path) + " → " + newName + (CONV.last.compare ? " (con confronto dell'esecuzione)" : "") + "…", false);
  let r;
  try {
    r = await callJ("conv_run", {path: t.path, text, to: sel.value, new_name: newName, keep_names: kn.checked ? "1" : "0", keep_comments: kc.checked ? "1" : "0", doc_changes: dc.checked ? "1" : "", compare: cm.checked ? "1" : "", input: inp.value, max_fix: String(CONV.last.max_fix)});
  } catch (e) { setMsg(""); showMsg(e.message); return; }
  setMsg("");
  let nt = null;
  if (r.code) {
    // nuovo documento nell'editor (non ancora salvato): l'originale resta aperto e intatto
    const p = join(dir, newName);
    nt = newTab(p, {text: r.code, saved: "", mtime: 0, fresh: true});
    nt.ta.value = r.code;
    tabs.push(nt); $("code").insertBefore(nt.ta, $("ac"));
    activate(tabs.length - 1); renderTabs(); status(); schedulePaint(); wsSave();
  }
  convReport(r, t, nt, text);
}

function convReport(r, orig, nt, srcText) {
  const title = {ok: "CONVERSIONE RIUSCITA", warn: "CONVERSIONE CON AVVISI", fail: "CONVERSIONE NON COMPLETATA"}[r.status];
  const col = {ok: "var(--ok, #3fb950)", warn: "var(--warn, #d29922)", fail: "var(--err2)"}[r.status];
  const kids = [el("div", {style: "font-weight:700;font-size:1.1em;color:" + col, textContent: title})];
  const row = (k, v) => kids.push(el("div", {className: "row2"}, [el("span", {textContent: k + ": "}), el("b", {textContent: v})]));
  row("Da", r.from + " (" + r.src_name + ")"); row("A", r.to + " (" + (r.code ? r.new_name + ", aperto in una nuova scheda, non ancora salvato" : "nessun file creato") + ")");
  if (r.counts.length) row("Elementi convertiti", r.counts.map((c) => c[1] + " " + c[0]).join(", "));
  row("Librerie", r.libs.length ? r.libs.map((l) => l[0] + " → " + (l[1] || "nessun equivalente")).join("; ") : "nessuna");
  const errs = r.diags.filter((d) => d.error), warns = r.diags.filter((d) => !d.error);
  const missing = errs.filter((d) => /libreria/.test(d.msg));
  row("Dipendenze mancanti", missing.length ? missing.map((d) => d.msg).join("; ") : "nessuna");
  const c = r.compile;
  row("Compilazione / controllo", !c.done ? "non eseguito" + (c.output ? " — " + c.output : "") : (c.ok ? "superato (" + c.tool + ")" : "NON superato (" + c.tool + ")"));
  const cm = r.compare;
  row("Verifica del comportamento", cm.done ? (cm.same ? "stesso output dei due programmi" : "DIVERSO: " + cm.note) : (cm.note || "non richiesta (opzioni avanzate)"));
  const list = (t, items, cls) => { if (!items.length) return; kids.push(el("div", {className: "grp", textContent: t, style: "margin-top:8px"})); const b = el("div", {className: "plist"}); items.forEach((x) => b.appendChild(el("div", {className: cls || "", textContent: x}))); kids.push(b); };
  list("Errori (riga dell'originale)", errs.map((d) => (d.line ? "riga " + d.line + ": " : "") + d.msg));
  list("Da controllare a mano", warns.map((d) => (d.line ? "riga " + d.line + ": " : "") + d.msg));
  list("Modifiche fatte per adattare il programma", r.changes);
  list("Correzioni automatiche dopo il compilatore", r.fixes);
  if (r.code) list("Limiti di " + r.to + " rispetto a " + r.from, r.limits);
  if (c.done && !c.ok && c.output) kids.push(el("pre", {textContent: c.output.slice(0, 4000), style: "max-height:200px;overflow:auto"}));
  if (cm.done && !cm.same) kids.push(el("pre", {textContent: "Originale:\n" + cm.orig.slice(0, 1500) + "\n\nConvertito:\n" + cm["new"].slice(0, 1500), style: "max-height:200px;overflow:auto"}));
  if (r.status === "fail" && !r.code) kids.push(el("div", {className: "note", textContent: "Non è stato creato nessun file: il codice originale è intatto. Le righe indicate usano costrutti o librerie che il convertitore non sa ancora tradurre in modo corretto."}));
  const btns = [{label: "Chiudi", cls: "primary", value: null}];
  if (r.code) btns.unshift({label: "Mostra le differenze", value: "diff"});
  dialog("Resoconto della conversione", kids, btns, {wide: true}).then(async (v) => {
    if (v === "diff" || (CONV.last.diff && r.code && v !== "closed")) convDiff(srcText, nt ? nt.ta.value : r.code, r);
  });
  showOut(title + " — " + r.src_name + " → " + (r.code ? r.new_name : "nessun file") + (errs.length ? " · " + errs.length + " errori" : "") + (warns.length ? " · " + warns.length + " avvisi" : ""), r.status === "fail");
}

async function convDiff(a, b, r) {
  let d; try { d = await call("diff_text", {a, b}); } catch (e) { showMsg(e.message); return; }
  await dialog("Differenze: " + r.src_name + " → " + r.new_name, [el("p", {className: "note", textContent: "«−» = codice originale (" + r.from + "), «+» = codice convertito (" + r.to + "). I due linguaggi hanno una sintassi diversa: quasi ogni riga cambia; gli elementi non convertibili sono nel resoconto."}), diffNode(d)], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}
