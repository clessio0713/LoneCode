//! Espressioni regolari essenziali (solo libreria standard), una riga alla volta.
//!
//! Supporta: letterali, `.`, classi `[a-z]` `[^...]`, `\d \w \s \D \W \S`,
//! `\b \B`, ancore `^ $`, gruppi `( )` e `(?: )`, alternative `|`,
//! quantificatori `* + ? {n} {n,} {n,m}` anche «pigri» (`*?`, `+?`…).
//! NON supporta: riferimenti all'indietro, lookahead/lookbehind, flag inline,
//! ricerche su più righe. Un limite di passi impedisce che un'espressione
//! patologica (es. `(a*)*b`) blocchi LoneCode: in quel caso la ricerca si ferma
//! con un errore chiaro invece di bloccarsi.

use std::cell::Cell;

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Char(char),
    Any,
    Class {
        items: Vec<ClassItem>,
        neg: bool,
    },
    Start,
    End,
    WordB(bool),
    Group(Vec<Vec<Node>>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: usize,
        greedy: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
enum ClassItem {
    Range(char, char),
    Digit(bool),
    Word(bool),
    Space(bool),
}

#[derive(Debug, Clone)]
pub struct Regex {
    alts: Vec<Vec<Node>>,
    ci: bool,
}

pub const STEP_LIMIT: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegexError {
    Syntax(String),
    TooComplex,
}

impl std::fmt::Display for RegexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegexError::Syntax(s) => write!(f, "espressione regolare non valida: {s}"),
            RegexError::TooComplex => write!(
                f,
                "espressione regolare troppo complessa (ricerca fermata per non bloccare LoneCode)"
            ),
        }
    }
}

struct Parser<'a> {
    c: Vec<char>,
    i: usize,
    _s: &'a str,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn err<T>(&self, m: &str) -> Result<T, RegexError> {
        Err(RegexError::Syntax(format!(
            "{m} (posizione {})",
            self.i + 1
        )))
    }
    fn alts(&mut self, depth: usize) -> Result<Vec<Vec<Node>>, RegexError> {
        if depth > 50 {
            return self.err("troppi gruppi annidati");
        }
        let mut alts = vec![self.seq(depth)?];
        while self.peek() == Some('|') {
            self.i += 1;
            alts.push(self.seq(depth)?);
        }
        Ok(alts)
    }
    fn seq(&mut self, depth: usize) -> Result<Vec<Node>, RegexError> {
        let mut v = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom(depth)?;
            let atom = self.quant(atom)?;
            v.push(atom);
        }
        Ok(v)
    }
    fn num(&mut self) -> Option<usize> {
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == s {
            return None;
        }
        self.c[s..self.i]
            .iter()
            .collect::<String>()
            .parse()
            .ok()
            .filter(|n| *n <= 1000)
    }
    fn quant(&mut self, atom: Node) -> Result<Node, RegexError> {
        let (min, max) = match self.peek() {
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('?') => (0, 1),
            Some('{') => {
                let save = self.i;
                self.i += 1;
                let Some(a) = self.num() else {
                    self.i = save;
                    return Ok(atom);
                };
                let b = if self.peek() == Some(',') {
                    self.i += 1;
                    if self.peek() == Some('}') {
                        usize::MAX
                    } else {
                        self.num()
                            .ok_or_else(|| RegexError::Syntax("numero mancante in {n,m}".into()))?
                    }
                } else {
                    a
                };
                if self.peek() != Some('}') {
                    return self.err("manca la '}'");
                }
                if b < a {
                    return self.err("{n,m} con m minore di n");
                }
                (a, b)
            }
            _ => return Ok(atom),
        };
        if matches!(atom, Node::Start | Node::End | Node::WordB(_)) {
            return self.err("quantificatore dopo un'ancora");
        }
        self.i += 1;
        let greedy = if self.peek() == Some('?') {
            self.i += 1;
            false
        } else {
            true
        };
        if matches!(self.peek(), Some('*' | '+' | '?')) {
            return self.err("quantificatori consecutivi");
        }
        Ok(Node::Repeat {
            node: Box::new(atom),
            min,
            max,
            greedy,
        })
    }
    fn escape_class(c: char) -> Option<ClassItem> {
        Some(match c {
            'd' => ClassItem::Digit(false),
            'D' => ClassItem::Digit(true),
            'w' => ClassItem::Word(false),
            'W' => ClassItem::Word(true),
            's' => ClassItem::Space(false),
            'S' => ClassItem::Space(true),
            _ => return None,
        })
    }
    fn escaped_char(c: char) -> char {
        match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            o => o,
        }
    }
    fn atom(&mut self, depth: usize) -> Result<Node, RegexError> {
        let c = self.peek().unwrap();
        self.i += 1;
        Ok(match c {
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '*' | '+' | '?' => return self.err("quantificatore senza niente prima"),
            '(' => {
                if self.peek() == Some('?') {
                    if self.c.get(self.i + 1) == Some(&':') {
                        self.i += 2;
                    } else {
                        return self.err("costrutto (? non supportato");
                    }
                }
                let a = self.alts(depth + 1)?;
                if self.peek() != Some(')') {
                    return self.err("manca la ')'");
                }
                self.i += 1;
                Node::Group(a)
            }
            '[' => self.class()?,
            '\\' => {
                let Some(e) = self.peek() else {
                    return self.err("'\\' alla fine");
                };
                self.i += 1;
                if let Some(ci) = Self::escape_class(e) {
                    Node::Class {
                        items: vec![ci],
                        neg: false,
                    }
                } else if e == 'b' || e == 'B' {
                    Node::WordB(e == 'B')
                } else if e.is_ascii_digit() && e != '0' {
                    return self.err("riferimenti all'indietro non supportati");
                } else {
                    Node::Char(Self::escaped_char(e))
                }
            }
            o => Node::Char(o),
        })
    }
    fn class(&mut self) -> Result<Node, RegexError> {
        let mut neg = false;
        if self.peek() == Some('^') {
            neg = true;
            self.i += 1;
        }
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(c) = self.peek() else {
                return self.err("manca la ']'");
            };
            self.i += 1;
            if c == ']' && !first {
                break;
            }
            first = false;
            let lo = if c == '\\' {
                let Some(e) = self.peek() else {
                    return self.err("'\\' alla fine");
                };
                self.i += 1;
                if let Some(ci) = Self::escape_class(e) {
                    items.push(ci);
                    continue;
                }
                Self::escaped_char(e)
            } else {
                c
            };
            if self.peek() == Some('-') && self.c.get(self.i + 1).is_some_and(|&n| n != ']') {
                self.i += 1;
                let mut hi = self.peek().unwrap();
                self.i += 1;
                if hi == '\\' {
                    hi = Self::escaped_char(
                        self.peek()
                            .ok_or_else(|| RegexError::Syntax("'\\' alla fine".into()))?,
                    );
                    self.i += 1;
                }
                if hi < lo {
                    return self.err("intervallo al contrario");
                }
                items.push(ClassItem::Range(lo, hi));
            } else {
                items.push(ClassItem::Range(lo, lo));
            }
        }
        Ok(Node::Class { items, neg })
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

