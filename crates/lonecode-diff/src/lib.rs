//! Confronto di testi riga per riga (algoritmo di Myers, minimo script di modifica).
//!
//! Fornisce il motore per il "confronto visuale dei file"; la parte grafica
//! arriverà con la UI (FASE 3).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op<'a> {
    Equal(&'a str),
    Delete(&'a str),
    Insert(&'a str),
}

/// Differenza riga per riga tra `old` e `new`.
/// Le righe uguali all'inizio e alla fine vengono tolte prima del calcolo; se le
/// differenze sono così tante che il calcolo minimo userebbe troppa memoria
/// (oltre ~200 MB), il blocco centrale viene mostrato come «tutto rimosso,
/// tutto aggiunto»: corretto, ma non minimo.
pub fn diff_lines<'a>(old: &'a str, new: &'a str) -> Vec<Op<'a>> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..]
        .iter()
        .rev()
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut ops: Vec<Op<'a>> = a[..pre].iter().map(|l| Op::Equal(*l)).collect();
    match myers(am, bm, 200 * 1024 * 1024) {
        Some(mid) => ops.extend(mid),
        None => {
            ops.extend(am.iter().map(|l| Op::Delete(*l)));
            ops.extend(bm.iter().map(|l| Op::Insert(*l)));
        }
    }
    ops.extend(a[a.len() - suf..].iter().map(|l| Op::Equal(*l)));
    ops
}

fn myers<'a>(a: &[&'a str], b: &[&'a str], budget: usize) -> Option<Vec<Op<'a>>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = n + m;
    if max == 0 {
        return Some(Vec::new());
    }
    let per_step = (2 * max as usize + 2) * std::mem::size_of::<isize>();
    let off = max;
    let mut v = vec![0isize; (2 * max + 2) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();

    'outer: for d in 0..=max {
        if (d as usize + 1) * per_step > budget {
            return None;
        }
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let idx = |k: isize| (k + off) as usize;
            let mut x = if k == -d || (k != d && v[idx(k - 1)] < v[idx(k + 1)]) {
                v[idx(k + 1)]
            } else {
                v[idx(k - 1)] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx(k)] = x;
            if x >= n && y >= m {
                break 'outer;
            }
            k += 2;
        }
    }

    // Ricostruzione del percorso a ritroso.
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..trace.len() as isize).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let idx = |k: isize| (k + off) as usize;
        let prev_k = if k == -d || (k != d && v[idx(k - 1)] < v[idx(k + 1)]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = v[idx(prev_k)];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Equal(a[(x - 1) as usize]));
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            if x == prev_x {
                ops.push(Op::Insert(b[(y - 1) as usize]));
            } else {
                ops.push(Op::Delete(a[(x - 1) as usize]));
            }
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    Some(ops)
}

/// Riga per la vista affiancata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<'a> {
    /// "equal", "delete", "insert", "change"
    pub kind: &'static str,
    pub left: Option<(usize, &'a str)>,
    pub right: Option<(usize, &'a str)>,
}

/// Affianca le righe: una serie di rimozioni seguita da aggiunte diventa «modificata».
pub fn side_by_side<'a>(ops: &[Op<'a>]) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let (mut ln, mut rn) = (0usize, 0usize);
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            Op::Equal(l) => {
                ln += 1;
                rn += 1;
                rows.push(Row {
                    kind: "equal",
                    left: Some((ln, l)),
                    right: Some((rn, l)),
                });
                i += 1;
            }
            _ => {
                let mut dels = Vec::new();
                let mut ins = Vec::new();
                while i < ops.len() && !matches!(ops[i], Op::Equal(_)) {
                    match ops[i] {
                        Op::Delete(l) => dels.push(l),
                        Op::Insert(l) => ins.push(l),
                        Op::Equal(_) => unreachable!(),
                    }
                    i += 1;
                }
                for k in 0..dels.len().max(ins.len()) {
                    let left = dels.get(k).map(|l| {
                        ln += 1;
                        (ln, *l)
                    });
                    let right = ins.get(k).map(|l| {
                        rn += 1;
                        (rn, *l)
                    });
                    let kind = match (left, right) {
                        (Some(_), Some(_)) => "change",
                        (Some(_), None) => "delete",
                        _ => "insert",
                    };
                    rows.push(Row { kind, left, right });
                }
            }
        }
    }
    rows
}

