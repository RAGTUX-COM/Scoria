//! Two changes to one text put together: the line diff, and the three-way
//! merge a note takes when another program writes its file under edits that
//! are not saved.
//!
//! The merge is line based and never guesses. Each side is compared with
//! the text both started from (the last one saved), and a run of changed
//! lines on one side is taken with the other's only when at least one line
//! that neither touched lies between them. Anything closer, a removed line
//! that was edited, or two insertions at one place, is a conflict, unless
//! both sides made the very same change there. Where a change can sit in
//! more than one place (one more blank line among blank lines), every place
//! it could be counts as touched.

use std::ops::Range;

/// One step of turning one list of lines into another, by index into each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStep {
    Same(usize, usize),
    /// A line only the old list has.
    Removed(usize),
    /// A line only the new list has.
    Added(usize),
}

/// The longest list either side may have for [`line_steps`], whose table is
/// the product of the two.
pub const LINE_LIMIT: usize = 4000;

/// `old` against `new` by their longest common subsequence, or `None` past
/// [`LINE_LIMIT`] lines a side rather than taking quadratic time.
pub fn line_steps(old: &[&str], new: &[&str]) -> Option<Vec<LineStep>> {
    let (n, m) = (old.len(), new.len());
    if n > LINE_LIMIT || m > LINE_LIMIT {
        return None;
    }
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if old[i] == new[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < n && j < m {
        if old[i] == new[j] {
            out.push(LineStep::Same(i, j));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(LineStep::Removed(i));
            i += 1;
        } else {
            out.push(LineStep::Added(j));
            j += 1;
        }
    }
    out.extend((i..n).map(LineStep::Removed));
    out.extend((j..m).map(LineStep::Added));
    Some(out)
}

/// A run of lines one side changed: `base` became `side`, both as line
/// ranges, either of them empty for an insertion or a removal.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    base: Range<usize>,
    side: Range<usize>,
}

