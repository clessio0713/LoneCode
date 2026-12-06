"use strict";
/* ===================== Git: clonazione, rete, cronologia, conflitti, repository recenti =====================
   Usa il Git vero tramite il server locale (gitnet.rs). Ogni operazione di rete mostra prima il comando
   esatto e parte solo dopo la tua conferma. Password e token non vengono salvati da LoneCode. */

/* ---------- esecuzione di un'operazione di rete con avanzamento e Annulla ---------- */
function gitProgressText(raw) {
  /* git scrive l'avanzamento con «\r»: di ogni riga conta l'ultimo aggiornamento */
  return raw.split("\n").map((l) => l.split("\r").pop()).filter((l) => l.trim()).slice(-14).join("\n");
}
async function gitNetRun(params, title) {
  const s = await callJ("net_start", Object.assign({confirm: "1"}, params));
  const out = el("pre", {className: "gitprog", textContent: "Avvio…"});
  const state = el("div", {className: "note", textContent: "In corso…"});
  let raw = "", from = 0, finished = false, result = null, stopped = false;
  const stopBtn = {label: "Annulla operazione", cls: "danger", value: "stop"};
  const closeBtn = {label: "Chiudi", cls: "primary", value: "close"};
  const dlg = dialog(title, [state, out], [stopBtn], {wide: true});
  dlg.then(async () => { if (!finished) { stopped = true; try { await call("proc_stop", {id: s.id}); } catch (e) { /* già finito */ } } });
  const box = $("modal").querySelector(".mfoot");
  (async () => {
    while (!finished) {
      let j; try { j = await callJ("proc_poll", {id: s.id, from}); } catch (e) { break; }
      from = j.next; j.chunks.forEach((c) => { raw += c[1]; });
      out.textContent = gitProgressText(raw) || "In corso…";
      if (!j.running) { finished = true; result = j; }
      else await new Promise((r) => setTimeout(r, 200));
    }
  })();
  if (box) {
    const b = box.querySelector("button");
    if (b) b.onclick = async (ev) => {
      ev.stopPropagation(); stopped = true; b.disabled = true; b.textContent = "Interrompo…";
      try { await call("proc_stop", {id: s.id}); } catch (e) { /* già finito */ }
    };
  }
  /* il dialogo resta aperto finché l'operazione non finisce; poi cambia il pulsante */
  while (!finished) await new Promise((r) => setTimeout(r, 100));
  const ok = result && result.exit === 0 && !result.stopped && !result.timed_out;
  state.textContent = ok ? "Operazione completata." : (stopped || (result && result.stopped) ? "Operazione annullata." : "Operazione non riuscita (codice " + (result ? result.exit : "?") + ").");
  if (!ok) state.style.color = "var(--err2)";
  if (closeModal) closeModal(null);
  try { await call("proc_close", {id: s.id}); } catch (e) { /* niente */ }
  return {ok, stopped: stopped || (result && result.stopped), text: gitProgressText(raw), raw};
}

/* mostra il comando esatto e chiede la conferma; poi esegue */
async function gitNetConfirm(params, title, extra) {
  let pv;
  try { pv = await callJ("net_preview", params); } catch (e) { toast(e.message); return null; }
  const kids = [el("p", {textContent: "LoneCode userà Git (reale) con questo comando:"}), el("pre", {textContent: pv.display})];
  if (extra) kids.push(...[].concat(extra));
  kids.push(el("div", {className: "note", textContent: "Password e token non vengono salvati da LoneCode. Per i server che chiedono l'accesso usa il gestore delle credenziali di Git o la tua chiave SSH."}));
  const go = await dialog(title, kids, [{label: "Annulla", value: false}, {label: "Conferma ed esegui", cls: "primary", value: true}], {wide: true});
  if (!go) return null;
  const r = await gitNetRun(params, pv.label);
  if (!r.ok) {
    const msg = r.stopped ? "Operazione annullata." : (r.text || "Operazione non riuscita.");
    await showText(pv.label, msg + "\n\n" + gitHint(r.raw), false);
  }
  return r;
}
function gitHint(raw) {
  const t = String(raw).toLowerCase();
  if (/authentication failed|could not read username|terminal prompts disabled|permission denied|publickey/.test(t)) return "Suggerimento: autenticazione non riuscita. Per HTTPS inserisci un token personale (campo «Token») o configura il gestore delle credenziali di Git; per SSH carica la chiave nell'agente SSH.";
  if (/could not resolve host|unable to access|connection (timed out|refused|reset)|network is unreachable/.test(t)) return "Suggerimento: server non raggiungibile. Controlla la connessione e l'indirizzo.";
  if (/repository not found|not found|does not exist/.test(t)) return "Suggerimento: repository non trovata. Se è privata, serve l'accesso (token o chiave SSH).";
  if (/non-fast-forward|rejected|fetch first/.test(t)) return "Suggerimento: il server ha commit che non hai. Fai prima «Pull», poi riprova il push.";
  return "";
}