/// (aggiunte, rimosse, modificate, uguali, blocchi di modifiche)
pub fn stats(rows: &[Row<'_>]) -> (usize, usize, usize, usize, usize) {
    let mut s = (0, 0, 0, 0, 0);
    let mut prev_eq = true;
    for r in rows {
        match r.kind {
            "insert" => s.0 += 1,
            "delete" => s.1 += 1,
            "change" => s.2 += 1,
            _ => s.3 += 1,
        }
        if r.kind != "equal" && prev_eq {
            s.4 += 1;
        }
        prev_eq = r.kind == "equal";
    }
    s
}

/// Applica il diff a `old` e ricostruisce il testo nuovo (utile per verifica).
pub fn apply(ops: &[Op<'_>]) -> String {
    let mut lines = Vec::new();
    for op in ops {
        match op {
            Op::Equal(l) | Op::Insert(l) => lines.push(*l),
            Op::Delete(_) => {}
        }
    }
    lines.join("\n")
}

/// Formato testuale semplice: `  ` uguale, `- ` rimossa, `+ ` aggiunta.
pub fn render(ops: &[Op<'_>]) -> String {
    let mut out = String::new();
    for op in ops {
        let (p, l) = match op {
            Op::Equal(l) => ("  ", l),
            Op::Delete(l) => ("- ", l),
            Op::Insert(l) => ("+ ", l),
        };
        out.push_str(p);
        out.push_str(l);
        out.push('\n');
    }
    out
}

pub fn changed_lines(ops: &[Op<'_>]) -> usize {
    ops.iter().filter(|o| !matches!(o, Op::Equal(_))).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_by_side_pairs_changes_and_counts() {
        let ops = diff_lines("a\nb\nc\nd", "a\nB\nc\nd\ne");
        let rows = side_by_side(&ops);
        assert_eq!(
            rows.iter().map(|r| r.kind).collect::<Vec<_>>(),
            vec!["equal", "change", "equal", "equal", "insert"]
        );
        assert_eq!(rows[1].left, Some((2, "b")));
        assert_eq!(rows[1].right, Some((2, "B")));
        assert_eq!(rows[4].right, Some((5, "e")));
        assert_eq!(stats(&rows), (1, 0, 1, 3, 2));
    }

    #[test]
    fn crlf_and_lf_are_the_same_lines() {
        assert_eq!(changed_lines(&diff_lines("a\r\nb\r\n", "a\nb\n")), 0);
    }

    #[test]
    fn huge_different_files_fall_back_without_exhausting_memory() {
        let a: String = (0..60000).map(|i| format!("a{i}\n")).collect();
        let b: String = (0..60000).map(|i| format!("b{i}\n")).collect();
        let t = std::time::Instant::now();
        let ops = diff_lines(&a, &b);
        assert_eq!(apply(&ops).lines().count(), 60000);
        assert_eq!(changed_lines(&ops), 120000);
        assert!(t.elapsed().as_secs() < 20);
    }

    #[test]
    fn identical_texts() {
        let ops = diff_lines("a\nb", "a\nb");
        assert_eq!(changed_lines(&ops), 0);
    }

    #[test]
    fn both_empty() {
        assert!(diff_lines("", "").is_empty());
    }

    #[test]
    fn pure_insert_and_delete() {
        assert_eq!(
            diff_lines("", "a\nb"),
            vec![Op::Insert("a"), Op::Insert("b")]
        );
        assert_eq!(
            diff_lines("a\nb", ""),
            vec![Op::Delete("a"), Op::Delete("b")]
        );
    }

    #[test]
    fn classic_example_is_minimal() {
        let ops = diff_lines("A\nB\nC\nA\nB\nB\nA", "C\nB\nA\nB\nA\nC");
        // Distanza di edit minima nota per questo esempio di Myers: 5.
        assert_eq!(changed_lines(&ops), 5);
    }

    #[test]
    fn single_line_change() {
        let ops = diff_lines("a\nb\nc", "a\nX\nc");
        assert_eq!(render(&ops), "  a\n- b\n+ X\n  c\n");
    }

    #[test]
    fn apply_reconstructs_new_text() {
        let cases = [
            ("a\nb\nc\nd", "a\nc\nd\ne"),
            ("", "x"),
            ("x\ny", "y\nx"),
            ("1\n2\n3\n4\n5", "5\n4\n3\n2\n1"),
        ];
        for (old, new) in cases {
            let ops = diff_lines(old, new);
            assert_eq!(apply(&ops), new, "{old:?} -> {new:?}");
        }
    }
}
