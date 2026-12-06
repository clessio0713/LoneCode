//! Test di equivalenza: ogni programma Python viene eseguito con Python e, convertito,
//! con il linguaggio di destinazione, con lo stesso input. L'output deve essere identico
//! (e anche l'esito: un programma che finisce con un errore deve finire con un errore).

use super::*;
use std::path::Path;

pub const PROGRAMS: &[(&str, &str, &str)] = &[
    (
        "variabili, tipi e operatori",
        "a = 7\nb = 2\nprint(a + b, a - b, a * b, a / b, a // b, a % b, a ** b)\nprint(-7 // 2, -7 % 2, 7 % -2, 7.5 // 2)\nx = 3.0\nprint(x, x * 2, 1 / 4, 10 / 5, 1e20, 0.00001, 2.5e-7)\nprint(True, False, None, True and False, not True)\nprint(1 < 2 < 3, 3 > 2 > 2, 1 == 1.0)\nc = 10\nc += 5\nc -= 1\nc *= 2\nc //= 3\nprint(c)\n",
        "",
    ),
    (
        "stringhe e f-string",
        "s = \"Ciao Mondo\"\nprint(s.upper(), s.lower(), len(s), s[0], s[-1], s[1:4], s[:4], s[5:])\nprint(s.replace(\"o\", \"0\"), s.split(), \"a,b,,c\".split(\",\"), \"-\".join([\"x\", \"y\"]))\nprint(s.find(\"Mondo\"), s.startswith(\"Ci\"), s.endswith(\"x\"), \"  pad \".strip() + \"|\")\nn = 3\nv = 2.0 / 3\nprint(f\"n={n} v={v:.3f} {n * 2} {'ok'} {v} [{n:5}] [{n:<5}] [{n:05}] [{'ab':>4}]\")\nprint(\"ab\" * 3, str(12) + \"!\", \"x\" in s, \"o\" in s, s.count(\"o\"), \"42\".isdigit(), \"abc\".title())\nprint(repr(\"it's\"), f\"{s!r}\")\n",
        "",
    ),
    (
        "liste, dizionari, cicli e comprensioni",
        "l = [5, 3, 8, 1]\nl.append(7)\nl.insert(0, 9)\nprint(l, len(l), l[-2], sum(l), min(l), max(l), sorted(l), sorted(l, reverse=True))\nl.sort()\nprint(l, l.pop(), l.pop(0), l, 3 in l, 4 not in l, l.index(5))\nq = [x * x for x in range(6) if x % 2 == 0]\nprint(q, [c for c in \"abc\"], list(range(2, 10, 3)), list(range(5, 0, -2)))\nd = {\"uno\": 1, \"due\": 2}\nd[\"tre\"] = 3\nd[\"uno\"] += 10\nprint(d, len(d), \"due\" in d, d.get(\"zero\", 0), d.get(\"tre\"), list(d.keys()), list(d.values()))\nfor k, v in d.items():\n    print(k, v)\nfor i, x in enumerate([\"a\", \"b\"]):\n    print(i, x)\ntot = 0\nfor i in range(10):\n    if i == 7:\n        break\n    if i % 2:\n        continue\n    tot += i\nprint(tot, i)\nm = [[1, 2], [3, 4]]\nprint(m, m[1][0], [[0] * 2] * 2, m == [[1, 2], [3, 4]])\nw = 0\nwhile w < 3:\n    w += 1\nprint(w)\na, b = 1, 2\na, b = b, a\nprint(a, b)\n",
        "",
    ),
    (
        "funzioni e ricorsione",
        "def fatt(n):\n    \"\"\"Fattoriale.\"\"\"\n    if n <= 1:\n        return 1\n    return n * fatt(n - 1)\n\ndef saluta(nome, saluto=\"Ciao\"):\n    return saluto + \", \" + nome\n\ndef media(v: list[float]) -> float:\n    return sum(v) / len(v)\n\ncont = 0\ndef conta():\n    global cont\n    cont += 1\n\nprint(fatt(10), saluta(\"Ada\"), saluta(\"Bob\", saluto=\"Salve\"), media([1.0, 2.0, 4.0]))\nconta()\nconta()\nprint(cont)\nprint(round(2.5), round(3.5), round(2.675, 2), abs(-3), abs(-2.5), max(3, 9, 4), min(2.5, 1.5))\n",
        "",
    ),
    (
        "classi ed ereditarietà",
        "class Animale:\n    def __init__(self, nome):\n        self.nome = nome\n        self.versi = []\n\n    def parla(self):\n        return self.nome + \" fa un verso\"\n\n    def __str__(self):\n        return \"Animale(\" + self.nome + \")\"\n\nclass Cane(Animale):\n    def __init__(self, nome, razza):\n        super().__init__(nome)\n        self.razza = razza\n\n    def parla(self):\n        self.versi.append(\"bau\")\n        return self.nome + \" abbaia\"\n\nc = Cane(\"Rex\", \"pastore\")\na = Animale(\"Gatto\")\nprint(c.parla(), a.parla(), c.razza, c.versi, len(c.versi))\nprint(a)\nprint(str(c))\nzoo = [a, c]\nfor x in zoo:\n    print(x.parla())\n",
        "",
    ),
    (
        "eccezioni",
        "class SaldoErrore(Exception):\n    pass\n\ndef preleva(saldo, x):\n    if x > saldo:\n        raise SaldoErrore(\"saldo insufficiente\")\n    return saldo - x\n\ntry:\n    print(preleva(100, 30))\n    print(preleva(10, 30))\nexcept SaldoErrore as e:\n    print(\"errore:\", e)\nfinally:\n    print(\"fine\")\nfor s in [\"12\", \"x\", \" 7 \"]:\n    try:\n        print(int(s) * 2)\n    except ValueError:\n        print(\"non è un numero:\", s)\ntry:\n    print(1 / 0)\nexcept ZeroDivisionError as e:\n    print(\"divisione:\", e)\ntry:\n    [1, 2][5]\nexcept IndexError:\n    print(\"indice\")\ntry:\n    {\"a\": 1}[\"b\"]\nexcept KeyError as e:\n    print(\"chiave\", e)\ntry:\n    raise ValueError(\"brutto\")\nexcept Exception as e:\n    print(\"generica:\", e)\n",
        "",
    ),
    (
        "input e output",
        "nome = input(\"Come ti chiami? \")\neta = int(input())\naltezza = float(input(\"Altezza: \"))\nprint(\"Ciao\", nome + \"!\", \"tra 10 anni avrai\", eta + 10, \"anni\")\nprint(f\"{altezza:.2f} m\", altezza * 2)\nprint(\"a\", \"b\", sep=\"-\", end=\"|\\n\")\nnumeri = [int(x) for x in input().split()]\nprint(sum(numeri), numeri)\n",
        "Ada\n36\n1.7\n3 4 5\n",
    ),
    (
        "librerie math e programma completo",
        "import math\nfrom math import sqrt\n\ndef primo(n):\n    if n < 2:\n        return False\n    for d in range(2, math.isqrt(n) + 1):\n        if n % d == 0:\n            return False\n    return True\n\ndef main():\n    primi = [n for n in range(30) if primo(n)]\n    print(\"primi:\", primi)\n    print(math.sqrt(16), sqrt(2), math.floor(-2.5), math.ceil(2.1), math.pi, math.gcd(12, 18))\n    voti = {}\n    for nome, voto in [[\"ada\", \"8\"], [\"bob\", \"6\"], [\"ada\", \"10\"]]:\n        voti[nome] = voti.get(nome, 0) + int(voto)\n    print(voti)\n\nif __name__ == \"__main__\":\n    main()\n",
        "",
    ),
    (
        "algoritmi: ordinamento e ricerca binaria",
        "def bubble(v):\n    n = len(v)\n    for i in range(n):\n        for j in range(n - 1 - i):\n            if v[j] > v[j + 1]:\n                v[j], v[j + 1] = v[j + 1], v[j]\n    return v\n\ndef cerca(v, x):\n    lo, hi = 0, len(v) - 1\n    while lo <= hi:\n        mid = (lo + hi) // 2\n        if v[mid] == x:\n            return mid\n        if v[mid] < x:\n            lo = mid + 1\n        else:\n            hi = mid - 1\n    return -1\n\ndef fib(n):\n    a, b = 0, 1\n    for _ in range(n):\n        a, b = b, a + b\n    return a\n\nnumeri = bubble([9, -2, 7, 0, 5, 3])\nprint(numeri, cerca(numeri, 7), cerca(numeri, 4))\nprint([fib(i) for i in range(12)], fib(70))\n",
        "",
    ),
    (
        "conteggio delle parole da input",
        "testo = input().lower()\nconta = {}\nfor p in testo.split():\n    p = p.strip(\".,!?\")\n    if p == \"\":\n        continue\n    conta[p] = conta.get(p, 0) + 1\nparole = sorted(conta.keys())\nfor p in parole:\n    print(p.ljust(8) + str(conta[p]))\nmassimo = max(conta.values())\nprint(\"più frequente:\", [p for p in parole if conta[p] == massimo])\n",
        "Il gatto e il cane, il topo. E poi?\n",
    ),
    (
        "oggetti in una lista e eccezione in un metodo",
        "class Conto:\n    def __init__(self, titolare: str, saldo: float = 0.0):\n        self.titolare = titolare\n        self.saldo = saldo\n        self.movimenti = []\n\n    def versa(self, x: float):\n        if x <= 0:\n            raise ValueError(\"importo non valido\")\n        self.saldo += x\n        self.movimenti.append(x)\n\n    def __str__(self):\n        return f\"{self.titolare}: {self.saldo:.2f} euro ({len(self.movimenti)} movimenti)\"\n\nconti = [Conto(\"Ada\"), Conto(\"Bob\", 10.0)]\nfor c in conti:\n    c.versa(25.5)\ntry:\n    conti[1].versa(-3)\nexcept ValueError as e:\n    print(\"rifiutato:\", e)\nfor c in conti:\n    print(c)\ntotale = 0.0\nfor c in conti:\n    totale += c.saldo\nprint(\"totale\", totale, round(totale / len(conti), 1))\n",
        "",
    ),
    (
        "errore non gestito: esce con un errore come Python",
        "print(\"prima\")\nx = int(\"abc\")\nprint(\"mai\")\n",
        "",
    ),
];