/* ---------- Clona repository ---------- */
function folderFromUrl(u) {
  const t = u.trim().replace(/[\\/]+$/, ""); const last = t.split(/[\/:\\]/).pop() || "";
  return last.replace(/\.git$/, "");
}
async function cloneDialog() {
  const url = txt("https://github.com/utente/progetto.git  oppure  git@server:utente/progetto.git");
  const parent = txt("Cartella di destinazione", (recent.dirs[0] ? dirOf(recent.dirs[0]) : "") || cwd);
  const name = txt("Nome della cartella locale");
  let touched = false;
  name.oninput = () => { touched = true; };
  url.oninput = () => { if (!touched) name.value = folderFromUrl(url.value); };
  const user = txt("Utente (facoltativo, default «git»)"), token = el("input", {type: "password", spellcheck: false, autocomplete: "off", placeholder: "Token personale (facoltativo, solo https)"});
  const adv = el("details", {}, [el("summary", {textContent: "Repository privata? Accesso con token"}), labelOf("Utente", user), labelOf("Token (usato una volta, mai salvato)", token),
    el("div", {className: "note", textContent: "Senza token Git usa il gestore delle credenziali di sistema (Windows: Git Credential Manager) oppure la tua chiave SSH. Non scrivere la password nell'indirizzo."})]);
  const v = await dialog("Clona repository", [labelOf("Indirizzo (GitHub, GitLab, Bitbucket o altro server Git; https o ssh)", url), labelOf("Cartella di destinazione", parent), labelOf("Nome della cartella locale", name), adv,
    el("div", {className: "note", textContent: "Funziona con Git vero. Una cartella già esistente non viene mai sovrascritta."})],
    [{label: "Annulla", value: null}, {label: "Avanti…", cls: "primary", value: true,
      check: async () => { if (!url.value.trim() || !parent.value.trim()) { toast("Servono indirizzo e cartella di destinazione."); return false; } return true; }}]);
  if (!v) return;
  const params = {op: "clone", url: url.value.trim(), parent: parent.value.trim(), name: name.value.trim() || folderFromUrl(url.value), token: token.value.trim(), user: user.value.trim()};
  token.value = "";
  const r = await gitNetConfirm(params, "Conferma la clonazione");
  params.token = "";
  if (!r || !r.ok) return;
  const dest = join(params.parent, params.name);
  try { await call("repo_recent_add", {path: dest}); } catch (e) { /* elenco recenti non scrivibile: non blocca */ }
  let info = null; try { info = await callJ("repo_info", {dir: dest}); } catch (e) { /* niente riepilogo */ }
  const kids = [el("p", {textContent: "Repository clonata in:"}), el("pre", {textContent: dest})];
  if (info) {
    kids.push(el("div", {className: "grp", textContent: info.files + (info.cut ? "+" : "") + " file"}));
    if (info.languages.length) kids.push(el("div", {textContent: "Linguaggi: " + info.languages.map((l) => l.name + " (" + l.files + ")").join(", ")}));
    if (info.configs.length) kids.push(el("div", {textContent: "Configurazione: " + info.configs.map((c) => c.file + " — " + c.what).join(" · ")}));
    if (info.deps.length) kids.push(el("div", {className: "note", textContent: info.deps.join(" · ") + ". LoneCode non installa dipendenze da solo."}));
  }
  const open = await dialog("Clonazione completata", kids, [{label: "Chiudi", value: false}, {label: "Apri in LoneCode", cls: "primary", value: true}], {wide: true});
  if (open) { await setCwd(dest); openTool("git"); }
}

