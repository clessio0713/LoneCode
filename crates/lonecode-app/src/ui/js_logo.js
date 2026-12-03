/* ---------- logo colorato in base al linguaggio (palette e categorie arrivano da logo.rs) ---------- */
const LG = {palList: [], pal: {}, ext: {}, custom: [], key: null};
async function loadLogo() {
  try {
    const m = await callJ("logo_map");
    LG.palList = m.palette; LG.pal = {}; m.palette.forEach((p) => { LG.pal[p.id] = p.hex; });
    LG.ext = m.exts; LG.custom = m.custom;
  } catch (e) { /* senza tabella resta il logo originale */ }
  LG.key = null; logoUpdate();
}
const logoCats = (ext) => { const e = LG.ext[(ext || "").toLowerCase()]; return e && e.c.length ? e.c.slice(0, 3) : null; };
const logoNames = (cats) => cats.map((c) => (LG.palList.find((p) => p.id === c) || {name: c}).name).join(" + ");
/* sezioni nette (stessi punti di arresto = nessuna sfumatura): 1 colore pieno, 2 metà, 3 terzi.
   Il taglio è in diagonale e va da dove inizia a dove finisce la sagoma (misurato su logo-mask.png), così le sezioni sono ben visibili. */
const LOGO_SPAN = [0.28, 0.786];
function logoEdges(n) { return Array.from({length: n + 1}, (_, i) => i === 0 ? 0 : i === n ? 1 : LOGO_SPAN[0] + (LOGO_SPAN[1] - LOGO_SPAN[0]) * i / n); }
function logoStops(cats) {
  const n = cats.length, cols = cats.map((c) => LG.pal[c]), e = logoEdges(n);
  return {n, cols, e, css: n === 1 ? cols[0] : "linear-gradient(135deg," + cols.map((c, i) => c + " " + (e[i] * 100).toFixed(2) + "% " + (e[i + 1] * 100).toFixed(2) + "%").join(",") + ")"};
}
function logoFavicon(cats) {
  const link = document.querySelector("link[rel=icon]"); if (!link) return;
  if (!cats) { link.href = "/logo.png"; return; }
  const img = new Image();
  img.onload = () => {
    try {
      const c = document.createElement("canvas"); c.width = c.height = 64; const x = c.getContext("2d");
      x.drawImage(img, 0, 0, 64, 64); x.globalCompositeOperation = "source-in";
      const s = logoStops(cats);
      if (s.n === 1) x.fillStyle = s.cols[0];
      else { const g = x.createLinearGradient(0, 0, 64, 64); s.cols.forEach((col, i) => { g.addColorStop(s.e[i], col); g.addColorStop(s.e[i + 1], col); }); x.fillStyle = g; }
      x.fillRect(0, 0, 64, 64); link.href = c.toDataURL("image/png");
    } catch (e) { link.href = "/logo.png"; }
  };
  img.src = "/logo-mask.png";
}
/* Chiamata a ogni cambio di scheda/file/linguaggio (da status() e showTab()). Senza linguaggio riconosciuto: logo originale. */
function logoUpdate() {
  const t = curTab(), cats = t ? logoCats(t.ext) : null, key = cats ? cats.join(",") : "";
  if (key === LG.key) return;
  LG.key = key;
  document.querySelectorAll("img.lgimg").forEach((img) => {
    let m = img.nextElementSibling; if (!(m && m.classList.contains("lgm"))) { m = el("span", {className: "lgm"}); img.after(m); }
    if (cats) { const s = logoStops(cats); m.style.background = s.css; m.style.display = "inline-block"; m.setAttribute("role", "img"); m.setAttribute("aria-label", "Logo LoneCode, " + logoNames(cats)); img.style.display = "none"; }
    else { m.style.display = "none"; img.style.display = ""; }
  });
  logoFavicon(cats);
  const sl = $("slang"); if (sl) sl.title = (cats ? "Colori del logo: " + logoNames(cats) + ". " : "") + "Clic per cambiare il linguaggio di questa scheda";
}

