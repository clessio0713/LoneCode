//! Analisi statica delle vulnerabilità, consapevole del linguaggio.
//!
//! COME FUNZIONA: regole per linguaggio applicate riga per riga, saltando i
//! commenti e il contenuto delle stringhe dove la regola lo richiede. Non è un
//! analizzatore del flusso dei dati: le segnalazioni «Possible» vanno verificate
//! a mano. «Confirmed» solo per costrutti pericolosi per definizione
//! (es. `gets()` in C). Non modifica mai il codice.

use crate::{Certainty, Issue, Severity};

struct Rule {
    id: &'static str,
    langs: &'static [&'static str],
    /// Tutte le parti devono comparire nella riga (fuori dai commenti).
    all: &'static [&'static str],
    /// Almeno una di queste parti deve comparire (se non vuoto).
    any: &'static [&'static str],
    /// Se una di queste compare, la regola non scatta (es. versione sicura).
    unless: &'static [&'static str],
    severity: Severity,
    certainty: Certainty,
    category: &'static str,
    title: &'static str,
    risk: &'static str,
    fix: &'static str,
}

const PY: &[&str] = &["py"];
const JS: &[&str] = &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte"];
const C: &[&str] = &["c", "h", "cpp", "cc", "cxx", "hpp"];
const PHP: &[&str] = &["php"];
const JAVA: &[&str] = &["java", "kt"];
const GO: &[&str] = &["go"];
const RS: &[&str] = &["rs"];
const RB: &[&str] = &["rb"];
const CS: &[&str] = &["cs"];
const SQL_KW: &[&str] = &[
    "SELECT ", "INSERT ", "UPDATE ", "DELETE ", "select ", "insert ", "update ", "delete ",
    " WHERE ", " where ",
];

