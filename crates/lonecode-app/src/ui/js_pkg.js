/* ---------- Crea programma: cartella dist\Nome pronta da distribuire (usa i compilatori installati) ---------- */
const PKG_TARGETS = [["host", "Questo sistema"], ["windows-x64", "Windows (64 bit)"], ["linux-x64", "Linux (64 bit, x64)"], ["linux-arm64", "Linux ARM64 (per esempio Raspberry Pi a 64 bit)"], ["mac-x64", "Mac con processore Intel"], ["mac-arm64", "Mac con chip Apple (M1, M2, M3…)"]];
async function packageDialog() {
  const t = tabs[cur];
  if (!t || !t.path) { showMsg("Apri e salva prima il file principale del programma (quello con main, o lo script da avviare)."); return; }
  if (isDirty(t) && !(await confirmBox("Modifiche non salvate", "«" + baseName(t.path) + "» ha modifiche non salvate: il programma verrà creato dalla versione salvata sul disco.\n\nContinuare?", "Continua"))) return;
  const body = el("div", {});
  const sel = el("select", {});
  PKG_TARGETS.forEach(([v, l]) => sel.appendChild(el("option", {value: v, textContent: l})));
  const name = txt("Nome del programma", "");
  const [win, winL] = chk("Senza finestra nera della console (programmi con interfaccia grafica)");
  const [zip, zipL] = chk("Crea anche un file .zip della cartella");
  const info = el("div", {});
  const where = el("p", {className: "note"});
  const logBox = el("pre", {style: "max-height:260px;overflow:auto;white-space:pre-wrap;display:none"});
  const result = el("div", {});
  const go = el("button", {className: "btn primary", textContent: "Crea programma", disabled: true});
  let c = null, alive = true, timer = null, running = false;
  const target = () => sel.value;
  const upd = () => {
    if (!c) return;
    const n = name.value.trim() || "Programma";
    where.textContent = "Viene creata la cartella " + c.dist + (c.dist.includes("\\") ? "\\" : "/") + n + ": per distribuire il programma copia tutta la cartella." + (c.exists && n === c.name ? (c.owned ? " La cartella esiste già (creata da LoneCode): verrà sostituita." : " ATTENZIONE: esiste già una cartella con questo nome non creata da LoneCode: scegli un altro nome.") : "");
  };
  const load = async () => {
    info.textContent = ""; go.disabled = true; c = null;
    try { c = await callJ("pkg_check", {path: t.path, target: target()}); }
    catch (e) { info.appendChild(el("pre", {textContent: e.message, style: "white-space:pre-wrap;color:var(--err2)"})); where.textContent = ""; return; }
    if (!name.value) name.value = c.name;
    info.appendChild(el("p", {}, [el("b", {textContent: "Linguaggio: "}), document.createTextNode(c.lang + "   ·   Progetto: " + c.root)]));
    info.appendChild(el("div", {className: "grp", textContent: "Strumenti necessari", style: "margin-top:6px"}));
    const tl = el("div", {className: "plist"});
    c.tools.forEach((x) => {
      const row = el("div", {style: "display:block"}, [el("span", {textContent: (x.ok ? "✓ " : "✗ ") + x.name, style: x.ok ? "" : "color:var(--err2);font-weight:600"})]);
      row.appendChild(el("div", {className: "note", textContent: x.ok ? x.path : "Manca: " + x.hint}));
      tl.appendChild(row);
    });
    info.appendChild(tl);
    if (!c.ready) info.appendChild(el("button", {className: "btn sm", textContent: "Compilatori e interpreti…", title: "Rileva e installa i linguaggi (con conferma)", onclick: () => compilersDialog()}));
    c.notes.forEach((n) => info.appendChild(el("div", {className: "note", textContent: "• " + n})));
    go.disabled = !c.ready || running;
    go.title = c.ready ? "Compila in versione Release e prepara la cartella" : "Installa prima gli strumenti che mancano";
    upd();
  };
  sel.onchange = () => { if (/^(linux|mac)/.test(target())) zip.checked = true; load(); };
  name.oninput = upd;
  body.appendChild(labelOf("Sistema di destinazione ", sel));
  body.appendChild(info);
  body.appendChild(el("div", {className: "grp", textContent: "Opzioni", style: "margin-top:10px"}));
  body.appendChild(labelOf("Nome ", name));
  body.appendChild(winL); body.appendChild(zipL);
  body.appendChild(where);
  body.appendChild(logBox); body.appendChild(result);
  const show = (s) => {
    running = !!s.running;
    logBox.style.display = s.started ? "" : "none";
    logBox.textContent = s.log || ""; logBox.scrollTop = logBox.scrollHeight;
    result.textContent = "";
    if (s.running) { go.disabled = true; result.appendChild(el("p", {className: "note", textContent: "Compilazione in corso… (può richiedere alcuni minuti; puoi chiudere questa finestra, il lavoro continua)"})); return; }
    go.disabled = !c || !c.ready;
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
    try { const s = await callJ("pkg_start", {path: t.path, target: target(), name: name.value.trim(), windowed: win.checked ? "1" : "0", zip: zip.checked ? "1" : "0", confirm: "1"}); show(s); poll(); }
    catch (e) { go.disabled = !c || !c.ready; showMsg(e.message); }
  };
  body.appendChild(el("div", {style: "display:flex;gap:8px;margin-top:8px"}, [go]));
  body.appendChild(el("div", {className: "note", style: "margin-top:8px", textContent: "Il programma creato non viene avviato. Le librerie di sistema (Windows, Linux, Mac) non vengono copiate; le altre sì, oppure il programma viene creato già completo. Se manca qualcosa lo trovi scritto qui e in pacchetto-info.txt."}));
  await load();
  try { const s = await callJ("pkg_status"); if (s.running) { show(s); poll(); } } catch (e) { /* nessun lavoro in corso */ }
  const p = dialog("Crea programma", [body], [{label: "Chiudi", value: true}], {wide: true});
  p.then(() => { alive = false; clearTimeout(timer); });
  await p;
}
