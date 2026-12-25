//! Two changes to one text put together: the line diff, and the three-way
//! merge a note takes when another program writes its file under edits that
//! are not saved.
//!
//! The merge is line based and never guesses. Each side is compared with
//! the text both started from (the last one saved), and a run of changed
//! lines on one side is taken with the other's only when at least one line
//! that neither touched lies between them. Anything closer, a removed line
//! that was edited, or two insertions at one place, is a conflict, unless
//! both sides made the very same change there. Where a change can be told
//! in more than one way (one more blank line among blank lines, one of two
//! equal paragraphs gone), every line that is changed in one of them counts
//! as touched ([`hunks`]), so what a merge gives does not hang on which one
//! a diff would show, nor on which side is called ours.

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

/// What `side` changed in `base`, in order: the runs between the lines that
/// *every* longest common subsequence of the two pairs the same way. Which
/// of the equally short ways to tell a change is shown is a diff's choice,
/// and it moves with changes elsewhere in the text; a line that one of them
/// keeps and another does not may have been touched, so it is in the run.
/// One blank line more among three makes a run of all three.
///
/// A middle too long to compare line by line is one run whole, which can
/// only make more of a conflict.
fn hunks(base: &[&str], side: &[&str]) -> Vec<Hunk> {
    let (n, m) = (base.len(), side.len());
    let same = |(a, b): &(&&str, &&str)| a == b;
    let head = base.iter().zip(side).take_while(same).count();
    let tail = base[head..]
        .iter()
        .rev()
        .zip(side[head..].iter().rev())
        .take_while(same)
        .count();
    if n == m && head == n {
        return Vec::new();
    }
    if head + tail == n {
        // Only lines more. Each line of the base is kept in every telling
        // of it when the first and the last place it could be are one.
        let kept = kept_whole(base, side);
        return runs_between(0..n, 0..m, kept);
    }
    if head + tail == m {
        let kept = kept_whole(side, base);
        return runs_between(0..n, 0..m, kept.map(|(j, i)| (i, j)));
    }
    // The lines both start and end with are paired with each other in all
    // of them, but for those near the change that repeat a line of it: as
    // many are compared along as it takes to find one that does not.
    let mut around = 8;
    loop {
        let (above, below) = (around.min(head), around.min(tail));
        let b = head - above..n - tail + below;
        let s = head - above..m - tail + below;
        if b.len() > LINE_LIMIT || s.len() > LINE_LIMIT {
            return vec![too_long(base, side, head, tail)];
        }
        let kept: Vec<(usize, usize)> = kept_in_all(&base[b.clone()], &side[s.clone()])
            .into_iter()
            .map(|(i, j)| (b.start + i, s.start + j))
            .collect();
        let top = above == head || kept.iter().any(|&(i, j)| i < head && i == j);
        let bottom = below == tail || kept.iter().any(|&(i, j)| i >= n - tail && n - i == m - j);
        if top && bottom {
            return runs_between(b, s, kept.into_iter());
        }
        around *= 2;
    }
}

/// The runs of `base` and `side` between the pairs of lines `kept`.
fn runs_between(
    base: Range<usize>,
    side: Range<usize>,
    kept: impl Iterator<Item = (usize, usize)>,
) -> Vec<Hunk> {
    let (mut i, mut j) = (base.start, side.start);
    let mut out = Vec::new();
    for (to_i, to_j) in kept.chain([(base.end, side.end)]) {
        if to_i > i || to_j > j {
            out.push(Hunk {
                base: i..to_i,
                side: j..to_j,
            });
        }
        (i, j) = (to_i + 1, to_j + 1);
    }
    out
}

/// The lines of `few`, all of them in `many` in order, that can be only one
/// line of it, with that line.
fn kept_whole<'a>(few: &'a [&str], many: &'a [&str]) -> impl Iterator<Item = (usize, usize)> {
    let mut first = Vec::with_capacity(few.len());
    let mut at = 0;
    for line in few {
        while many[at] != *line {
            at += 1;
        }
        first.push(at);
        at += 1;
    }
    let mut end = many.len();
    let mut kept = Vec::new();
    for (i, line) in few.iter().enumerate().rev() {
        end -= 1;
        while many[end] != *line {
            end -= 1;
        }
        if first[i] == end {
            kept.push((i, end));
        }
    }
    kept.into_iter().rev()
}