pub fn run(cmd: &str, args: &[&str], dir: &Path, input: &str) -> (String, bool) {
    let o = lonecode_run::run(cmd, args, &crate::runner::cfg(dir, 30, Some(input))).expect("avvio");
    (o.stdout, o.exit_code == Some(0))
}

#[test]
fn python_to_javascript_programs_behave_the_same() {
    let (Some(py), Some(node)) = (
        lonecode_run::find_working("python3"),
        lonecode_run::find_working("node"),
    ) else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("lc_conv_js_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut failures = Vec::new();
    for (i, (name, src, input)) in PROGRAMS.iter().enumerate() {
        let c = convert(src, "py", "js", &Options::default());
        if c.errors() > 0 {
            failures.push(format!("{name}: non convertito: {:?}", c.diags));
            continue;
        }
        let pf = dir.join(format!("p{i}.py"));
        let jf = dir.join(format!("p{i}.js"));
        std::fs::write(&pf, src).unwrap();
        std::fs::write(&jf, &c.code).unwrap();
        let (po, pok) = run(py.to_str().unwrap(), &[pf.to_str().unwrap()], &dir, input);
        let (jo, jok) = run(node.to_str().unwrap(), &[jf.to_str().unwrap()], &dir, input);
        if po != jo || pok != jok {
            failures.push(format!(
                "{name}:\n--- Python ({pok})\n{po}\n--- JavaScript ({jok})\n{jo}\n--- codice\n{}",
                c.code
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn python_to_java_programs_behave_the_same() {
    let (Some(py), Some(javac), Some(java)) = (
        lonecode_run::find_working("python3"),
        lonecode_run::find_working("javac"),
        lonecode_run::find_working("java"),
    ) else {
        return;
    };
    let mut failures = Vec::new();
    for (i, (name, src, input)) in PROGRAMS.iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("lc_conv_java_{}_{i}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = convert(src, "py", "java", &Options::default());
        if c.errors() > 0 {
            failures.push(format!("{name}: non convertito: {:?}", c.diags));
            continue;
        }
        let pf = dir.join("p.py");
        let jf = dir.join("Main.java");
        std::fs::write(&pf, src).unwrap();
        std::fs::write(&jf, &c.code).unwrap();
        let o = lonecode_run::run(
            javac.to_str().unwrap(),
            &["-encoding", "UTF-8", "Main.java"],
            &crate::runner::cfg(&dir, 120, None),
        )
        .unwrap();
        if o.exit_code != Some(0) {
            failures.push(format!(
                "{name}: javac:\n{}\n{}\n--- codice\n{}",
                o.stdout,
                o.stderr,
                numbered(&c.code)
            ));
            continue;
        }
        let (po, pok) = run(py.to_str().unwrap(), &[pf.to_str().unwrap()], &dir, input);
        let (jo, jok) = run(
            java.to_str().unwrap(),
            &["-cp", dir.to_str().unwrap(), "Main"],
            &dir,
            input,
        );
        if po != jo || pok != jok {
            failures.push(format!(
                "{name}:\n--- Python ({pok})\n{po}\n--- Java ({jok})\n{jo}\n--- codice\n{}",
                numbered(&c.code)
            ));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn numbered(s: &str) -> String {
    s.lines()
        .enumerate()
        .filter(|(_, l)| !l.starts_with("        "))
        .map(|(i, l)| format!("{:4} {l}", i + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn unsupported_programs_are_refused_with_the_line() {
    for (src, line, why) in [
        ("import numpy\nprint(1)\n", 1, "numpy"),
        ("x = 1\nwith open('a') as f:\n    pass\n", 2, "with"),
        ("print(eval('1+1'))\n", 1, "eval"),
        ("x = {1: 2}\ny = x.setdefault(1, 3)\n", 2, "setdefault"),
    ] {
        let c = convert(src, "py", "js", &Options::default());
        assert!(c.code.is_empty(), "{src}");
        let d = c.diags.iter().find(|d| d.error).expect("errore");
        assert_eq!(d.line, line, "{src}: {d:?}");
        assert!(d.msg.contains(why), "{src}: {}", d.msg);
    }
    // Java ha i tipi fissi: liste con valori di tipi diversi e min() tra int e float no
    for (src, why) in [
        ("v = [[\"a\", 1], [\"b\", 2]]\nprint(v)\n", "tipi diversi"),
        ("print(min(2.5, 1))\n", "min()"),
    ] {
        let c = convert(src, "py", "java", &Options::default());
        assert!(c.code.is_empty(), "{src}");
        assert!(
            c.diags.iter().any(|d| d.error && d.msg.contains(why)),
            "{src}: {:?}",
            c.diags
        );
    }
    // un linguaggio non supportato come destinazione
    let c = convert("print(1)\n", "py", "cobol", &Options::default());
    assert!(c.code.is_empty() && c.errors() == 1);
}

#[test]
#[ignore]
fn show_js() {
    let i: usize = std::env::var("N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4);
    let c = convert(PROGRAMS[i].1, "py", "js", &Options::default());
    let body = c
        .code
        .split("// ---- fine delle funzioni di supporto ----")
        .last()
        .unwrap();
    println!("{body}\nDIAG {:?}\nCHANGES {:?}", c.diags, c.changes);
}

#[test]
#[ignore]
fn show_file() {
    let src = std::fs::read_to_string(std::env::var("F").unwrap()).unwrap();
    let to = std::env::var("TO").unwrap_or("java".into());
    let c = convert(&src, "py", &to, &Options::default());
    let body = c.code.split("// ---- funzioni di supporto").next().unwrap();
    println!("{body}\nDIAG {:?}\nCHANGES {:?}", c.diags, c.changes);
}

fn params(kv: &[(&str, &str)]) -> crate::actions::Params {
    kv.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn api_lists_targets_from_the_catalog_and_converts_verifies_and_compares() {
    let t = crate::json::parse(
        &api_targets(&params(&[("path", "/x/conti banca.py")]))
            .unwrap()
            .text,
    )
    .unwrap();
    assert_eq!(t.get("lang").unwrap().as_str(), Some("Python"));
    let names: Vec<&str> = t
        .get("targets")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.get("name").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(names, ["JavaScript", "Java"]);
    // Java: la classe deve avere lo stesso nome del file
    assert_eq!(
        t.get("targets")
            .unwrap()
            .idx(1)
            .unwrap()
            .get("file")
            .unwrap()
            .as_str(),
        Some("ContiBanca.java")
    );
    let none =
        crate::json::parse(&api_targets(&params(&[("path", "a.cob")])).unwrap().text).unwrap();
    assert!(none.get("targets").unwrap().as_array().unwrap().is_empty());
    if lonecode_run::find_working("python3").is_none() {
        return;
    }
    let src = "n = int(input())\nprint(n * 2, n / 4)\n";
    for to in ["js", "java"] {
        let tool = if to == "js" { "node" } else { "javac" };
        if lonecode_run::find_working(tool).is_none() {
            continue;
        }
        let r = api_run(&params(&[
            ("path", "/x/doppio.py"),
            ("text", src),
            ("to", to),
            ("compare", "1"),
            ("input", "5\n"),
            ("doc_changes", "1"),
        ]))
        .unwrap()
        .text;
        let j = crate::json::parse(&r).unwrap();
        assert_eq!(j.get("status").unwrap().as_str(), Some("ok"), "{r}");
        let c = j.get("compile").unwrap();
        assert_eq!(c.get("done").unwrap().as_bool(), Some(true));
        assert_eq!(c.get("ok").unwrap().as_bool(), Some(true), "{r}");
        let cmp = j.get("compare").unwrap();
        assert_eq!(cmp.get("same").unwrap().as_bool(), Some(true), "{r}");
        assert_eq!(cmp.get("new").unwrap().as_str(), Some("10 1.25\n"));
        assert!(j
            .get("code")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("Convertito da LoneCode da «doppio.py»"));
    }
    // programma non convertibile: stato «non completata» e nessun codice
    let r = crate::json::parse(
        &api_run(&params(&[
            ("path", "/x/a.py"),
            ("text", "import numpy\n"),
            ("to", "js"),
        ]))
        .unwrap()
        .text,
    )
    .unwrap();
    assert_eq!(r.get("status").unwrap().as_str(), Some("fail"));
    assert_eq!(r.get("code").unwrap().as_str(), Some(""));
    assert!(api_run(&params(&[
        ("path", "/x/a.py"),
        ("text", "  \n"),
        ("to", "js")
    ]))
    .is_err());
}
