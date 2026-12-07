//! Two texts compared line by line, in the unified form `diff -u` prints:
//! hunks of changed lines, each with a few unchanged lines around it.

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Same,
    Gone,
    Added,
}

/// The lines each text has, in order, as a sequence of steps: a line both
/// have, one only the first has, or one only the second has.
fn steps<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(Op, &'a str)> {
    // What both start and end with needs no search.
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let mut out: Vec<(Op, &str)> = old[..head].iter().map(|l| (Op::Same, *l)).collect();
    if a.len().saturating_mul(b.len()) > 16_000_000 {
        // Too far apart to match up line by line: the middle is replaced.
        out.extend(a.iter().map(|l| (Op::Gone, *l)));
        out.extend(b.iter().map(|l| (Op::Added, *l)));
    } else {
        // The longest run of lines both have, from the end backwards.
        let width = b.len() + 1;
        let mut len = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                len[i * width + j] = if a[i] == b[j] { len[(i + 1) * width + j + 1] + 1 } else { len[(i + 1) * width + j].max(len[i * width + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push((Op::Same, a[i]));
                i += 1;
                j += 1;
            } else if j == b.len() || (i < a.len() && len[(i + 1) * width + j] >= len[i * width + j + 1]) {
                out.push((Op::Gone, a[i]));
                i += 1;
            } else {
                out.push((Op::Added, b[j]));
                j += 1;
            }
        }
    }
    out.extend(old[old.len() - tail..].iter().map(|l| (Op::Same, *l)));
    out
}

/// The texts' differences as unified hunks, `context` unchanged lines
/// around each; empty when they are the same.
pub fn unified(old: &str, new: &str, context: usize) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let steps = steps(&a, &b);
    let changed: Vec<usize> = steps.iter().enumerate().filter(|(_, (op, _))| *op != Op::Same).map(|(i, _)| i).collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < changed.len() {
        // A hunk runs on while the next change is within reach of its context.
        let start = changed[at].saturating_sub(context);
        let mut last = changed[at];
        while at + 1 < changed.len() && changed[at + 1] <= last + 2 * context + 1 {
            at += 1;
            last = changed[at];
        }
        let end = (last + context + 1).min(steps.len());
        // Where the hunk starts in each text, counted from 1.
        let before = &steps[..start];
        let old_from = before.iter().filter(|(op, _)| *op != Op::Added).count() + 1;
        let new_from = before.iter().filter(|(op, _)| *op != Op::Gone).count() + 1;
        let hunk = &steps[start..end];
        let old_len = hunk.iter().filter(|(op, _)| *op != Op::Added).count();
        let new_len = hunk.iter().filter(|(op, _)| *op != Op::Gone).count();
        let from = |line: usize, len: usize| if len == 0 { line - 1 } else { line };
        out.push(format!("@@ -{},{old_len} +{},{new_len} @@", from(old_from, old_len), from(new_from, new_len)));
        for (op, line) in hunk {
            let mark = match op {
                Op::Same => ' ',
                Op::Gone => '-',
                Op::Added => '+',
            };
            out.push(format!("{mark}{line}"));
        }
        at += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::unified;

    #[test]
    fn the_same_text_has_no_hunks() {
        assert!(unified("a\nb\n", "a\nb\n", 3).is_empty());
    }

    #[test]
    fn a_changed_line_is_shown_with_the_lines_around_it() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
        assert_eq!(unified(old, new, 2), ["@@ -3,5 +3,5 @@", " 3", " 4", "-5", "+five", " 6", " 7"]);
    }

    #[test]
    fn changes_far_apart_are_hunks_of_their_own() {
        let lines: Vec<String> = (1..=20).map(|n| n.to_string()).collect();
        let mut changed = lines.clone();
        changed[1] = "two".into();
        changed.remove(18);
        let (old, new) = (lines.join("\n") + "\n", changed.join("\n") + "\n");
        assert_eq!(
            unified(&old, &new, 1),
            ["@@ -1,3 +1,3 @@", " 1", "-2", "+two", " 3", "@@ -18,3 +18,2 @@", " 18", "-19", " 20"]
        );
    }

    #[test]
    fn lines_added_at_the_end_count_from_the_line_before() {
        assert_eq!(unified("a\n", "a\nb\nc\n", 0), ["@@ -1,0 +2,2 @@", "+b", "+c"]);
    }
}
