/* ===================== Punto 13: tre modalità (Developer, Education, Beginner) =====================
   Un solo programma: la modalità cambia cosa si vede e quanto aiuto arriva, non il codice che lavora. */
const MODES = {
  developer: {label: "Developer", desc: "Per chi programma già: tutti gli strumenti (terminale, debugger, Git, compilazione, sicurezza, snapshot, impostazioni avanzate). È la modalità di sempre."},
  education: {label: "Education", desc: "Per studenti e docenti: tutti gli strumenti, più le spiegazioni degli errori in italiano, gli esempi commentati, i riferimenti rapidi e la guida «Primi passi»."},
  beginner: {label: "Beginner", desc: "Per chi inizia: interfaccia semplificata (si nascondono Git, sicurezza, snapshot, debugger, test), guida passo passo, esempi, spiegazioni degli errori e un suggerimento su cosa fare dopo."}
};
const modeNow = () => (MODES[SET().mode] ? SET().mode : "developer");
const modeExplains = () => modeNow() !== "developer" || !!SET().explainErrors;
/* cosa si vede in ogni modalità (Developer ed Education: tutto) */
const BEGINNER_TOOLS = ["search", "git", "cat"], BEGINNER_RIGHT = ["func", "hist", "prob", "prev", "lab", "flow"];
const toolVisible = (id) => modeNow() !== "beginner" || BEGINNER_TOOLS.includes(id);
const rightVisible = (id) => modeNow() !== "beginner" || BEGINNER_RIGHT.includes(id);

function applyMode() {
  const m = modeNow(); document.body.dataset.mode = m;
  const b = $("modeb"); if (b) { b.textContent = MODES[m].label; b.title = "Modalità " + MODES[m].label + ": clic per cambiare"; }
  if (typeof TOOLS !== "undefined" && typeof tool !== "undefined" && !toolVisible(tool.id)) { tool = TOOLS.find((t) => toolVisible(t.id)); if (typeof buildForm === "function") buildForm(); }
  if (typeof buildTabs === "function") buildTabs();
  if (typeof rtab !== "undefined" && !rightVisible(rtab)) rtab = "func";
  if (typeof renderRight === "function") renderRight();
}
async function modeDialog() {
  const now = modeNow(), box = el("div", {className: "plist"});
  Object.entries(MODES).forEach(([k, m]) => box.appendChild(el("div", {className: k === now ? "on" : "", style: "display:block;padding:8px", onclick: () => closeModal && closeModal(k)}, [el("b", {textContent: (k === now ? "● " : "") + m.label}), el("div", {className: "note", textContent: m.desc})])));
  const v = await dialog("Modalità di utilizzo", [box, el("div", {className: "note", textContent: "Puoi cambiarla quando vuoi: i file, le impostazioni e i progetti restano uguali. È salvata nel profilo attivo."})], [{label: "Chiudi", value: null}], {wide: true});
  if (!v || v === now) return;
  setSetting("mode", v); toast("Modalità " + MODES[v].label + ".");
  if (v === "beginner" && !SET().beginnerSeen) { setSetting("beginnerSeen", true); guideDialog(); }
}

