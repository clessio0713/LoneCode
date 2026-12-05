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
pub fn diff_lines<'a>(old: &'a str, new: &'a str) -> Vec<Op<'a>> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    myers(&a, &b)
}

fn myers<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<Op<'a>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = n + m;
    if max == 0 {
        return Vec::new();
    }
    let off = max;
    let mut v = vec![0isize; (2 * max + 2) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();

    'outer: for d in 0..=max {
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
    ops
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