const RULES: &[Rule] = &[
    // ---------------- Python
    Rule { id: "py-eval", langs: PY, all: &[], any: &["eval(", "exec("], unless: &["literal_eval(", ".eval(", "def eval", "def exec"], severity: Severity::High, certainty: Certainty::Possible, category: "Esecuzione di codice",
        title: "eval()/exec() su dati", risk: "Se il testo arriva dall'utente o da un file, chi lo controlla può eseguire codice arbitrario.", fix: "Usa ast.literal_eval per i dati, oppure un parser specifico; non eseguire testo esterno." },
    Rule { id: "py-pickle", langs: PY, all: &[], any: &["pickle.loads(", "pickle.load(", "cPickle.load"], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "Deserializzazione non sicura",
        title: "pickle.load su dati non fidati", risk: "Caricare un pickle esegue codice: un file manomesso può prendere il controllo del programma.", fix: "Usa JSON per i dati esterni; pickle solo per file creati da te." },
    Rule { id: "py-yaml-load", langs: PY, all: &["yaml.load("], any: &[], unless: &["SafeLoader", "safe_load", "CSafeLoader"], severity: Severity::Medium, certainty: Certainty::Possible, category: "Deserializzazione non sicura",
        title: "yaml.load senza SafeLoader", risk: "Con il loader completo un file YAML può creare oggetti Python arbitrari.", fix: "Usa yaml.safe_load(...)." },
    Rule { id: "py-shell-true", langs: PY, all: &["shell=True"], any: &[], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "Iniezione di comandi",
        title: "subprocess con shell=True", risk: "Se il comando contiene testo dell'utente, si possono aggiungere comandi (es. «; del *»).", fix: "Passa una lista di argomenti e togli shell=True." },
    Rule { id: "py-os-system", langs: PY, all: &[], any: &["os.system(", "os.popen("], unless: &[], severity: Severity::Medium, certainty: Certainty::Possible, category: "Iniezione di comandi",
        title: "os.system/os.popen", risk: "Il comando passa dalla shell: con input esterno è iniettabile.", fix: "Usa subprocess.run([...]) con lista di argomenti." },
    Rule { id: "py-sql-format", langs: PY, all: &["execute("], any: &["f\"", "f'", "\" %", "' %", ".format(", "\" +", "' +"], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "SQL injection",
        title: "Query SQL costruita concatenando testo", risk: "Se un valore viene dall'utente può modificare la query (lettura o cancellazione di dati).", fix: "Usa parametri: cursor.execute(\"... WHERE id = ?\", (valore,))." },
    Rule { id: "py-verify-false", langs: PY, all: &["verify=False"], any: &[], unless: &[], severity: Severity::Medium, certainty: Certainty::Confirmed, category: "Configurazione insicura",
        title: "Verifica TLS disattivata", risk: "Le connessioni HTTPS accettano certificati falsi: possibile intercettazione.", fix: "Togli verify=False; se serve un certificato interno indica il file con verify=\"ca.pem\"." },
    Rule { id: "py-debug-true", langs: PY, all: &[], any: &["DEBUG = True", "DEBUG=True", "debug=True"], unless: &[], severity: Severity::Medium, certainty: Certainty::Possible, category: "Configurazione insicura",
        title: "Modalità debug attiva", risk: "In produzione mostra dettagli interni e, in Flask, una console che esegue codice.", fix: "Leggi DEBUG da una variabile d'ambiente e tienilo spento in produzione." },
    Rule { id: "py-bare-except", langs: PY, all: &["except:"], any: &[], unless: &[], severity: Severity::Low, certainty: Certainty::Possible, category: "Gestione degli errori",
        title: "except senza tipo", risk: "Nasconde ogni errore, anche gravi: i problemi passano inosservati.", fix: "Cattura eccezioni precise (except ValueError:) e registra l'errore." },
    Rule { id: "py-weak-hash", langs: PY, all: &[], any: &["hashlib.md5(", "hashlib.sha1("], unless: &["usedforsecurity=False"], severity: Severity::Low, certainty: Certainty::Possible, category: "API obsolete o rischiose",
        title: "MD5/SHA-1", risk: "Non adatti a password o firme: si trovano collisioni.", fix: "Per password usa bcrypt/argon2/hashlib.scrypt; per impronte sha256." },
    // ---------------- JavaScript / TypeScript
    Rule { id: "js-eval", langs: JS, all: &[], any: &["eval(", "new Function("], unless: &[".eval(", "function eval"], severity: Severity::High, certainty: Certainty::Possible, category: "Esecuzione di codice",
        title: "eval()/new Function()", risk: "Esegue testo come codice: con dati esterni porta a esecuzione arbitraria.", fix: "Usa JSON.parse per i dati; evita di eseguire testo." },
    Rule { id: "js-innerhtml", langs: JS, all: &[], any: &[".innerHTML =", ".innerHTML=", ".outerHTML =", "insertAdjacentHTML("], unless: &["= \"\"", "= ''", "=\"\"", "= ``"], severity: Severity::Medium, certainty: Certainty::Possible, category: "XSS",
        title: "HTML inserito direttamente", risk: "Se il testo contiene dati dell'utente, uno script nascosto può essere eseguito nella pagina (XSS).", fix: "Usa textContent, oppure sanifica con una libreria (es. DOMPurify)." },
    Rule { id: "js-document-write", langs: JS, all: &["document.write("], any: &[], unless: &[], severity: Severity::Medium, certainty: Certainty::Possible, category: "XSS",
        title: "document.write", risk: "Scrive HTML grezzo: con dati esterni è una via per XSS.", fix: "Crea gli elementi con createElement/textContent." },
    Rule { id: "js-dangerous-html", langs: JS, all: &["dangerouslySetInnerHTML"], any: &[], unless: &[], severity: Severity::Medium, certainty: Certainty::Possible, category: "XSS",
        title: "dangerouslySetInnerHTML", risk: "React non protegge questo contenuto: con dati esterni è XSS.", fix: "Sanifica l'HTML o mostra testo semplice." },
    Rule { id: "js-child-exec", langs: JS, all: &[], any: &["exec(`", "execSync(`", "exec(\"", "execSync(\"", "exec('", "execSync('"], unless: &["regex", "RegExp", ".exec(", "db.exec(", "re.exec("], severity: Severity::Medium, certainty: Certainty::Possible, category: "Iniezione di comandi",
        title: "child_process.exec con stringa", risk: "Il comando passa dalla shell: con parti variabili si possono aggiungere comandi.", fix: "Usa execFile/spawn con un array di argomenti." },
    Rule { id: "js-sql-concat", langs: JS, all: &[], any: &["query(`", "query(\"", "query('", "execute(`"], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "SQL injection",
        title: "Query SQL composta come testo", risk: "Se nel testo finiscono valori dell'utente (${...} o +), la query può essere alterata.", fix: "Usa query parametrizzate: db.query(\"... WHERE id = $1\", [id])." },
    Rule { id: "js-tls-off", langs: JS, all: &[], any: &["rejectUnauthorized: false", "rejectUnauthorized:false", "NODE_TLS_REJECT_UNAUTHORIZED"], unless: &[], severity: Severity::Medium, certainty: Certainty::Confirmed, category: "Configurazione insicura",
        title: "Verifica TLS disattivata", risk: "Accetta certificati falsi: possibile intercettazione.", fix: "Lascia la verifica attiva; aggiungi il certificato interno con l'opzione ca." },
    // ---------------- C / C++
    Rule { id: "c-gets", langs: C, all: &["gets("], any: &[], unless: &["fgets(", "gets_s("], severity: Severity::Critical, certainty: Certainty::Confirmed, category: "Funzioni non sicure",
        title: "gets()", risk: "Non controlla la lunghezza: qualunque input lungo sovrascrive la memoria (buffer overflow). È stata rimossa dallo standard C11.", fix: "Usa fgets(buf, sizeof buf, stdin)." },
    Rule { id: "c-strcpy", langs: C, all: &[], any: &["strcpy(", "strcat(", "sprintf(", "vsprintf("], unless: &["strncpy(", "snprintf(", "strcpy_s(", "strcat_s(", "sprintf_s("], severity: Severity::Medium, certainty: Certainty::Possible, category: "Funzioni non sicure",
        title: "strcpy/strcat/sprintf senza limite", risk: "Se il testo è più lungo del buffer, scrive oltre la memoria prevista.", fix: "Usa snprintf o le versioni con dimensione (strncpy + terminatore, strcpy_s)." },
    Rule { id: "c-scanf-s", langs: C, all: &["scanf(\"%s"], any: &[], unless: &[], severity: Severity::High, certainty: Certainty::Confirmed, category: "Funzioni non sicure",
        title: "scanf(\"%s\") senza larghezza", risk: "Legge parole di lunghezza qualsiasi: buffer overflow.", fix: "Indica la larghezza, es. scanf(\"%63s\", buf) per un buffer di 64." },
    Rule { id: "c-system", langs: C, all: &["system("], any: &[], unless: &[], severity: Severity::Medium, certainty: Certainty::Possible, category: "Iniezione di comandi",
        title: "system()", risk: "Passa dalla shell: con testo esterno è iniettabile.", fix: "Usa exec*/CreateProcess con argomenti separati." },
    // ---------------- PHP
    Rule { id: "php-sql", langs: PHP, all: &[], any: &["mysql_query(", "mysqli_query(", "->query("], unless: &["prepare("], severity: Severity::High, certainty: Certainty::Possible, category: "SQL injection",
        title: "Query SQL senza prepared statement", risk: "Con variabili nella stringa ($_GET, $_POST…) la query è alterabile.", fix: "Usa PDO::prepare con segnaposto." },
    Rule { id: "php-echo-input", langs: PHP, all: &["echo"], any: &["$_GET", "$_POST", "$_REQUEST", "$_COOKIE"], unless: &["htmlspecialchars", "htmlentities"], severity: Severity::High, certainty: Certainty::Possible, category: "XSS",
        title: "Input dell'utente stampato senza escape", risk: "Uno script inviato nell'indirizzo viene eseguito nel browser di chi visita (XSS).", fix: "Stampa htmlspecialchars($valore, ENT_QUOTES)." },
    Rule { id: "php-eval", langs: PHP, all: &[], any: &["eval(", "assert($_", "shell_exec(", "passthru("], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "Esecuzione di codice",
        title: "eval/shell_exec", risk: "Esecuzione di codice o comandi: pericolosa con dati esterni.", fix: "Elimina eval; per i comandi usa escapeshellarg o evita la shell." },
    // ---------------- Java / Kotlin
    Rule { id: "java-sql", langs: JAVA, all: &["\" +"], any: &["executeQuery(", "executeUpdate(", "createStatement", "prepareStatement(\""], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "SQL injection",
        title: "Query SQL concatenata", risk: "Valori concatenati nella query permettono di alterarla.", fix: "Usa PreparedStatement con ? e setString/setInt." },
    Rule { id: "java-exec", langs: JAVA, all: &["Runtime.getRuntime().exec("], any: &[], unless: &[], severity: Severity::Medium, certainty: Certainty::Possible, category: "Iniezione di comandi",
        title: "Runtime.exec", risk: "Con testo esterno nel comando si possono eseguire altri programmi.", fix: "Usa ProcessBuilder con argomenti separati e validati." },
    // ---------------- Go
    Rule { id: "go-sql", langs: GO, all: &["fmt.Sprintf("], any: &["Query(", "Exec(", "QueryRow("], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "SQL injection",
        title: "Query SQL costruita con Sprintf", risk: "Valori formattati nella query la rendono alterabile.", fix: "Usa i segnaposto: db.Query(\"... WHERE id = $1\", id)." },
    Rule { id: "go-tls-off", langs: GO, all: &["InsecureSkipVerify: true"], any: &[], unless: &[], severity: Severity::Medium, certainty: Certainty::Confirmed, category: "Configurazione insicura",
        title: "Verifica TLS disattivata", risk: "Accetta certificati falsi: possibile intercettazione.", fix: "Togli InsecureSkipVerify; aggiungi il certificato in RootCAs." },
    // ---------------- Rust
    Rule { id: "rs-tls-off", langs: RS, all: &[], any: &["danger_accept_invalid_certs(true)", "danger_accept_invalid_hostnames(true)"], unless: &[], severity: Severity::Medium, certainty: Certainty::Confirmed, category: "Configurazione insicura",
        title: "Verifica TLS disattivata", risk: "Accetta certificati falsi: possibile intercettazione.", fix: "Togli l'opzione; aggiungi il certificato interno come radice." },
    Rule { id: "rs-shell", langs: RS, all: &["Command::new("], any: &["\"sh\"", "\"cmd\"", "\"bash\"", "\"powershell\""], unless: &[], severity: Severity::Low, certainty: Certainty::Possible, category: "Iniezione di comandi",
        title: "Comando eseguito tramite shell", risk: "Se il testo del comando include dati esterni, è iniettabile.", fix: "Esegui direttamente il programma con .arg() separati." },
    Rule { id: "rs-unsafe", langs: RS, all: &["unsafe {"], any: &[], unless: &[], severity: Severity::Info, certainty: Certainty::Possible, category: "Gestione della memoria",
        title: "Blocco unsafe", risk: "Il compilatore non controlla la sicurezza della memoria qui dentro.", fix: "Documenta perché è sicuro (// SAFETY: …) e riducilo al minimo." },
    // ---------------- Ruby / C#
    Rule { id: "rb-eval", langs: RB, all: &[], any: &["eval(", "instance_eval(", "`#{"], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "Esecuzione di codice",
        title: "eval o comando con interpolazione", risk: "Con dati esterni si esegue codice o comandi arbitrari.", fix: "Evita eval; usa system con argomenti separati." },
    Rule { id: "cs-sql", langs: CS, all: &["\" +"], any: &["SqlCommand(", "ExecuteReader(", "CommandText ="], unless: &[], severity: Severity::High, certainty: Certainty::Possible, category: "SQL injection",
        title: "Query SQL concatenata", risk: "Valori concatenati nella query permettono di alterarla.", fix: "Usa SqlParameter (@id) al posto della concatenazione." },
];