/* ---------- Primi passi: guida passo passo con le azioni vere ---------- */
async function guideDialog() {
  const steps = [
    ["1. Scegli una cartella", "È dove LoneCode salva i tuoi file. Scrivila nel campo in alto a sinistra e premi «Vai», oppure crea un progetto nuovo da un modello.", "Nuovo progetto da modello…", () => newProjectDialog()],
    ["2. Crea un file", "«+ Nuovo file»: scegli il linguaggio (per iniziare va benissimo Python) e un nome. L'estensione giusta si aggiunge da sola.", "Nuovo file…", () => newFileDialog()],
    ["3. Scrivi il codice", "Scrivi nell'editor, o parti da un esempio commentato. Mentre scrivi, LoneCode suggerisce i nomi e, dopo «(», i parametri delle funzioni.", "Apri un esempio…", () => examplesDialog()],
    ["4. Salva", "Ctrl+S oppure il pulsante «Salva». Il pallino ● sulla scheda vuol dire «modifiche non salvate».", "", null],
    ["5. Esegui", "Premi «▶ Esegui» (F5): il risultato compare nel terminale in basso. Se il programma chiede qualcosa, scrivi nel campo sotto e premi Invio.", "", null],
    ["6. Se c'è un errore", "La riga sbagliata viene sottolineata in rosso e il pannello Problemi spiega in italiano cosa vuol dire e cosa provare. F8 porta all'errore.", "Apri il pannello Problemi", () => showRight(true, "prob")]
  ];
  const box = el("div", {});
  steps.forEach(([t, d, bl, fn]) => box.appendChild(el("div", {style: "margin:0 0 10px"}, [el("b", {textContent: t}), el("div", {className: "note", textContent: d})].concat(bl ? [el("button", {className: "btn sm", textContent: bl, onclick: () => { closeModal && closeModal(null); setTimeout(fn, 0); }})] : []))));
  await dialog("Primi passi", [box, el("div", {className: "note", textContent: "La guida si riapre dalla palette dei comandi («Primi passi») o da CodeFlow."})], [{label: "Ho capito", cls: "primary", value: true}], {wide: true});
}