struct Run<'a> {
    t: &'a [char],
    ci: bool,
    steps: Cell<usize>,
}

impl Run<'_> {
    fn tick(&self) -> bool {
        let s = self.steps.get() + 1;
        self.steps.set(s);
        s <= STEP_LIMIT
    }
    fn class_has(&self, items: &[ClassItem], c: char) -> bool {
        items.iter().any(|it| match *it {
            ClassItem::Range(a, b) => {
                (a..=b).contains(&c)
                    || (self.ci
                        && ((a..=b).contains(&fold(c))
                            || c.to_uppercase()
                                .next()
                                .is_some_and(|u| (a..=b).contains(&u))))
            }
            ClassItem::Digit(n) => c.is_ascii_digit() != n,
            ClassItem::Word(n) => is_word(c) != n,
            ClassItem::Space(n) => c.is_whitespace() != n,
        })
    }
    fn seq(&self, s: &[Node], pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        if !self.tick() {
            return false;
        }
        match s.split_first() {
            None => k(pos),
            Some((n, rest)) => self.node(n, pos, &mut |p| self.seq(rest, p, k)),
        }
    }
    fn node(&self, n: &Node, pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        let t = self.t;
        match n {
            Node::Char(c) => {
                pos < t.len()
                    && (t[pos] == *c || (self.ci && fold(t[pos]) == fold(*c)))
                    && k(pos + 1)
            }
            Node::Any => pos < t.len() && k(pos + 1),
            Node::Class { items, neg } => {
                pos < t.len() && self.class_has(items, t[pos]) != *neg && k(pos + 1)
            }
            Node::Start => pos == 0 && k(pos),
            Node::End => pos == t.len() && k(pos),
            Node::WordB(neg) => {
                let a = pos > 0 && is_word(t[pos - 1]);
                let b = pos < t.len() && is_word(t[pos]);
                ((a != b) != *neg) && k(pos)
            }
            Node::Group(alts) => alts.iter().any(|a| self.seq(a, pos, k)),
            Node::Repeat {
                node,
                min,
                max,
                greedy,
            } => self.rep(node, *min, *max, *greedy, pos, 0, k),
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn rep(
        &self,
        n: &Node,
        min: usize,
        max: usize,
        greedy: bool,
        pos: usize,
        count: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        if !self.tick() {
            return false;
        }
        if count >= min && !greedy && k(pos) {
            return true;
        }
        if count < max
            && self.node(n, pos, &mut |p| {
                (p != pos || count < min) && self.rep(n, min, max, greedy, p, count + 1, k)
            })
        {
            return true;
        }
        count >= min && greedy && k(pos)
    }
}

impl Regex {
    pub fn new(pattern: &str, case_insensitive: bool) -> Result<Regex, RegexError> {
        if pattern.is_empty() {
            return Err(RegexError::Syntax("espressione vuota".into()));
        }
        if pattern.chars().count() > 1000 {
            return Err(RegexError::Syntax("espressione troppo lunga".into()));
        }
        let mut p = Parser {
            c: pattern.chars().collect(),
            i: 0,
            _s: pattern,
        };
        let alts = p.alts(0)?;
        if p.i < p.c.len() {
            return p.err("')' senza '('");
        }
        Ok(Regex {
            alts,
            ci: case_insensitive,
        })
    }

    /// Corrispondenze non vuote e non sovrapposte in una riga, come intervalli in CARATTERI.
    pub fn find_in_line(&self, line: &[char]) -> Result<Vec<(usize, usize)>, RegexError> {
        let run = Run {
            t: line,
            ci: self.ci,
            steps: Cell::new(0),
        };
        let mut out = Vec::new();
        let mut start = 0;
        let g = Node::Group(self.alts.clone());
        while start <= line.len() {
            let mut end = None;
            run.node(&g, start, &mut |p| {
                end = Some(p);
                true
            });
            if run.steps.get() > STEP_LIMIT {
                return Err(RegexError::TooComplex);
            }
            match end {
                Some(e) if e > start => {
                    out.push((start, e));
                    start = e;
                }
                _ => start += 1,
            }
        }
        Ok(out)
    }

    pub fn is_match(&self, line: &str) -> Result<bool, RegexError> {
        let c: Vec<char> = line.chars().collect();
        Ok(!self.find_in_line(&c)?.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(p: &str, t: &str) -> Vec<String> {
        let r = Regex::new(p, false).unwrap();
        let c: Vec<char> = t.chars().collect();
        r.find_in_line(&c)
            .unwrap()
            .into_iter()
            .map(|(a, b)| c[a..b].iter().collect())
            .collect()
    }

    #[test]
    fn basic_constructs() {
        assert_eq!(all("a.c", "abc axc ac"), vec!["abc", "axc"]);
        assert_eq!(all(r"\d+", "x12 y345"), vec!["12", "345"]);
        assert_eq!(all("colou?r", "color colour"), vec!["color", "colour"]);
        assert_eq!(all("^ab", "abab"), vec!["ab"]);
        assert_eq!(all("ab$", "abab"), vec!["ab"]);
        assert_eq!(all(r"\bfoo\b", "foo foobar _foo foo"), vec!["foo", "foo"]);
        assert_eq!(all("[a-c]+", "xxabcaxbb"), vec!["abca", "bb"]);
        assert_eq!(all("[^0-9 ]+", "ab 12 cd"), vec!["ab", "cd"]);
        assert_eq!(all("(cat|dog)s?", "cats dog bird"), vec!["cats", "dog"]);
        assert_eq!(all("(?:ab){2}", "ababab ab"), vec!["abab"]);
        assert_eq!(all("a{2,3}", "a aa aaaa"), vec!["aa", "aaa"]);
        assert_eq!(all("<.+?>", "<a><b>"), vec!["<a>", "<b>"]);
        assert_eq!(all("<.+>", "<a><b>"), vec!["<a><b>"]);
        assert_eq!(
            all(r"def \w+\(", "def foo(x): def bar_2()"),
            vec!["def foo(", "def bar_2("]
        );
        assert_eq!(all(r"\.", "a.b"), vec!["."]);
        assert_eq!(all("è+", "caffèè"), vec!["èè"]);
    }

    #[test]
    fn case_insensitive() {
        let r = Regex::new("rust", true).unwrap();
        let c: Vec<char> = "Rust RUST rust".chars().collect();
        assert_eq!(r.find_in_line(&c).unwrap().len(), 3);
        let r = Regex::new("[a-z]+", true).unwrap();
        assert!(r.is_match("ABC").unwrap());
    }

    #[test]
    fn invalid_patterns_are_rejected_with_a_message() {
        for p in [
            "(", "a)", "[a-", "*a", "a{3,1}", r"(\1)", "(?=a)", "", "a**",
        ] {
            assert!(Regex::new(p, false).is_err(), "{p}");
        }
        assert!(Regex::new("(", false)
            .unwrap_err()
            .to_string()
            .contains("non valida"));
    }

    #[test]
    fn pathological_pattern_stops_instead_of_hanging() {
        let r = Regex::new("(a*)*b", false).unwrap();
        let t: Vec<char> = "a".repeat(40).chars().collect();
        let start = std::time::Instant::now();
        let res = r.find_in_line(&t);
        assert!(start.elapsed().as_secs() < 5);
        assert!(matches!(res, Err(RegexError::TooComplex) | Ok(_)));
        let r = Regex::new("(a|a)*c", false).unwrap();
        let t: Vec<char> = "a".repeat(60).chars().collect();
        assert_eq!(r.find_in_line(&t), Err(RegexError::TooComplex));
    }
}