fn comment_prefixes(ext: &str) -> &'static [&'static str] {
    match ext {
        "py" | "rb" | "sh" => &["#"],
        "php" => &["//", "#", "*", "/*"],
        _ => &["//", "*", "/*"],
    }
}

/// Toglie i commenti di fine riga più comuni (senza toccare `//` dentro le stringhe semplici).
fn strip_trailing_comment<'a>(line: &'a str, ext: &str) -> &'a str {
    let marker = if matches!(ext, "py" | "rb") {
        "#"
    } else {
        "//"
    };
    let mut in_s: Option<char> = None;
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        match in_s {
            Some(_) if c == '\\' => i += 1,
            Some(q) if c == q => in_s = None,
            Some(_) => {}
            None if c == '"' || c == '\'' || c == '`' => in_s = Some(c),
            None if line[i..].starts_with(marker)
                && !(marker == "//" && i > 0 && b[i - 1] == b':') =>
            {
                return &line[..i]
            }
            None => {}
        }
        i += 1;
    }
    line
}

/// Analizza un file. `ext` è l'estensione in minuscolo; `rel` il percorso da mostrare.
pub fn analyze(ext: &str, rel: &str, text: &str) -> Vec<Issue> {
    let rules: Vec<&Rule> = RULES.iter().filter(|r| r.langs.contains(&ext)).collect();
    if rules.is_empty() {
        return Vec::new();
    }
    let cps = comment_prefixes(ext);
    let mut out = Vec::new();
    let mut in_block = false;
    for (i, raw) in text.lines().enumerate() {
        if raw.len() > 4000 {
            continue;
        }
        let t = raw.trim_start();
        // commenti a blocco /* ... */ e docstring semplici non vengono analizzati
        if in_block {
            if t.contains("*/") {
                in_block = false;
            }
            continue;
        }
        if t.starts_with("/*") && !t.contains("*/") && ext != "py" {
            in_block = true;
            continue;
        }
        if cps.iter().any(|p| t.starts_with(p)) {
            continue;
        }
        let line = strip_trailing_comment(raw, ext);
        for r in &rules {
            let all_ok = r.all.iter().all(|p| line.contains(p));
            let any_ok = r.any.is_empty() || r.any.iter().any(|p| line.contains(p));
            if !all_ok || !any_ok || r.unless.iter().any(|p| line.contains(p)) {
                continue;
            }
            // le regole SQL per JS/Go/Java/C# richiedono una vera parola chiave SQL
            if r.category == "SQL injection" && !SQL_KW.iter().any(|k| line.contains(k)) {
                continue;
            }
            if r.id == "js-sql-concat"
                && !(line.contains("${") || line.contains("\" +") || line.contains("' +"))
            {
                continue;
            }
            if r.id == "php-sql" && !line.contains('$') {
                continue;
            }
            // parola intera: «myeval(» o «retrieval(» non sono eval(
            if matches!(
                r.id,
                "py-eval" | "js-eval" | "c-gets" | "c-system" | "php-eval" | "rb-eval"
            ) {
                let hit = r
                    .all
                    .iter()
                    .chain(r.any.iter())
                    .filter_map(|p| line.find(p).map(|pos| (pos, p)))
                    .min();
                if let Some((pos, _)) = hit {
                    if line[..pos]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
                    {
                        continue;
                    }
                }
            }
            let snippet: String = line.trim().chars().take(120).collect();
            out.push(Issue {
                area: "code",
                rule: r.id,
                severity: r.severity,
                certainty: r.certainty,
                file: rel.to_string(),
                line: i + 1,
                title: format!("{} — {}", r.category, r.title),
                risk: r.risk.to_string(),
                fix: r.fix.to_string(),
                preview: crate::redact(&snippet),
            });
        }
    }
    out
}