/* ---------- cambio manuale del linguaggio (solo per la scheda: il file non cambia) ---------- */
async function pickLang() {
  const t = curTab(); if (!t) { toast("Apri un file per cambiarne il linguaggio."); return; }
  const auto = extOf(t.path), sel = el("select", {ariaLabel: "Linguaggio"});
  sel.appendChild(el("option", {value: "", textContent: "Automatico (dall'estensione del file)"}));
  const items = CAT.langs.map((l) => [l.name, l.ext]);
  LG.custom.forEach((c) => { if (c.exts[0]) items.push([c.name + " (aggiunto da te)", c.exts[0]]); });
  items.sort((a, b) => a[0].localeCompare(b[0])).forEach(([n, e]) => sel.appendChild(el("option", {value: e, textContent: n + "  (." + e + ")"})));
  sel.value = t.ext !== auto ? t.ext : ""; if (sel.selectedIndex < 0) sel.value = "";
  const prev = el("div", {className: "note"});
  const upd = () => { const c = logoCats(sel.value || auto); prev.textContent = c ? "Colori del logo: " + logoNames(c) : "Nessun linguaggio riconosciuto: logo originale."; };
  sel.onchange = upd; upd();
  const v = await dialog("Linguaggio di questa scheda", [el("label", {className: "fld"}, ["Linguaggio", sel]), prev, el("div", {className: "note", textContent: "Cambia i colori del testo e del logo finché la scheda è aperta. Il file e la sua estensione non cambiano."})], [{label: "Annulla", value: null}, {label: "Applica", cls: "primary", value: true}]);
  if (!v) return;
  t.ext = sel.value || auto; LG.key = null; schedulePaint(); status(); logoUpdate();
}

/* ---------- linguaggi aggiunti dall'utente: estensioni e categorie (salvate su disco) ---------- */
function logoPicker(pre) {
  const boxes = LG.palList.map((p) => { const [i, l] = chk(""); i.value = p.id; i.checked = pre.includes(p.id); l.appendChild(el("span", {style: "display:inline-block;width:12px;height:12px;border-radius:3px;margin:0 6px;background:" + p.hex})); l.appendChild(document.createTextNode(p.name)); return [i, l]; });
  const note = el("div", {className: "note"});
  const upd = () => { const c = boxes.filter(([i]) => i.checked).map(([i]) => i.value); note.textContent = c.length ? "Il logo userà: " + logoNames(c) : "Nessuna categoria: il logo resta quello originale."; };
  boxes.forEach(([i]) => { i.onchange = () => { if (boxes.filter(([x]) => x.checked).length > 3) { i.checked = false; toast("Al massimo 3 categorie (il logo usa al massimo 3 colori)."); } upd(); }; }); upd();
  return {nodes: [el("div", {className: "note", textContent: "Categorie (da 1 a 3): decidono i colori del logo"}), ...boxes.map((b) => b[1]), note], value: () => boxes.filter(([i]) => i.checked).map(([i]) => i.value).join(",")};
}
async function customLangDialog() {
  if (!LG.palList.length) await loadLogo();
  const f = (label, ph) => { const i = el("input", {type: "text", spellcheck: false, placeholder: ph}); return [i, el("label", {className: "fld"}, [label, i])]; };
  const [name, nameL] = f("Nome del linguaggio", "es. MioLang"), [prog, progL] = f("Comando da cercare nel PATH", "es. miolang"), [exts, extL] = f("Estensioni dei file (separate da virgola)", "es. mio, ml2");
  const [url, urlL] = f("Link di download (facoltativo, https://…)", ""), [wg, wgL] = f("ID winget (facoltativo)", "es. Vendor.Programma");
  const pk = logoPicker([]);
  const v = await dialog("Aggiungi linguaggio", [nameL, progL, extL, ...pk.nodes, urlL, wgL], [{label: "Annulla", value: null}, {label: "Aggiungi", cls: "primary", value: true}], {wide: true});
  if (!v) return false;
  const r = await api("lang_add", {name: name.value, program: prog.value, exts: exts.value, cats: pk.value(), url: url.value, winget: wg.value});
  await loadLogo(); await loadCatalog(); doneMsg(r);
  if (!r.ok) { await showMsg(r.error); return false; }
  return true;
}
async function customLangColors(name) {
  const c = LG.custom.find((x) => x.name === name); if (!c) return;
  const ex = el("input", {type: "text", spellcheck: false, value: c.exts.join(", ")}), pk = logoPicker(c.cats);
  const v = await dialog("Colori e file di «" + name + "»", [el("label", {className: "fld"}, ["Estensioni dei file (separate da virgola)", ex]), ...pk.nodes], [{label: "Annulla", value: null}, {label: "Salva", cls: "primary", value: true}], {wide: true});
  if (!v) return;
  const r = await api("lang_logo", {name, exts: ex.value, cats: pk.value()});
  await loadLogo(); doneMsg(r); if (!r.ok) await showMsg(r.error);
}
$("slang").setAttribute("role", "button"); $("slang").tabIndex = 0; $("slang").classList.add("lnk");
$("slang").onclick = pickLang; $("slang").onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); pickLang(); } };
