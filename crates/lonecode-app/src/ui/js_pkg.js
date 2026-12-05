/* ---------- Crea programma: cartella dist\Nome pronta da distribuire (usa i compilatori installati) ---------- */
async function packageDialog() {
  const t = tabs[cur];
  if (!t || !t.path) { showMsg("Apri e salva prima il file principale del programma (quello con main, o lo script da avviare)."); return; }
  if (isDirty(t) && !(await confirmBox("Modifiche non salvate", "«" + baseName(t.path) + "» ha modifiche non salvate: il programma verrà creato dalla versione salvata sul disco.\n\nContinuare?", "Continua"))) return;
  let c;
  try { c = await callJ("pkg_check", {path: t.path}); } catch (e) { showMsg(e.message); return; }
  const body = el("div", {});
  body.appendChild(el("p", {}, [el("b", {textContent: "Linguaggio: "}), document.createTextNode(c.lang + "   ·   Progetto: " + c.root)]));
  body.appendChild(el("div", {className: "grp", textContent: "Strumenti necessari", style: "margin-top:6px"}));
  const tl = el("div", {className: "plist"});
  c.tools.forEach((x) => {
    const row = el("div", {style: "display:block"}, [el("span", {textContent: (x.ok ? "✓ " : "✗ ") + x.name, style: x.ok ? "" : "color:var(--err2);font-weight:600"})]);
    row.appendChild(el("div", {className: "note", textContent: x.ok ? x.path : "Manca: " + x.hint}));
    tl.appendChild(row);
  });
  body.appendChild(tl);
  if (!c.ready) body.appendChild(el("button", {className: "btn sm", textContent: "Compilatori e interpreti…", title: "Rileva e installa i linguaggi (con conferma)", onclick: () => compilersDialog()}));
  const name = txt("Nome del programma", c.name);
  const [win, winL] = chk("Senza finestra nera della console (programmi con interfaccia grafica)");
  const [zip, zipL] = chk("Crea anche un file .zip della cartella");
  body.appendChild(el("div", {className: "grp", textContent: "Opzioni", style: "margin-top:10px"}));
  body.appendChild(labelOf("Nome ", name));
  body.appendChild(winL); body.appendChild(zipL);
  const where = el("p", {className: "note"});
  const upd = () => { const n = name.value.trim() || "Programma"; where.textContent = "Viene creata la cartella " + c.dist + (c.dist.includes("\\") ? "\\" : "/") + n + ": per distribuire il programma copia tutta la cartella." + (c.exists && n === c.name ? (c.owned ? " La cartella esiste già (creata da LoneCode): verrà sostituita." : " ATTENZIONE: esiste già una cartella con questo nome non creata da LoneCode: scegli un altro nome.") : ""); };
  name.oninput = upd; upd();
  body.appendChild(where);
  c.notes.forEach((n) => body.appendChild(el("div", {className: "note", textContent: "• " + n})));
  const logBox = el("pre", {style: "max-height:260px;overflow:auto;white-space:pre-wrap;display:none"});
  const result = el("div", {});
  body.appendChild(logBox); body.appendChild(result);
  const go = el("button", {className: "btn primary", textContent: "Crea programma", disabled: !c.ready, title: c.ready ? "Compila in versione Release e prepara la cartella" : "Installa prima gli strumenti che mancano"});
  let alive = true, timer = null;
  const show = (s) => {
    logBox.style.display = s.started ? "" : "none";
    logBox.textContent = s.log || ""; logBox.scrollTop = logBox.scrollHeight;
    result.textContent = "";
    if (s.running) { result.appendChild(el("p", {className: "note", textContent: "Compilazione in corso… (può richiedere alcuni minuti; puoi chiudere questa finestra, il lavoro continua)"})); return; }
    go.disabled = !c.ready;
    if (s.ok === true) {
      result.appendChild(el("p", {}, [el("b", {textContent: "Programma pronto. "}), document.createTextNode(s.out)]));
      result.appendChild(el("pre", {textContent: s.report, style: "white-space:pre-wrap"}));
      result.appendChild(el("button", {className: "btn sm", textContent: "Apri la cartella", onclick: async () => { try { await call("pkg_open"); } catch (e) { showMsg(e.message); } }}));
      toast("Programma creato: " + s.out);
    } else if (s.ok === false) {
      result.appendChild(el("pre", {textContent: s.error, style: "white-space:pre-wrap;color:var(--err2)"}));
    }
  };
  const poll = () => { clearTimeout(timer); timer = setTimeout(async () => { if (!alive) return; try { const s = await callJ("pkg_status"); show(s); if (s.running) poll(); } catch (e) { poll(); } }, 700); };
  go.onclick = async () => {
    go.disabled = true;
    try { const s = await callJ("pkg_start", {path: t.path, name: name.value.trim(), windowed: win.checked ? "1" : "0", zip: zip.checked ? "1" : "0", confirm: "1"}); show(s); poll(); }
    catch (e) { go.disabled = !c.ready; showMsg(e.message); }
  };
  body.appendChild(el("div", {style: "display:flex;gap:8px;margin-top:8px"}, [go]));
  body.appendChild(el("div", {className: "note", style: "margin-top:8px", textContent: "Il programma creato non viene avviato. Le DLL di Windows non vengono copiate; quelle del compilatore sì, e se ne manca una lo trovi scritto qui e in pacchetto-info.txt."}));
  try { const s = await callJ("pkg_status"); if (s.running) { go.disabled = true; show(s); poll(); } } catch (e) { /* nessun lavoro in corso */ }
  const p = dialog("Crea programma", [body], [{label: "Chiudi", value: true}], {wide: true});
  p.then(() => { alive = false; clearTimeout(timer); });
  await p;
}