/// Estensioni per cui esistono regole.
pub fn supported(ext: &str) -> bool {
    RULES.iter().any(|r| r.langs.contains(&ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ext: &str, code: &str) -> Vec<&'static str> {
        analyze(ext, "f", code).iter().map(|i| i.rule).collect()
    }

    #[test]
    fn finds_simulated_vulnerabilities_per_language() {
        assert_eq!(
            ids("py", "cur.execute(f\"SELECT * FROM u WHERE id={uid}\")"),
            vec!["py-sql-format"]
        );
        assert_eq!(ids("py", "x = eval(input())"), vec!["py-eval"]);
        assert_eq!(
            ids("py", "subprocess.run(cmd, shell=True)"),
            vec!["py-shell-true"]
        );
        assert_eq!(ids("py", "d = yaml.load(f)"), vec!["py-yaml-load"]);
        assert_eq!(ids("js", "el.innerHTML = userText;"), vec!["js-innerhtml"]);
        assert_eq!(
            ids("ts", "db.query(`SELECT * FROM t WHERE id=${id}`)"),
            vec!["js-sql-concat"]
        );
        assert_eq!(ids("c", "gets(buf);"), vec!["c-gets"]);
        assert_eq!(ids("cpp", "strcpy(dst, src);"), vec!["c-strcpy"]);
        assert_eq!(ids("php", "echo $_GET['q'];"), vec!["php-echo-input"]);
        assert_eq!(
            ids(
                "go",
                "db.Query(fmt.Sprintf(\"SELECT * FROM t WHERE id=%s\", id))"
            ),
            vec!["go-sql"]
        );
        assert_eq!(
            ids(
                "java",
                "st.executeQuery(\"SELECT * FROM t WHERE n='\" + name + \"'\");"
            ),
            vec!["java-sql"]
        );
        let g = analyze("c", "x.c", "gets(b);");
        assert_eq!(
            (g[0].severity, g[0].certainty, g[0].line),
            (Severity::Critical, Certainty::Confirmed, 1)
        );
    }

    #[test]
    fn safe_variants_and_comments_are_not_reported() {
        assert!(ids("py", "cur.execute(\"SELECT * FROM u WHERE id=?\", (uid,))").is_empty());
        assert!(ids("py", "v = ast.literal_eval(s)").is_empty());
        assert!(ids("py", "d = yaml.load(f, Loader=yaml.SafeLoader)").is_empty());
        assert!(ids("py", "# x = eval(input())").is_empty());
        assert!(ids("py", "x = 1  # non usare eval(input())").is_empty());
        assert!(ids("py", "r = retrieval(q)").is_empty());
        assert!(ids("js", "el.textContent = userText;").is_empty());
        assert!(ids("js", "el.innerHTML = \"\";").is_empty());
        assert!(ids("js", "// el.innerHTML = x").is_empty());
        assert!(ids("js", "const m = /a/.exec(s);").is_empty());
        assert!(ids("c", "fgets(buf, sizeof buf, stdin);").is_empty());
        assert!(ids("c", "snprintf(b, n, \"%s\", s);").is_empty());
        assert!(ids("c", "/*\n gets(b);\n*/").is_empty());
        assert!(ids("php", "echo htmlspecialchars($_GET['q']);").is_empty());
        assert!(
            ids("ts", "db.query(\"SELECT 1\")").is_empty(),
            "nessun valore concatenato"
        );
        assert!(ids("txt", "eval(x)").is_empty(), "linguaggio senza regole");
    }

    #[test]
    fn previews_never_show_full_secrets() {
        let tok = format!("ghp_{}", "z".repeat(36));
        let i = analyze(
            "py",
            "a.py",
            &format!("cur.execute(f\"SELECT '{tok}' {{x}}\")"),
        );
        assert!(!i.is_empty() && !i[0].preview.contains(&tok));
    }
}