/// The lines of `text`, each with its own ending, so that a last line
/// without one is not the same line as one with it.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// What `side` changed in `base`, in order. A middle too long to compare
/// line by line is one hunk whole, which can only make more of a conflict.
fn hunks(base: &[&str], side: &[&str]) -> Vec<Hunk> {
    let head = base.iter().zip(side).take_while(|(a, b)| a == b).count();
    let (b, s) = (&base[head..], &side[head..]);
    let tail = b
        .iter()
        .rev()
        .zip(s.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (b, s) = (&b[..b.len() - tail], &s[..s.len() - tail]);
    if b.is_empty() && s.is_empty() {
        return Vec::new();
    }
    let Some(steps) = line_steps(b, s) else {
        return vec![Hunk {
            base: head..head + b.len(),
            side: head..head + s.len(),
        }];
    };
    let mut out: Vec<Hunk> = Vec::new();
    // Where the next step starts on either side, and whether the last hunk
    // is still open there.
    let (mut i, mut j, mut open) = (head, head, false);
    for step in steps {
        if let LineStep::Same(..) = step {
            (i, j, open) = (i + 1, j + 1, false);
            continue;
        }
        if !open {
            out.push(Hunk {
                base: i..i,
                side: j..j,
            });
            open = true;
        }
        let hunk = out.last_mut().expect("just pushed");
        match step {
            LineStep::Removed(_) => {
                i += 1;
                hunk.base.end = i;
            }
            _ => {
                j += 1;
                hunk.side.end = j;
            }
        }
    }
    out
}

/// The lines of the base `hunk` may be said to have touched. An insertion
/// or a removal slides over lines that repeat its own: taking out the first
/// or the second of two blank lines is the same change, and both lines
/// count.
fn touched(hunk: &Hunk, base: &[&str], side: &[&str]) -> Range<usize> {
    let (mut start, mut end) = (hunk.base.start, hunk.base.end);
    // The changed lines themselves, in whichever list has them.
    let (list, run) = if hunk.side.is_empty() {
        (base, hunk.base.clone())
    } else if hunk.base.is_empty() {
        (side, hunk.side.clone())
    } else {
        return start..end;
    };
    let (mut first, mut last) = (run.start, run.end);
    while start > 0 && first > 0 && list[first - 1] == list[last - 1] {
        (start, first, last) = (start - 1, first - 1, last - 1);
    }
    let (mut first, mut last) = (run.start, run.end);
    while end < base.len() && last < list.len() && list[first] == list[last] {
        (end, first, last) = (end + 1, first + 1, last + 1);
    }
    start..end
}

/// `ours` with what `theirs` changed in `base` put in: the replacements to
/// make in `ours`, in order and apart from each other, or `None` when the
/// two are in each other's way. No replacements when `theirs` changed
/// nothing `ours` did not.
///
/// Each is cut down to the characters that differ, so a cursor in the part
/// of a line that did not change stays in its text.
pub fn merge_edits(base: &str, ours: &str, theirs: &str) -> Option<Vec<(Range<usize>, String)>> {
    let (b, o, t) = (lines(base), lines(ours), lines(theirs));
    let (mine, others) = (hunks(&b, &o), hunks(&b, &t));
    let my_reach: Vec<Range<usize>> = mine.iter().map(|h| touched(h, &b, &o)).collect();
    // Where each line of `ours` starts, and its end.
    let mut starts = vec![0];
    starts.extend(o.iter().scan(0, |at, line| {
        *at += line.len();
        Some(*at)
    }));
    let mut out = Vec::new();
    for hunk in &others {
        let new = t[hunk.side.clone()].concat();
        if mine
            .iter()
            .any(|m| m.base == hunk.base && o[m.side.clone()].concat() == new)
        {
            continue;
        }
        let reach = touched(hunk, &b, &t);
        if my_reach
            .iter()
            .any(|m| m.end >= reach.start && reach.end >= m.start)
        {
            return None;
        }
        // The lines are the same in `ours`, further down by what the edits
        // above them added.
        let moved = |line: usize| {
            let above = mine.iter().filter(|m| m.base.end <= hunk.base.start);
            above.fold(line, |line, m| line + m.side.len() - m.base.len())
        };
        let at = starts[moved(hunk.base.start)]..starts[moved(hunk.base.end)];
        let (head, tail) = crate::buffer::common_ends(&ours[at.clone()], &new);
        out.push((
            at.start + head..at.end - tail,
            new[head..new.len() - tail].to_string(),
        ));
    }
    Some(out)
}

/// `text` after `edits`, which are in order and do not overlap.
pub fn apply(text: &str, edits: &[(Range<usize>, String)]) -> String {
    let mut out = text.to_string();
    for (range, new) in edits.iter().rev() {
        out.replace_range(range.clone(), new);
    }
    out
}

/// Where offset `at` of `text` is once `edits` (in order, apart) are made:
/// with the text it is in. A line put in above the line it starts pushes it
/// down; text put in anywhere else at it goes in after it.
pub fn moved_offset(text: &str, edits: &[(Range<usize>, String)], at: usize) -> usize {
    let mut delta = 0isize;
    for (range, new) in edits {
        let whole_lines =
            new.ends_with('\n') && (range.start == 0 || text[..range.start].ends_with('\n'));
        let above = if range.is_empty() {
            range.start < at || (range.start == at && whole_lines)
        } else {
            range.end <= at
        };
        if above {
            delta += new.len() as isize - range.len() as isize;
        } else if range.start < at {
            // Inside what was replaced: as far in as the new text goes.
            let mut inside = (at - range.start).min(new.len());
            while !new.is_char_boundary(inside) {
                inside -= 1;
            }
            return (range.start as isize + delta) as usize + inside;
        }
    }
    (at as isize + delta) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(base: &str, ours: &str, theirs: &str) -> Option<String> {
        let edits = merge_edits(base, ours, theirs)?;
        let text = apply(ours, &edits);
        // Whichever side is called ours, the text is the same.
        let other = merge_edits(base, theirs, ours).map(|e| apply(theirs, &e));
        assert_eq!(other.as_deref(), Some(text.as_str()), "not symmetrical");
        Some(text)
    }

    const BASE: &str = "one\ntwo\nthree\nfour\nfive\n";

    #[test]
    fn changes_to_lines_apart_are_both_kept() {
        assert_eq!(
            merged(
                BASE,
                "ONE\ntwo\nthree\nfour\nfive\n",
                "one\ntwo\nTHREE\nfour\nfive\n"
            )
            .as_deref(),
            Some("ONE\ntwo\nTHREE\nfour\nfive\n")
        );
        // Lines put in above and taken out below, several at once.
        assert_eq!(
            merged(
                BASE,
                "one\ntwo\nthree\nfour\nfive!\nsix\n",
                "zero\none\nthree\nfour\nfive\n",
            )
            .as_deref(),
            Some("zero\none\nthree\nfour\nfive!\nsix\n")
        );
    }

    #[test]
    fn the_same_line_and_the_next_one_are_conflicts() {
        let ours = "one\ntwo!\nthree\nfour\nfive\n";
        for theirs in [
            "one\ntwo?\nthree\nfour\nfive\n",
            // The line right after, and right before.
            "one\ntwo\nthree?\nfour\nfive\n",
            "one?\ntwo\nthree\nfour\nfive\n",
            // A line put in right against the edited one.
            "one\ntwo\nnew\nthree\nfour\nfive\n",
            "one\nnew\ntwo\nthree\nfour\nfive\n",
            // The edited line gone, alone or with its neighbours.
            "one\nthree\nfour\nfive\n",
            "four\nfive\n",
            "",
            // Moved elsewhere, and a text with nothing in common.
            "one\nthree\nfour\nfive\ntwo\n",
            "something\nelse\n",
        ] {
            assert_eq!(merged(BASE, ours, theirs), None, "{theirs:?}");
        }
        // One untouched line between is enough.
        assert!(merged(BASE, ours, "one\ntwo\nthree\nfour?\nfive\n").is_some());
    }

    #[test]
    fn insertions_at_the_same_place_conflict_unless_they_are_the_same() {
        let with = |x: &str| BASE.replace("three\n", &format!("three\n{x}\n"));
        assert_eq!(merged(BASE, &with("mine"), &with("theirs")), None);
        assert_eq!(
            merged(BASE, &with("same"), &with("same")),
            Some(with("same"))
        );
        // Both at the end.
        assert_eq!(
            merged(BASE, &format!("{BASE}a\n"), &format!("{BASE}b\n")),
            None
        );
    }

    #[test]
    fn the_same_change_on_both_sides_is_taken_once() {
        let both = "one\nTWO\nthree\nfour\nfive\n";
        assert_eq!(merged(BASE, both, both).as_deref(), Some(both));
        assert_eq!(merge_edits(BASE, both, both), Some(vec![]));
        // And beside a change of one side's own.
        assert_eq!(
            merged(BASE, "one\nTWO\nthree\nfour\nFIVE\n", both).as_deref(),
            Some("one\nTWO\nthree\nfour\nFIVE\n")
        );
        // The same removal.
        let less = "one\nthree\nfour\nfive\n";
        assert_eq!(merged(BASE, less, less).as_deref(), Some(less));
        // More than the same: theirs changed the next line too.
        assert_eq!(merged(BASE, both, "one\nTWO\nTHREE\nfour\nfive\n"), None);
    }

    #[test]
    fn an_empty_text_and_a_missing_last_newline() {
        assert_eq!(merged("", "mine\n", ""), Some("mine\n".into()));
        assert_eq!(merged("", "", "theirs\n"), Some("theirs\n".into()));
        assert_eq!(merged("", "mine\n", "theirs\n"), None);
        assert_eq!(merged("", "same", "same"), Some("same".into()));
        // The file was emptied: the edited line is gone.
        assert_eq!(merged("a\nb\n", "a!\nb\n", ""), None);

        // Without a newline at the end, writing after the last line changes
        // that line.
        assert_eq!(
            merged("a\nb\nc", "A\nb\nc", "a\nb\nc\nd"),
            Some("A\nb\nc\nd".into())
        );
        assert_eq!(
            merged("a\nb\nc", "A\nb\nc", "a\nb\nc\n"),
            Some("A\nb\nc\n".into())
        );
        assert_eq!(merged("a\nb\nc", "a\nb\nc!", "a\nb\nc\n"), None);
        assert_eq!(merged("a\nb\nc", "a\nb\nc\nd", "a\nb\nc\ne"), None);
    }

    #[test]
    fn many_byte_text_is_cut_between_characters() {
        let base = "é\nplain\nに𝒳ほん\n";
        assert_eq!(
            merged(base, "é!\nplain\nに𝒳ほん\n", "é\nplain\nに𝒴ほん\n"),
            Some("é!\nplain\nに𝒴ほん\n".into())
        );
        // 𝒳 and 𝒴 share their first bytes; the edit takes the whole
        // character.
        let edits = merge_edits(base, base, "é\nplain\nに𝒴ほん\n").unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(&base[edits[0].0.clone()], "𝒳");
        assert_eq!(edits[0].1, "𝒴");
    }

    /// One blank line more could be any of three, one of them against the
    /// edited line; and one of two equal lines gone could be the edited one.
    #[test]
    fn a_change_that_could_sit_in_two_places_touches_both() {
        assert_eq!(
            merged("a\n\n\nb\nc\n", "a!\n\n\nb\nc\n", "a\n\n\n\nb\nc\n"),
            None
        );
        let tasks = "- [ ] x\n- [ ] x\n- [ ] x\nend\n";
        assert_eq!(
            merged(
                tasks,
                "- [x] x\n- [ ] x\n- [ ] x\nend\n",
                "- [ ] x\n- [ ] x\nend\n"
            ),
            None
        );
    }

    #[test]
    fn a_text_too_long_to_compare_is_not_guessed_at() {
        let long: String = (0..LINE_LIMIT + 10).map(|i| format!("{i}\n")).collect();
        // Few changes far apart: only what lies between them is compared,
        // and here that is past the limit on one side.
        let ours = long.replacen("0\n", "zero\n", 1);
        let last = format!("{}\n", LINE_LIMIT + 9);
        assert!(merge_edits(&long, &ours, &long.replace(&last, "last\n")).is_some());
        let theirs = long
            .replacen("\n1\n", "\none\n", 1)
            .replace(&last, "last\n");
        assert_eq!(merge_edits(&long, &ours, &theirs), None);
    }

    #[test]
    fn an_offset_stays_with_its_text() {
        let ours = "one\ntwo\nthree\n";
        let edits =
            merge_edits("one\ntwo\nthree\n", ours, "zero\none\ntwo\nthree, more\n").unwrap();
        let after = apply(ours, &edits);
        let at = |needle: &str| ours.find(needle).unwrap();
        for needle in ["one", "two", "hree"] {
            let to = moved_offset(ours, &edits, at(needle));
            assert!(after[to..].starts_with(needle), "{needle}");
        }
        // At the end of a line that grew, the caret stays where it was.
        let end = at("three") + "three".len();
        assert!(after[..moved_offset(ours, &edits, end)].ends_with("three"));
        // On the empty last line, lines added there go above it.
        let edits = merge_edits(ours, ours, "one\ntwo\nthree\nfour\n").unwrap();
        assert_eq!(
            moved_offset(ours, &edits, ours.len()),
            "one\ntwo\nthree\nfour\n".len()
        );
        // Inside a line that was rewritten: no further than its new text,
        // and never inside a character.
        let edits = vec![(0..3, "é".to_string())];
        assert_eq!(moved_offset("abc\n", &edits, 1), 0);
        assert_eq!(moved_offset("abc\n", &edits, 2), 2);
    }

    /// Edits to lines apart, made at random: whatever merges holds every
    /// line either side wrote, and symmetrically (`merged` checks that).
    #[test]
    fn what_merges_holds_both_sides_lines() {
        let mut seed = 7u64;
        let mut next = move |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let mut taken = 0;
        for round in 0..2000 {
            let base: Vec<String> = (0..12).map(|_| format!("l{}\n", next(6))).collect();
            let mut change = |tag: &str| {
                let mut side = base.clone();
                for k in 0..1 + next(2) {
                    let at = next(side.len());
                    let new = format!("{tag}{round}-{k}\n");
                    match next(3) {
                        0 => side[at] = new,
                        1 => side.insert(at, new),
                        _ => drop(side.remove(at)),
                    }
                }
                side.concat()
            };
            let (ours, theirs) = (change("o"), change("t"));
            let Some(text) = merged(&base.concat(), &ours, &theirs) else {
                continue;
            };
            taken += 1;
            for line in ours.lines().filter(|l| l.starts_with('o')) {
                assert!(text.contains(line), "{line} of ours is gone");
            }
            for line in theirs.lines().filter(|l| l.starts_with('t')) {
                assert!(text.contains(line), "{line} of theirs is gone");
            }
            // Nothing else came or went, but for a change both made.
            let base = base.concat();
            let shared = {
                let (b, o, t) = (lines(&base), lines(&ours), lines(&theirs));
                hunks(&b, &t).len() != merge_edits(&base, &ours, &theirs).unwrap().len()
                    || hunks(&b, &o).is_empty()
            };
            if !shared {
                let [b, o, t, m] =
                    [&base, &ours, &theirs, &text].map(|t| t.lines().count() as isize);
                assert_eq!(m - b, (o - b) + (t - b), "round {round}");
            }
        }
        assert!(taken > 300, "only {taken} merged");
    }
}
