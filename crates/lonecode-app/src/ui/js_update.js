/* ---------- Aggiornamenti (Auto-Updater): tutto parte solo da un clic dell'utente ---------- */
const UPD_LABEL = {idle: "nessun controllo in questa sessione", checking: "Controllo in corso…", uptodate: "Aggiornato", available: "Aggiornamento disponibile", downloading: "Download in corso", verifying: "Verifica in corso", ready: "Pronto da installare", installing: "Installazione in corso", installed: "Completato: riavvia per usarlo", error: "Errore", rolledback: "Ripristino eseguito"};
const fmtBytes = (n) => n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.round(n / 1024) + " KB";
async function updateDialog() {
  const body = el("div", {});
  let alive = true, timer = null;
  const get = async (name, extra) => callJ(name, extra || {});
  const act = async (name, extra) => { try { return await callJ(name, Object.assign({confirm: "1"}, extra || {})); } catch (e) { showMsg(e.message); return null; } };
  const draw = (s) => {
    body.textContent = "";
    body.appendChild(el("p", {}, [el("b", {textContent: "Versione installata: "}), document.createTextNode("LoneCode v." + s.current)]));
    const repo = txt("proprietario/nome (la repository GitHub delle release)", s.repo);
    const auto = el("input", {type: "checkbox", checked: s.auto});
    body.appendChild(labelOf("Repository GitHub delle release", repo));
    body.appendChild(el("label", {}, [auto, document.createTextNode(" Controlla all'avvio (al massimo una volta al giorno; di default spento)")]));
    body.appendChild(el("button", {className: "btn sm", textContent: "Salva impostazioni", onclick: async () => { const r = await act("update_config", {repo: repo.value.trim(), auto: auto.checked ? "1" : "0"}); if (r) { toast("Impostazioni di aggiornamento salvate."); draw(r); } }}));
    body.appendChild(el("div", {className: "grp", textContent: "Stato: " + (UPD_LABEL[s.phase] || s.phase), style: "margin-top:10px"}));
    if (s.message) body.appendChild(el("p", {className: s.phase === "error" || s.phase === "rolledback" ? "note err" : "note", textContent: s.message, style: s.phase === "error" ? "color:var(--err2)" : ""}));
    if (s.phase === "downloading") body.appendChild(el("p", {textContent: "Scaricati " + fmtBytes(s.bytes)}));
    if (s.release && (s.phase === "available" || s.phase === "ready" || s.phase === "downloading" || s.phase === "installed")) {
      const r = s.release;
      body.appendChild(el("p", {}, [el("b", {textContent: "Nuova versione: v." + r.version}), document.createTextNode(r.date ? " (" + r.date.slice(0, 10) + ")" : "")]));
      if (r.notes) body.appendChild(el("pre", {textContent: r.notes, style: "max-height:160px;overflow:auto;white-space:pre-wrap"}));
      if (!r.complete) body.appendChild(el("p", {className: "note", style: "color:var(--err2)", textContent: "Questa release non contiene il pacchetto e il file dell'hash richiesti: non si può installare da qui."}));
    }
    const row = el("div", {style: "display:flex;gap:8px;margin-top:8px;flex-wrap:wrap"});
    const busy = ["checking", "downloading", "verifying", "installing"].includes(s.phase);
    row.appendChild(el("button", {className: "btn" + (s.phase === "uptodate" || s.phase === "idle" || s.phase === "error" ? " primary" : ""), textContent: "Controlla aggiornamenti", disabled: busy || !s.repo, title: s.repo ? "Contatta GitHub (solo questa richiesta)" : "Imposta prima la repository", onclick: async () => { draw(Object.assign(s, {phase: "checking", message: "Controllo in corso…"})); const r = await act("update_check"); if (r) draw(r); }}));
    if (s.phase === "available" && s.release && s.release.complete) row.appendChild(el("button", {className: "btn primary", textContent: "Scarica e verifica v." + s.release.version, onclick: async () => { const r = await act("update_download"); if (r) { draw(r); poll(); } }}));
    if (s.phase === "ready") row.appendChild(el("button", {className: "btn primary", textContent: "Installa", onclick: async () => { if (isAnyDirty() && !(await confirmBox("Modifiche non salvate", "Ci sono file con modifiche non salvate. Salvale prima di aggiornare e riavviare.\n\nInstallare comunque?", "Installa"))) return; const r = await act("update_install"); if (r) draw(r); }}));
    if (s.phase === "installed") row.appendChild(el("button", {className: "btn primary", textContent: "Riavvia e aggiorna", onclick: async () => { if (isAnyDirty() && !(await confirmBox("Modifiche non salvate", "Ci sono file con modifiche non salvate: salvale, poi riavvia.", "Riavvia comunque"))) return; toast("Riavvio… se la nuova versione non parte, ripristino la precedente."); await act("update_restart"); const r = await get("update_info"); if (alive) draw(r); }}));
    body.appendChild(row);
    body.appendChild(el("div", {className: "note", style: "margin-top:10px", textContent: "Nessun dato personale o di progetto viene inviato. Il pacchetto si installa solo se l'hash SHA-256 coincide con quello pubblicato nella release. La firma digitale non è supportata. I tuoi progetti e le impostazioni non vengono toccati. Guida: GUIDA-AGGIORNAMENTI.md."}));
  };
  const poll = () => { clearTimeout(timer); timer = setTimeout(async () => { if (!alive) return; try { const s = await get("update_info"); draw(s); if (["downloading", "verifying"].includes(s.phase)) poll(); } catch (e) { /* riprova al prossimo ciclo */ } }, 600); };
  draw(await get("update_info"));
  const p = dialog("Aggiornamenti di LoneCode", [body], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
  p.then(() => { alive = false; clearTimeout(timer); });
  await p;
}
async function updateAutoCheck() {
  try {
    if (!(await callJ("update_auto_due")).due) return;
    const s = await callJ("update_check", {confirm: "1"});
    if (s.phase === "available" && s.release) toast("Aggiornamento disponibile: v." + s.release.version + " (Utili → Aggiornamenti)");
  } catch (e) { /* controllo automatico: errori solo nel registro */ }
}