/* ---------- Esempi commentati ---------- */
const EXAMPLES = [
  {lang: "Python", ext: "py", title: "Ciao, chiedi il nome", code: "# Chiede il nome e saluta.\nnome = input(\"Come ti chiami? \")   # input() legge quello che scrivi\nprint(\"Ciao,\", nome)                 # print() scrive sullo schermo\n"},
  {lang: "Python", ext: "py", title: "Somma di numeri con un ciclo", code: "# Somma i numeri da 1 a 10 con un ciclo for.\ntotale = 0\nfor n in range(1, 11):     # range(1, 11) va da 1 a 10\n    totale = totale + n    # le righe rientrate sono «dentro» il ciclo\nprint(\"La somma è\", totale)\n"},
  {lang: "Python", ext: "py", title: "Funzione e condizioni", code: "# Una funzione che dice se un numero è pari.\ndef pari(n):\n    return n % 2 == 0          # % è il resto della divisione\n\nfor x in [3, 8, 15]:\n    if pari(x):\n        print(x, \"è pari\")\n    else:\n        print(x, \"è dispari\")\n"},
  {lang: "Python", ext: "py", title: "Liste e media", code: "# Media dei voti in una lista.\nvoti = [7, 8, 6.5, 9]\nmedia = sum(voti) / len(voti)   # sum = somma, len = quanti sono\nprint(f\"Media: {media:.2f}\")      # :.2f = due cifre decimali\n"},
  {lang: "JavaScript", ext: "js", title: "Ciao mondo e ciclo", code: "// Scrive i numeri da 1 a 5.\nfor (let i = 1; i <= 5; i++) {\n  console.log(\"Numero\", i);   // console.log scrive nel terminale\n}\n"},
  {lang: "C", ext: "c", title: "Ciao, chiedi un numero", code: "#include <stdio.h>   /* serve per printf e scanf */\n\nint main(void) {\n    int n;\n    printf(\"Scrivi un numero: \");\n    if (scanf(\"%d\", &n) != 1) {   /* & = indirizzo della variabile */\n        printf(\"Non era un numero.\\n\");\n        return 1;\n    }\n    printf(\"Il doppio è %d\\n\", n * 2);\n    return 0;                      /* 0 = tutto bene */\n}\n"},
  {lang: "C++", ext: "cpp", title: "Ciao con cin e cout", code: "#include <iostream>\n#include <string>\n\nint main() {\n    std::string nome;\n    std::cout << \"Come ti chiami? \";\n    std::getline(std::cin, nome);   // legge una riga intera\n    std::cout << \"Ciao, \" << nome << \"!\" << std::endl;\n    return 0;\n}\n"},
  {lang: "Java", ext: "java", title: "Ciao mondo (Main.java)", file: "Main.java", code: "// In Java il nome del file deve essere uguale al nome della classe: Main.java\npublic class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Ciao mondo!\");\n        for (int i = 1; i <= 3; i++) {\n            System.out.println(\"Giro \" + i);\n        }\n    }\n}\n"},
  {lang: "C#", ext: "cs", title: "Ciao mondo", code: "// Programma C# minimo (istruzioni principali).\nusing System;\n\nConsole.Write(\"Come ti chiami? \");\nstring nome = Console.ReadLine() ?? \"\";\nConsole.WriteLine($\"Ciao, {nome}!\");\n"},
  {lang: "Rust", ext: "rs", title: "Ciao e variabili", code: "// In Rust le variabili non cambiano, a meno di scrivere «mut».\nfn main() {\n    let nome = \"Rust\";\n    let mut conta = 0;\n    while conta < 3 {\n        conta += 1;\n        println!(\"Ciao {} n.{}\", nome, conta);\n    }\n}\n"},
  {lang: "HTML", ext: "html", title: "Pagina web semplice", code: "<!doctype html>\n<html lang=\"it\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>La mia pagina</title>\n  <style> body { font-family: sans-serif; } h1 { color: darkred; } </style>\n</head>\n<body>\n  <h1>Ciao!</h1>\n  <p>Questa è la mia prima pagina. Apri «Anteprima» per vederla.</p>\n  <button onclick=\"this.textContent = 'Cliccato!'\">Cliccami</button>\n</body>\n</html>\n"}
];
async function examplesDialog() {
  const box = el("div", {className: "plist"});
  EXAMPLES.forEach((x, i) => box.appendChild(el("div", {onclick: () => closeModal && closeModal(i)}, [el("span", {textContent: x.title}), el("small", {textContent: x.lang})])));
  const i = await dialog("Esempi commentati", [box, el("div", {className: "note", textContent: "L'esempio viene creato come file nuovo nella cartella di lavoro (un file esistente non viene mai sovrascritto)."})], [{label: "Chiudi", value: null}], {wide: true});
  if (i == null) return;
  const x = EXAMPLES[i];
  if (!cwd) { showMsg("Scegli prima una cartella di lavoro (campo in alto a sinistra), poi apri l'esempio."); return; }
  const base = x.file ? x.file.replace(/\.\w+$/, "") : "esempio", have = new Set(tabs.map((t) => baseName(t.path)));
  let made = null;
  for (let k = 0; k < 50 && !made; k++) {
    const name = x.file && k === 0 ? x.file : x.file ? base + k + "." + x.ext : base + (k ? "_" + k : "") + "." + x.ext;
    if (x.file && k > 0) { showMsg("Esiste già «" + x.file + "» nella cartella: in Java il file deve chiamarsi come la classe. Apri quello esistente o usa un'altra cartella."); return; }
    if (have.has(name)) continue;
    try { made = await call("create", {dir: cwd, name, kind: "file"}); } catch (e) { if (!/esiste/i.test(e.message)) { showMsg(e.message); return; } }
  }
  if (!made) { showMsg("Non trovo un nome libero per l'esempio."); return; }
  const r = await api("save", {path: made, content: x.code});
  if (!r.ok) { showMsg(r.error); return; }
  await openFile(made); toast("Esempio «" + x.title + "»: premi ▶ Esegui per provarlo.");
}

