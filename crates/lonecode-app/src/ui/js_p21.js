/* ===================== Punto 21: Installa compilatori =====================
   Una casella per ogni linguaggio. Quelli già presenti sono segnati ✓ e saltati. Niente parte senza la
   conferma: poi i linguaggi scelti si installano uno alla volta (winget, oppure versione portatile dal sito
   ufficiale con controllo SHA-256), con l'avanzamento e un riepilogo finale. */
let COMP_WANTED = false, BOOT_DONE = false;
/* non spuntati in partenza: molto grandi o con bisogno di altro (Visual Studio, WSL, un account) */
const COMP_NOT_DEFAULT = ["Swift", "Crystal", "Objective-C (Clang/LLVM)", "Wolfram Engine", "Docker"];

async function compilersInstallDialog(fromSetup) {
  let info; try { info = await callJ("comp_list"); } catch (e) { showMsg(e.message); return; }
  let alive = true, running = false, stop = false;
  const body = el("div", {});
  const covered = info.rows.reduce((n, r) => n + r.covers.length, 0);
  body.appendChild(el("p", {textContent: (fromSetup ? "LoneCode è installato. " : "") + "LoneCode conosce " + info.total + " linguaggi: qui sotto ci sono i compilatori e gli interpreti per " + covered + " di questi (" + info.rows.length + " installazioni, alcune valgono per più linguaggi). Per gli altri " + info.others.length + " non serve installare niente, o non si può da qui: il perché è in fondo. Quelli con ✓ sono già sul computer e vengono saltati."}));
  if (!info.windows) body.appendChild(el("p", {className: "note", style: "color:var(--err2)", textContent: "L'installazione automatica funziona su Windows. Su questo sistema usa il gestore di pacchetti (apt, brew…) o i link «sito ufficiale»."}));
  const list = el("div", {className: "plist"});
  const rows = [];
  const mb = (n) => n >= 1000 ? (n / 1000).toFixed(1).replace(".", ",") + " GB" : n + " MB";
  // prima quelli che mancano (nell'ordine del catalogo: Node.js prima di TypeScript, Java prima di Kotlin)
  info.rows.filter((r) => !r.found).concat(info.rows.filter((r) => r.found)).forEach((r) => {
    const can = !r.found && r.method !== "manual" && info.windows;
    const also = r.covers.filter((c) => c !== r.lang);
    const [c, cl] = chk(r.lang + (also.length ? " — per " + r.covers.join(", ") : ""));
    c.checked = can && !COMP_NOT_DEFAULT.includes(r.lang); c.disabled = !can;
    const how = r.found ? "✓ già presente" + (r.portable ? " (portatile di LoneCode)" : "") + ": " + r.path
      : r.method === "winget" ? "winget: " + r.id + " · circa " + mb(r.size_mb)
      : r.method === "script" ? "versione portatile dal sito ufficiale, controllata con SHA-256 · circa " + mb(r.size_mb)
      : "si installa a mano dal sito ufficiale";
    const state = el("span", {className: "pv", style: "margin-left:auto;white-space:nowrap"});
    const det = el("pre", {style: "display:none;white-space:pre-wrap;max-height:180px;overflow:auto;font-size:11px;margin:4px 0 0"});
    const line = el("div", {style: "display:block"}, [el("div", {style: "display:flex;gap:8px;align-items:center"}, [cl, state])]);
    line.appendChild(el("div", {className: "note", textContent: how}));
    if (r.note && !r.found) line.appendChild(el("div", {className: "note", textContent: "⚠ " + r.note}));
    if (!r.found) line.appendChild(el("a", {href: r.manual, target: "_blank", rel: "noopener noreferrer", textContent: "sito ufficiale", style: "color:var(--silver);font-size:12px"}));
    line.appendChild(det);
    if (r.found) state.textContent = "✓";
    list.appendChild(line);
    rows.push({r, c, state, det});
  });
  const total = el("div", {className: "note"});
  const upd = () => {
    const sel = rows.filter((x) => x.c.checked);
    total.textContent = sel.length ? "Scelti: " + sel.length + " · spazio indicativo: " + mb(sel.reduce((s, x) => s + x.r.size_mb, 0)) + " · serve internet" : "Nessun linguaggio scelto.";
    go.disabled = running || !sel.length || !conf.checked;
  };
  rows.forEach((x) => { x.c.onchange = upd; });
  const [conf, confL] = chk("Confermo: scarica e installa i linguaggi scelti (Windows può chiedere l'autorizzazione di amministratore per alcuni)");
  conf.onchange = upd;
  const go = el("button", {className: "btn primary", textContent: "Installa"});
  const halt = el("button", {className: "btn", textContent: "Ferma dopo quello in corso", style: "display:none"});
  const bar = el("progress", {value: 0, max: 1, style: "width:100%;display:none"});
  const summary = el("div", {});
  const pick = (on) => { rows.forEach((x) => { if (!x.c.disabled) x.c.checked = on; }); upd(); };
  body.appendChild(el("div", {className: "row"}, [
    el("button", {className: "btn sm", textContent: "Tutti quelli che mancano", title: "Spunta anche Swift, Crystal, Clang, Wolfram e Docker (grandi, o con bisogno di altro: leggi le note)", onclick: () => pick(true)}),
    el("button", {className: "btn sm", textContent: "Nessuno", onclick: () => pick(false)})]));
  body.appendChild(list);
  body.appendChild(total);
  const others = el("details", {style: "margin:6px 0"}, [el("summary", {textContent: "Gli altri " + info.others.length + " linguaggi del catalogo (niente da installare da qui)", style: "cursor:pointer"})]);
  const ol = el("div", {className: "note", style: "columns:2;column-gap:18px;margin-top:4px"});
  info.others.forEach((o) => ol.appendChild(el("div", {style: "break-inside:avoid;margin-bottom:3px"}, [el("b", {textContent: o.lang + ": "}), document.createTextNode(o.why)])));
  others.appendChild(ol);
  body.appendChild(others);
  body.appendChild(el("div", {className: "note", textContent: "Le versioni portatili vanno in " + (info.install_root || "una cartella «compilatori» di LoneCode") + ": niente installazione nel sistema; LoneCode le mette nel PATH solo dei programmi che avvia lui. Quelle con winget si installano in Windows come un programma normale (si tolgono da Impostazioni → App)."}));
  body.appendChild(confL);
  body.appendChild(el("div", {className: "row"}, [go, halt]));
  body.appendChild(bar);
  body.appendChild(summary);
  halt.onclick = () => { stop = true; halt.disabled = true; halt.textContent = "Mi fermo dopo quello in corso…"; };
  go.onclick = async () => {
    const todo = rows.filter((x) => x.c.checked && !x.c.disabled);
    if (!todo.length || !conf.checked) return;
    running = true; stop = false; go.disabled = true; halt.style.display = ""; halt.disabled = false; halt.textContent = "Ferma dopo quello in corso";
    rows.forEach((x) => { x.c.disabled = true; });
    bar.style.display = ""; bar.max = todo.length; bar.value = 0; summary.textContent = "";
    const ok = [], bad = [];
    for (const x of todo) {
      if (!alive || stop) break;
      x.state.textContent = "⏳ in corso…"; x.state.style.color = "";
      setMsg("Installo " + x.r.lang + " (" + (bar.value + 1) + " di " + todo.length + ")…");
      let res; try { res = await api("lang_install", {lang: x.r.lang, confirm: "1"}); } catch (e) { res = {ok: false, error: "LoneCode non risponde: " + e.message}; }
      bar.value += 1;
      x.det.textContent = res.ok ? res.text : res.error;
      x.det.style.display = res.ok ? "none" : "";
      if (res.ok) { ok.push(x.r.lang); x.state.textContent = "✓ installato"; x.state.style.color = "var(--ok)"; x.c.checked = false; }
      else { bad.push(x.r.lang); x.state.textContent = "✗ non riuscito"; x.state.style.color = "var(--err2)"; x.det.style.display = ""; }
      x.state.title = "Clic per vedere i dettagli"; x.state.style.cursor = "pointer";
      x.state.onclick = () => { x.det.style.display = x.det.style.display === "none" ? "" : "none"; };
    }
    running = false; halt.style.display = "none";
    const skipped = todo.length - ok.length - bad.length;
    setMsg("Compilatori: " + ok.length + " installati" + (bad.length ? ", " + bad.length + " non riusciti" : "") + ".");
    summary.appendChild(el("p", {}, [el("b", {textContent: "Fatto. "}), document.createTextNode(
      (ok.length ? "Installati: " + ok.join(", ") + ". " : "") +
      (bad.length ? "Non riusciti: " + bad.join(", ") + " (i dettagli sono sotto ogni riga: spesso basta riprovare, oppure usa il «sito ufficiale»). " : "") +
      (skipped ? "Non fatti perché ti sei fermato: " + skipped + ". " : ""))]));
    // stato aggiornato (PATH riletto) e caselle di nuovo utilizzabili per riprovare
    try {
      const n = await callJ("comp_list");
      n.rows.forEach((r) => { const x = rows.find((y) => y.r.lang === r.lang); if (!x) return; x.r = r; x.c.disabled = r.found || r.method === "manual" || !info.windows; if (r.found && x.state.textContent === "") x.state.textContent = "✓"; });
    } catch (e) { /* resta lo stato mostrato */ }
    loadCatalog();   // il catalogo rilegge quali strumenti ci sono
    upd();
  };
  upd();
  const p = dialog("Installa compilatori", [body], [{label: "Chiudi", value: true}], {wide: true});
  p.then(() => { alive = false; if (running) toast("L'installazione in corso continua; gli altri linguaggi scelti non vengono installati."); });
  await p;
}