/* ---------- Repository recenti ---------- */
async function recentReposDialog() {
  const box = el("div", {className: "plist"});
  async function load() {
    let l = []; try { l = await callJ("repo_recent_list"); } catch (e) { box.textContent = e.message; return; }
    box.textContent = "";
    if (!l.length) box.appendChild(el("div", {className: "note", textContent: "Nessuna repository recente: appaiono qui quelle clonate o aperte da LoneCode."}));
    l.forEach((r) => {
      const row = el("div", {className: "row2"});
      row.appendChild(el("span", {className: "path", textContent: (r.exists ? "" : "⚠ ") + r.name + "  ·  " + r.path + (r.exists ? (r.repo ? "" : "  (non è un repository Git)") : "  — non più disponibile (spostata o cancellata)"), title: r.path}));
      const open = el("button", {className: "btn sm", textContent: "Apri", disabled: !r.exists, onclick: async () => { if (closeModal) closeModal(null); if (await setCwd(r.path)) openTool("git"); }});
      row.appendChild(open);
      row.appendChild(el("button", {className: "btn sm", textContent: "Togli dall'elenco", title: "Non cancella nulla dal disco", onclick: async () => { try { await call("repo_recent_remove", {path: r.path}); } catch (e) { toast(e.message); } load(); }}));
      box.appendChild(row);
    });
  }
  load();
  await dialog("Repository recenti", [box, el("div", {className: "note", textContent: "«Togli dall'elenco» non cancella la cartella dal disco."})], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}

/* ---------- Apri repository locale ---------- */
async function openRepoLocal() {
  const p = await askText("Apri repository locale", "Percorso della cartella della repository", cwd || "");
  if (!p || !p.trim()) return;
  let st; try { st = await callJ("git_state", {dir: p.trim()}); } catch (e) { toast(e.message); return; }
  if (!st.git) { toast("Git non è installato."); return; }
  if (!st.repo) { toast("Quella cartella non è una repository Git."); return; }
  if (await setCwd(st.root)) openTool("git");
}

/* ---------- gruppo «Sincronizzazione» di CodeFlow (server remoto) ---------- */
const gitAuthor = async () => {
  const S = SET(); let n = S.gitName, e = S.gitEmail;
  if (!n || !e) {
    const nm = txt("Il tuo nome", n), em = txt("La tua email", e);
    const v = await dialog("Chi sei per Git?", [labelOf("Nome", nm), labelOf("Email", em), el("div", {className: "note", textContent: "Serve al commit di merge del pull. Resta nelle impostazioni."})], [{label: "Annulla", value: null}, {label: "OK", cls: "primary", value: true}]);
    if (!v || !nm.value.trim() || !em.value.trim()) return null;
    n = nm.value.trim(); e = em.value.trim(); setSetting("gitName", n); setSetting("gitEmail", e);
  }
  return {name: n, email: e};
};
const GIT_SEEN = new Set();
function gitExtras(f, st, dir) {
  if (!GIT_SEEN.has(st.root)) { GIT_SEEN.add(st.root); call("repo_recent_add", {path: st.root}).catch(() => {}); }
  const refresh = async () => { await reloadClean(); formGit(f); };
  if (st.health) f.appendChild(el("div", {className: "note", style: "color:var(--err2)", textContent: "⚠ Repository con problemi: " + st.health + ". Non modifico nulla: controlla la cartella .git."}));
  if (!st.remotes.length) {
    f.appendChild(el("div", {className: "note", textContent: "Nessun server remoto collegato: con uno puoi usare Fetch, Pull e Push."}));
    f.appendChild(el("button", {className: "btn primary", textContent: "Collega server remoto…", onclick: () => remoteAdd(dir, f)}));
  } else {
    f.appendChild(el("div", {className: "note", textContent: st.remotes.map((r) => r.name + " → " + r.url).join("\n") + (st.upstream ? "\nIl ramo segue " + st.upstream + " (" + st.ahead + " avanti, " + st.behind + " indietro)" : "\nIl ramo non segue ancora un ramo remoto.")}));
    const tokenField = () => { const user = txt("Utente (facoltativo)"), tk = el("input", {type: "password", autocomplete: "off", spellcheck: false, placeholder: "Token (facoltativo, solo https)"}); return {nodes: [labelOf("Utente", user), labelOf("Token (usato una volta, mai salvato)", tk)], get: () => ({user: user.value.trim(), token: tk.value.trim()}), clear: () => { tk.value = ""; }}; };
    const net = async (op, label) => {
      if (isAnyDirty() && (op === "pull") && !(await confirmBox(label, "Ci sono file con modifiche non salvate nell'editor: salvale prima, il pull può cambiare i file su disco.\n\nContinuare comunque?", "Continua"))) return;
      const tf = tokenField(); const params = {op, dir};
      let ex = [el("details", {}, [el("summary", {textContent: "Accesso con token"}), ...tf.nodes])];
      let snapBox = null;
      if (op === "pull") { const a = await gitAuthor(); if (!a) return; params.name = a.name; params.email = a.email; snapBox = cfSafetyBox(); ex.push(snapBox[1]); }
      if (op === "push") {
        let pv; try { pv = await callJ("git_push_preview", {dir}); } catch (e) { toast(e.message); return; }
        params.head = pv.head;
        const list = el("div", {className: "plist"}, pv.commits.map((c) => el("div", {textContent: c.hash.slice(0, 8) + "  " + c.subject})));
        const kids = [el("p", {textContent: "Stai per PUBBLICARE sul server remoto:"}), el("pre", {textContent: pv.url + "\nramo: " + pv.branch + (pv.new_branch ? "  (nuovo ramo sul server)" : "")}), el("div", {className: "grp", textContent: pv.commits.length + " commit da inviare"}), list];
        if (pv.behind) kids.push(el("div", {className: "note", style: "color:var(--err2)", textContent: "Il server ha " + pv.behind + " commit che non hai: il push verrà probabilmente rifiutato. Fai prima «Pull»."}));
        if (!pv.commits.length) { toast("Non c'è niente da inviare."); return; }
        ex = kids.concat(ex);
      }
      /* il token entra nei parametri solo al momento dell'invio */
      let pv2; try { pv2 = await callJ("net_preview", Object.assign({}, params)); } catch (e) { toast(e.message); return; }
      const go = await dialog(label, [el("p", {textContent: "LoneCode userà Git (reale) con questo comando:"}), el("pre", {textContent: pv2.display}), ...ex, el("div", {className: "note", textContent: "Password e token non vengono salvati da LoneCode."})], [{label: "Annulla", value: false}, {label: "Conferma ed esegui", cls: "primary", value: true}], {wide: true});
      if (!go) return;
      if (snapBox && snapBox[0].checked && !(await cfSafety(op))) return;
      Object.assign(params, tf.get()); tf.clear();
      const r = await gitNetRun(params, pv2.label); params.token = "";
      if (!r.ok) await showText(pv2.label, (r.stopped ? "Operazione annullata." : (r.text || "Operazione non riuscita.")) + "\n\n" + gitHint(r.raw), false);
      else toast(label + ": completato.");
      refresh();
    };
    f.appendChild(el("div", {className: "row2"}, [
      el("button", {className: "btn", textContent: "Aggiungi/togli remoto…", onclick: () => remoteManage(dir, f, st)})
    ]));
    f.appendChild(el("div", {className: "row2"}, [
      el("button", {className: "btn", textContent: "Fetch", title: "Scarica gli aggiornamenti senza toccare i tuoi file", onclick: () => net("fetch", "Fetch")}),
      el("button", {className: "btn", textContent: "Pull", title: "Scarica e unisce gli aggiornamenti", onclick: () => net("pull", "Pull")}),
      el("button", {className: "btn primary", textContent: "Push…", title: "Mostra cosa verrà inviato e chiede conferma", onclick: () => net("push", "Push")})
    ]));
  }
}
/* merge in corso / unione di rami (gruppo «Rami e merge» di CodeFlow) */
function gitMergeBlock(f, st, dir) {
  const refresh = async () => { await reloadClean(); formGit(f); };
  if (st.merging) {
    f.appendChild(el("div", {className: "note", style: "color:var(--err2)", textContent: "Merge in corso: risolvi i conflitti (a destra), poi concludi. Oppure annulla per tornare com'eri prima."}));
    f.appendChild(el("div", {className: "row2"}, [
      el("button", {className: "btn primary", textContent: "Concludi merge", onclick: async () => { const a = await gitAuthor(); if (!a) return; try { toast(await call("git_merge_continue", {dir, author: a.name, email: a.email})); } catch (e) { showMsg(e.message); } refresh(); }}),
      el("button", {className: "btn danger", textContent: "Annulla merge", onclick: async () => { if (!(await confirmBox("Annulla merge", "I file torneranno com'erano prima del merge. Le tue modifiche non salvate nei file in conflitto andranno perse.", "Annulla il merge", true))) return; try { toast(await call("git_merge_abort", {dir, confirm: "1"})); } catch (e) { showMsg(e.message); } refresh(); }})
    ]));
  } else if (st.branches.length > 1) {
    f.appendChild(el("button", {className: "btn", textContent: "Unisci un ramo in questo…", onclick: async () => {
      const sel = el("select", {}, st.branches.filter((b) => b !== st.branch).map((b) => el("option", {value: b, textContent: b})));
      const sb = cfSafetyBox();
      const v = await dialog("Unisci un ramo", [labelOf("Ramo da unire in «" + st.branch + "»", sel), el("div", {className: "note", textContent: "Se ci sono conflitti li risolvi tu, e puoi annullare il merge."}), sb[1]], [{label: "Annulla", value: null}, {label: "Unisci", cls: "primary", value: true}]);
      if (!v) return; const a = await gitAuthor(); if (!a) return;
      if (sb[0].checked && !(await cfSafety("merge-" + sel.value))) return;
      try { toast(await call("git_merge", {dir, name: sel.value, author: a.name, email: a.email, confirm: "1"})); } catch (e) { await showText("Merge", e.message, false); } refresh();
    }}));
  }
}
/* pulsanti per un file in conflitto */
function gitConflictButtons(row, dir, path, st, f) {
  const pick = (ours) => async () => {
    if (isAnyDirty() && !(await confirmBox("Risolvi conflitto", "Hai modifiche non salvate nell'editor: salvale o scartale prima.", "Continua"))) return;
    try { toast(await call("git_resolve", {dir, path, side: ours ? "ours" : "theirs", confirm: "1"})); await reloadClean(); } catch (e) { showMsg(e.message); } formGit(f);
  };
  row.appendChild(el("button", {className: "btn sm", textContent: "Tieni la mia", title: "Scarta la versione in arrivo", onclick: pick(true)}));
  row.appendChild(el("button", {className: "btn sm", textContent: "Tieni la loro", title: "Scarta la tua versione", onclick: pick(false)}));
}

/* ---------- cronologia e differenze tra versioni ---------- */
async function gitHistory(dir) {
  let l; try { l = await callJ("git_log", {dir, max: "200"}); } catch (e) { toast(e.message); return; }
  const box = el("div", {className: "plist"});
  if (!l.length) box.appendChild(el("div", {className: "note", textContent: "Nessun commit."}));
  l.forEach((c, i) => {
    const row = el("div", {className: "row2"});
    row.appendChild(el("span", {className: "path", textContent: c.hash.slice(0, 8) + "  " + c.subject + "  ·  " + c.author + "  ·  " + fmtTime(c.time * 1000), title: c.hash}));
    const view = async (p, title) => { try { const d = await call("git_commit_diff", p); await dialog(title, [diffNode(d)], [{label: "Chiudi", cls: "primary", value: true}], {wide: true}); } catch (e) { toast(e.message); } };
    row.appendChild(el("button", {className: "btn sm", textContent: "Modifiche", onclick: () => view({dir, hash: c.hash}, "Commit " + c.hash.slice(0, 8))}));
    if (i > 0) row.appendChild(el("button", {className: "btn sm", textContent: "Differenze con HEAD", onclick: () => view({dir, hash: l[0].hash, against: c.hash}, c.hash.slice(0, 8) + " → HEAD")}));
    box.appendChild(row);
  });
  await dialog("Cronologia dei commit", [box], [{label: "Chiudi", cls: "primary", value: true}], {wide: true});
}

/* ---------- collegare / togliere un server remoto ---------- */
async function remoteAdd(dir, f) {
  const name = txt("origin", "origin"), url = txt("https://github.com/utente/progetto.git  oppure  git@server:utente/progetto.git");
  const v = await dialog("Collega server remoto", [labelOf("Nome del collegamento", name), labelOf("Indirizzo della repository (https o ssh)", url), el("div", {className: "note", textContent: "Collegare non contatta il server: serve solo a ricordare l'indirizzo. La rete parte solo con Fetch, Pull o Push, dopo la tua conferma."})], [{label: "Annulla", value: null}, {label: "Collega", cls: "primary", value: true}]);
  if (!v) return;
  try { toast(await call("git_remote_add", {dir, name: name.value.trim(), url: url.value.trim()})); } catch (e) { await showText("Collega server remoto", e.message, false); }
  formGit(f);
}
async function remoteManage(dir, f, st) {
  const box = el("div", {className: "plist"});
  st.remotes.forEach((r) => box.appendChild(el("div", {className: "row2"}, [el("span", {className: "path", textContent: r.name + " → " + r.url}), el("button", {className: "btn sm danger", textContent: "Togli", onclick: async () => {
    if (!(await confirmBox("Togli server remoto", "Togli il collegamento «" + r.name + "». I tuoi commit restano; non viene cancellato nulla sul server.", "Togli", true))) return;
    try { toast(await call("git_remote_remove", {dir, name: r.name, confirm: "1"})); } catch (e) { toast(e.message); }
    if (closeModal) closeModal(null); formGit(f);
  }})])));
  const v = await dialog("Server remoti", [box], [{label: "Chiudi", value: false}, {label: "Collega un altro…", cls: "primary", value: true}]);
  if (v) remoteAdd(dir, f);
}

/* ---------- gruppo «Repository» di CodeFlow ---------- */
function utiliRepoGroup(f) {
  f.appendChild(el("div", {className: "grp", textContent: "Repository", style: "margin:2px 0"}));
  f.appendChild(el("button", {className: "btn", textContent: "Clona repository…", title: "Scarica una repository Git (GitHub, GitLab, Bitbucket…)", onclick: () => cloneDialog()}));
  f.appendChild(el("button", {className: "btn", textContent: "Repository recenti…", onclick: () => recentReposDialog()}));
  f.appendChild(el("button", {className: "btn", textContent: "Apri repository locale…", onclick: () => openRepoLocal()}));
  // «Altri strumenti» sta sempre in fondo (order nel contenitore flex), dopo i gruppi di CodeFlow
  f.appendChild(el("div", {style: "order:99;display:flex;flex-direction:column;gap:7px"}, [
    el("div", {className: "grp", textContent: "Altri strumenti", style: "margin:6px 0 2px"}),
    el("button", {className: "btn primary", textContent: "Strumenti: calcolatrice, unità, JSON, XML, SQL, codifiche…", title: "Strumenti per sviluppatori: tutto in locale, senza rete", onclick: () => toolsDialog()}),
    el("button", {className: "btn", textContent: "Dipendenze del progetto…", title: "Elenco dai file Cargo.toml, package.json, requirements.txt, go.mod, .csproj… e comandi per installarle o aggiornarle (con conferma)", onclick: () => depsDialog()}),
    el("button", {className: "btn", textContent: "Installa compilatori…", title: "Python, C/C++, Java, Rust, C#… una casella per linguaggio, installati solo con la tua conferma", onclick: () => compilersInstallDialog(false)}),
    el("button", {className: "btn", textContent: "Crea programma…", title: "Compila il file aperto in versione Release e prepara una cartella da distribuire, con le DLL necessarie", onclick: () => packageDialog()}),
    el("button", {className: "btn", textContent: "Aggiornamenti…", title: "Controlla, scarica e installa nuove versioni di LoneCode (solo quando lo chiedi)", onclick: () => updateDialog()})]));
}