/* ---------- Modelli di progetto ---------- */
const PROJECT_TEMPLATES = {
  "Vuoto": {},
  "Python (programma)": {"main.py": "def main():\n    print(\"Ciao dal progetto!\")\n\n\nif __name__ == \"__main__\":\n    main()\n", "README.md": "# Progetto Python\n\nAvvia `main.py` con ▶ Esegui.\n"},
  "Python con test": {"calcoli.py": "def somma(a, b):\n    return a + b\n", "test_calcoli.py": "from calcoli import somma\n\n\ndef test_somma():\n    assert somma(2, 3) == 5\n", "main.py": "from calcoli import somma\n\nprint(somma(2, 3))\n", "README.md": "# Progetto Python con test\n\nI test (pytest) si eseguono dal pannello Test.\n"},
  "Pagina web (HTML, CSS, JS)": {"index.html": "<!doctype html>\n<html lang=\"it\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>Il mio sito</title>\n  <link rel=\"stylesheet\" href=\"style.css\">\n</head>\n<body>\n  <h1>Ciao!</h1>\n  <button id=\"b\">Cliccami</button>\n  <script src=\"script.js\"><\/script>\n</body>\n</html>\n", "style.css": "body { font-family: sans-serif; margin: 2rem; }\nh1 { color: #c0392b; }\n", "script.js": "document.getElementById(\"b\").addEventListener(\"click\", (e) => {\n  e.target.textContent = \"Cliccato!\";\n});\n"},
  "C (programma)": {"main.c": "#include <stdio.h>\n\nint main(void) {\n    printf(\"Ciao dal progetto!\\n\");\n    return 0;\n}\n"},
  "C++ (programma)": {"main.cpp": "#include <iostream>\n\nint main() {\n    std::cout << \"Ciao dal progetto!\" << std::endl;\n    return 0;\n}\n"},
  "Java (programma)": {"Main.java": "public class Main {\n    public static void main(String[] args) {\n        System.out.println(\"Ciao dal progetto!\");\n    }\n}\n"},
  "JavaScript (Node.js)": {"main.js": "console.log(\"Ciao dal progetto!\");\n", "package.json": "{\n  \"name\": \"progetto\",\n  \"version\": \"1.0.0\",\n  \"main\": \"main.js\"\n}\n"},
  "Rust (Cargo)": {"Cargo.toml": "[package]\nname = \"progetto\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n", "src/main.rs": "fn main() {\n    println!(\"Ciao dal progetto!\");\n}\n"}
};
async function writeTemplate(dir, files) {
  let first = null; const sep = dir.includes("\\") ? "\\" : "/";
  for (const [rel, content] of Object.entries(files)) {
    const parts = rel.split("/"); let d = dir;
    for (const p of parts.slice(0, -1)) { try { await call("create", {dir: d, name: p, kind: "dir"}); } catch (e) { /* esiste già */ } d = d + sep + p; }
    const path = await call("create", {dir: d, name: parts[parts.length - 1], kind: "file"});
    const r = await api("save", {path, content}); if (!r.ok) throw new Error(r.error);
    if (!first && !/\.(md|json|toml|css)$/.test(rel)) first = path;
  }
  return first;
}