/// The pairs of lines that are in every longest common subsequence of `a`
/// and `b`, in order. Each of them has one pair of every rank, so a pair is
/// in all of them when no other pair in any of them has its rank.
fn kept_in_all(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut ids = std::collections::HashMap::new();
    let mut id_of = |line| {
        let next = ids.len() as u32;
        *ids.entry(line).or_insert(next)
    };
    let a: Vec<u32> = a.iter().map(|&line| id_of(line)).collect();
    let b: Vec<u32> = b.iter().map(|&line| id_of(line)).collect();
    let (n, m) = (a.len(), b.len());
    // The length of the longest one of what follows each pair of places.
    let w = m + 1;
    let mut after = vec![0u16; (n + 1) * w];
    for i in (0..n).rev() {
        let (row, next) = after[i * w..(i + 2) * w].split_at_mut(w);
        for j in (0..m).rev() {
            row[j] = match a[i] == b[j] {
                true => next[j + 1] + 1,
                false => next[j].max(row[j + 1]),
            };
        }
    }
    let longest = after[0];
    // And of what comes before, a row at a time.
    let mut before = vec![0u16; w];
    let mut by_rank: Vec<Option<(usize, usize)>> = vec![None; longest as usize];
    let mut several = vec![false; longest as usize];
    for i in 0..n {
        let mut corner = 0;
        for j in 0..m {
            let above = before[j + 1];
            if a[i] == b[j] {
                if corner + 1 + after[(i + 1) * w + j + 1] == longest {
                    let rank = corner as usize;
                    several[rank] |= by_rank[rank].replace((i, j)).is_some();
                }
                before[j + 1] = corner + 1;
            } else {
                before[j + 1] = above.max(before[j]);
            }
            corner = above;
        }
    }
    let kept = by_rank.into_iter().zip(several);
    kept.filter_map(|(pair, several)| pair.filter(|_| !several))
        .collect()
}

/// The one run of a change too long to compare, with the lines right around
/// it that it repeats.
fn too_long(base: &[&str], side: &[&str], head: usize, tail: usize) -> Hunk {
    let changed: std::collections::HashSet<&str> = base[head..base.len() - tail]
        .iter()
        .chain(&side[head..side.len() - tail])
        .copied()
        .collect();
    let repeats = |line: &&&str| changed.contains(**line);
    let above = base[..head].iter().rev().take_while(repeats).count();
    let below = base[base.len() - tail..].iter().take_while(repeats).count();
    Hunk {
        base: head - above..base.len() - tail + below,
        side: head - above..side.len() - tail + below,
    }
}

/// `ours` with what `theirs` changed in `base` put in: the replacements to
/// make in `ours`, in order and apart from each other, or `None` when the
/// two are in each other's way. No replacements when `theirs` changed
/// nothing `ours` did not.
///
/// Each is cut down to the characters that differ, so a cursor in the part
/// of a line that did not change stays in its text.
///
/// The last answer is kept: whoever holds the edits asks whether they can be
/// merged, then for the merge, and again at every save while they cannot,
/// and for a few thousand lines the comparison is what takes the time.
pub fn merge_edits(base: &str, ours: &str, theirs: &str) -> Option<Vec<(Range<usize>, String)>> {
    LAST.with_borrow_mut(|last| {
        let asked = |l: &Asked| l.texts[0] == base && l.texts[1] == ours && l.texts[2] == theirs;
        if !last.as_ref().is_some_and(asked) {
            *last = Some(Asked {
                texts: [base, ours, theirs].map(str::to_string),
                edits: compare(base, ours, theirs),
            });
        }
        last.as_ref().and_then(|l| l.edits.clone())
    })
}

struct Asked {
    texts: [String; 3],
    edits: Option<Vec<(Range<usize>, String)>>,
}

thread_local! {
    static LAST: std::cell::RefCell<Option<Asked>> = const { std::cell::RefCell::new(None) };
}

fn compare(base: &str, ours: &str, theirs: &str) -> Option<Vec<(Range<usize>, String)>> {
    let (b, o, t) = (lines(base), lines(ours), lines(theirs));
    let (mine, others) = (hunks(&b, &o), hunks(&b, &t));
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
        if mine
            .iter()
            .any(|m| m.base.end >= hunk.base.start && hunk.base.end >= m.base.start)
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

    /// What could be told as a change to either of two places is a conflict
    /// with an edit at one of them, whatever else changed and whichever side
    /// is called ours. Each merged before by the diff's choice, to a text
    /// `git merge-file` calls a conflict or merges otherwise.
    #[test]
    fn a_change_with_two_tellings_is_not_put_at_one() {
        for (base, ours, theirs) in [
            ("c\nc\nc\n", "c\nc\n\nd\ne\nc\n", "\nc\nc\nc"),
            ("d\nc\n\n\nf\nd\n", "d\n\nf\nf\nd\n", "d\nc\n\n\nf\n"),
            ("f\n\ne\n\nd\n", "f\n\n\n\nd\ne\n", "e\nf\nc\n\n\nd\n"),
            (
                "\n\n\n\nd\nf\ng\nf\n",
                "\n\n\ne\nd\n\nd\n\nd\nf\ne\nf\ng\nf\n",
                "\n\n\n\ng\nf\nf\nd\nd\nf\ng\nf\n",
            ),
        ] {
            assert_eq!(merged(base, ours, theirs), None, "{base:?}");
        }
    }

    /// The lines a comparison starts from are found by what is equal at both
    /// ends, and a change can reach into those however far they repeat.
    #[test]
    fn a_change_among_many_equal_lines_touches_them_all() {
        let blank = "\n".repeat(100);
        let base = format!("a\n{blank}b\nc\nd\n");
        let theirs = format!("a\n{blank}\nB\nc\nd\n");
        let ours = base.replacen("a\n", "a!\n", 1);
        assert_eq!(merged(&base, &ours, &theirs), None);
        let ours = base.replacen("d\n", "d!\n", 1);
        assert_eq!(
            merged(&base, &ours, &theirs),
            Some(theirs.replacen("d\n", "d!\n", 1))
        );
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