/* ---------- spiegazioni degli errori (in italiano, per chi impara) ---------- */
const ERRX = [
  [/NameError: name '(\w+)' is not defined/, "Usi «$1», ma Python non lo conosce. Forse non l'hai ancora creato (es. $1 = ...), è scritto in modo diverso (maiuscole e minuscole contano) o manca un «import»."],
  [/IndentationError|unexpected indent|expected an indented block|unindent does not match/, "Problema di rientro (gli spazi all'inizio della riga). In Python le righe «dentro» if, for, def devono avere lo stesso rientro, di solito 4 spazi. Non mescolare spazi e tabulazioni."],
  [/was never closed|unexpected EOF|EOF while parsing|unterminated string/i, "Qualcosa è stato aperto e mai chiuso: una parentesi ( [ {, o delle virgolette. Controlla la riga indicata e quelle prima."],
  [/SyntaxError: (invalid syntax|expected ':')/, "Python non capisce questa riga. Controlla: i due punti «:» dopo if, for, while, def; parentesi e virgolette chiuse; «==» per confrontare (non «=»)."],
  [/can only concatenate str|must be str, not int/, "Stai unendo un testo e un numero con «+». Trasforma il numero in testo con str(n), oppure scrivi f\"testo {n}\"."],
  [/unsupported operand type/, "Stai facendo un'operazione tra tipi che non vanno insieme (es. testo + numero, o un valore None). Controlla che le variabili contengano quello che pensi (print aiuta)."],
  [/ZeroDivisionError|division by zero/i, "Divisione per zero: il numero sotto la divisione vale 0. Controlla prima con un if."],
  [/list index out of range|IndexError/, "Chiedi un elemento oltre la fine della lista. Una lista di n elementi ha posizioni da 0 a n-1."],
  [/KeyError: (.+)/, "La chiave $1 non c'è nel dizionario. Controlla come è scritta, oppure usa diz.get(chiave) che non dà errore."],
  [/No module named '([\w.]+)'/, "Il modulo «$1» non è installato (o il nome è sbagliato). Si installa con: pip install $1 (CodeFlow → Dipendenze del progetto)."],
  [/'(\w+)' object has no attribute '(\w+)'/, "I valori di tipo $1 non hanno «$2». Forse il nome è scritto male, oppure la variabile contiene un tipo diverso da quello che pensi."],
  [/invalid literal for int\(\)/, "int() ha ricevuto un testo che non è un numero intero (es. \"ciao\" o \"3.5\"). Controlla cosa è stato scritto, o usa float() per i decimali."],
  [/RecursionError|maximum recursion depth/, "La funzione chiama sé stessa all'infinito: manca (o non viene mai raggiunto) il caso in cui si ferma."],
  [/FileNotFoundError|No such file or directory/, "Il file non c'è nel percorso indicato. Attenzione: il percorso relativo parte dalla cartella in cui gira il programma."],
  [/ReferenceError: (\w+) is not defined/, "Usi «$1» ma JavaScript non lo conosce: va dichiarato prima (let/const) o è scritto in modo diverso."],
  [/Cannot read propert(?:y|ies) of (undefined|null)/, "Stai leggendo una proprietà di un valore $1 (vuoto). Controlla che l'oggetto esista prima di usarlo."],
  [/is not a function/, "Chiami come funzione qualcosa che non lo è: controlla il nome e cosa contiene la variabile."],
  [/SyntaxError: Unexpected token/, "JavaScript trova un simbolo che non si aspetta: spesso una parentesi o una virgola in più o in meno."],
  [/'(\w+)' undeclared|'(\w+)' was not declared in this scope/, "Usi «$1$2» senza averlo dichiarato. In C/C++ ogni variabile si dichiara col tipo prima di usarla (es. int $1$2 = 0;)."],
  [/expected ';'/, "Manca il punto e virgola «;» alla fine di un'istruzione (spesso sulla riga PRIMA di quella indicata)."],
  [/implicit declaration of function '(\w+)'/, "Usi la funzione «$1» senza la sua dichiarazione: manca un #include (es. <stdio.h>, <string.h>, <math.h>) o il nome è sbagliato."],
  [/undefined reference to `?(\w+)/, "Il collegamento non trova «$1»: la funzione è dichiarata ma non scritta, o manca una libreria (per math.h su Linux serve -lm)."],
  [/Segmentation fault|segmentation fault|SIGSEGV/, "Il programma ha letto o scritto memoria che non gli appartiene: un puntatore non inizializzato, un indice oltre la fine di un array, o scanf senza «&»."],
  [/format '%(\w)' expects/, "Il segnaposto %$1 di printf/scanf non corrisponde al tipo della variabile (es. %d per int, %f per double, %s per testo)."],
  [/control reaches end of non-void function/, "La funzione deve restituire un valore, ma in qualche caso arriva alla fine senza «return»."],
  [/cannot find symbol/, "Java non trova questo nome: è scritto male, non è dichiarato, o manca un import."],
  [/class (\w+) is public, should be declared in a file named/, "In Java una classe pubblica deve stare in un file con lo stesso nome: rinomina il file in $1.java."],
  [/incompatible types|cannot implicitly convert|CS0029|mismatched types|E0308/, "Il tipo del valore non è quello atteso (es. testo dove serve un numero). Converti il valore o cambia il tipo della variabile."],
  [/NullPointerException/, "Usi un oggetto che vale null (non creato). Controlla di averlo inizializzato con new."],
  [/ArrayIndexOutOfBounds|index out of bounds/i, "Indice fuori dall'array: le posizioni vanno da 0 a lunghezza-1."],
  [/E0425|cannot find value `(\w+)`/, "Rust non trova «$1»: non è dichiarato con let, è fuori dal blocco { } in cui esiste, o è scritto in modo diverso."],
  [/E0382|borrow of moved value|use of moved value/, "Il valore è stato «spostato» (passato a qualcun altro) e non si può più usare. Passa un riferimento (&valore) o fai una copia con .clone()."],
  [/E0384|cannot assign twice to immutable/, "In Rust le variabili non cambiano se non lo dici: dichiarala con «let mut»."],
  [/E0502|E0499|cannot borrow .* as mutable/, "Regole dei prestiti di Rust: non puoi modificare un valore mentre qualcun altro lo sta usando. Separa le due operazioni o riduci quanto dura il riferimento."],
  [/CS0103|The name '(\w+)' does not exist/, "C# non trova «$1» in questo punto: non è dichiarato o è in un altro blocco."],
  [/CS1002|; expected/, "Manca il punto e virgola «;» alla fine dell'istruzione."],
  [/declared and not used/, "Go non accetta variabili dichiarate e mai usate: usala o togli la dichiarazione."],
  [/imported and not used/, "Go non accetta import non usati: togli quella riga di import."],
  [/undefined: (\w+)/, "Go non trova «$1»: non è dichiarato o è scritto in modo diverso (in Go le maiuscole cambiano anche la visibilità)."],
  [/command not found|is not recognized as an internal or external command|non è riconosciuto come comando/, "Il comando non è installato o non è nel PATH: controlla «Compilatori e interpreti»."]
];
function explainError(msg) {
  for (const [re, t] of ERRX) { const m = re.exec(msg || ""); if (m) return t.replace(/\$(\d)/g, (_, k) => m[+k] || ""); }
  return null;
}

/* ---------- Beginner: suggerimento su cosa fare dopo ---------- */
function beginnerHint(kind) {
  if (modeNow() !== "beginner") return;
  const t = {open: "Suggerimento: scrivi il tuo codice, poi salva con Ctrl+S.", dirty: "Suggerimento: salva con Ctrl+S (il pallino ● = non salvato).", saved: "Suggerimento: premi ▶ Esegui (F5) per provare il programma.", error: "C'è un errore: guarda la riga sottolineata e la spiegazione nel pannello Problemi (F8 per andarci).", ok: "Il programma è finito senza errori. Prova a cambiarlo e a eseguirlo di nuovo!"}[kind];
  if (t) setMsg(t);
}

/* CodeFlow in modalità Beginner: solo gli strumenti utili per imparare (Git resta in Developer/Education) */
function utiliBeginner(f) {
  $("gitb").textContent = "";
  f.appendChild(el("div", {className: "grp", textContent: "Strumenti", style: "margin:2px 0"}));
  f.appendChild(el("button", {className: "btn primary", textContent: "Primi passi", onclick: guideDialog}));
  f.appendChild(el("button", {className: "btn", textContent: "Esempi commentati…", onclick: examplesDialog}));
  f.appendChild(el("button", {className: "btn", textContent: "Calcolatrice, JSON, codifiche…", onclick: () => toolsDialog()}));
  f.appendChild(el("button", {className: "btn", textContent: "Riferimenti rapidi", onclick: () => toolsDialog("Riferimenti rapidi")}));
  f.appendChild(el("button", {className: "btn", textContent: "Converti codice…", title: "Riscrive il programma aperto in un altro linguaggio; l'originale resta com'è", onclick: () => convertCode()}));
  f.appendChild(el("div", {className: "note", textContent: "Modalità Beginner: Git, sicurezza, snapshot e strumenti avanzati sono nascosti. Per vederli: clic su «Beginner» in alto e scegli Developer o Education."}));
}
$("modeb").onclick = modeDialog; $("modeb").onkeydown = (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); modeDialog(); } };
