//! Vim's marks and jump list: positions that ride along with the text.
//!
//! They live in the [`TextBuffer`](crate::TextBuffer), not in the
//! [`Vim`](crate::vim::Vim) state, because every edit has to move them —
//! typing in insert mode, a paste from the menu, an undo, a write from a
//! Bases table — and the buffer is the one place all of those pass. That
//! also makes them per note: loading another file into the buffer starts
//! with none.
//!
//! A mark follows the text as a CodeMirror bookmark does in Obsidian's Vim
//! mode (codemirror-vim keeps each mark as a bookmark mapped with
//! `MapMode.TrackDel`, sticking to the text before it): text inserted at
//! the mark goes after it, a replacement that starts at the mark leaves it
//! at the replacement's start, one that ends at the mark carries it along,
//! and one that strictly spans it deletes it. A deleted mark stays deleted,
//! an undo that brings its text back included; it answers `None` until it
//! is set again.

use std::collections::BTreeMap;

/// Positions in codemirror-vim's jump list, as its circular buffer has.
const JUMPS: usize = 100;

/// A mark's place: a byte offset, or `None` once a deletion spanned it.
pub type Spot = Option<usize>;

/// Where one replacement moves `at`: the replacement takes `len` bytes at
/// `from` and writes `ins`.
fn map_spot(at: usize, from: usize, len: usize, ins: usize) -> Spot {
    let to = from + len;
    if at <= from {
        Some(at)
    } else if at < to {
        None
    } else {
        Some(at - len + ins)
    }
}

/// The marks of one buffer.
#[derive(Debug, Clone)]
pub struct Marks {
    /// `m{name}`, and `<` and `>`, which a visual selection sets.
    named: BTreeMap<char, Spot>,
    /// The jump list: a ring of positions with codemirror-vim's pointer,
    /// head and tail (the pointer starts before the first slot).
    jumps: Vec<Option<Spot>>,
    pointer: isize,
    head: isize,
    tail: isize,
    /// The end of the text the last change wrote: the `.` mark.
    last_edit_end: usize,
    /// The visual selection last left, for `gv`: its fixed and moving ends
    /// and which kind it was (0 charwise, 1 linewise, 2 a block). They are
    /// codemirror-vim's two bookmarks, not the `<` and `>` marks.
    last_selection: Option<(Spot, Spot, u8)>,
}

impl Default for Marks {
    fn default() -> Marks {
        Marks {
            named: BTreeMap::new(),
            jumps: vec![None; JUMPS],
            pointer: -1,
            head: 0,
            tail: 0,
            last_edit_end: 0,
            last_selection: None,
        }
    }
}

impl Marks {
    /// Moves every mark over one change, given as its replacements in the
    /// order they were applied, each in the text as it stood then: `(at,
    /// removed, inserted)` byte lengths.
    pub(crate) fn map(&mut self, steps: impl IntoIterator<Item = (usize, usize, usize)>) {
        let mut end: Option<usize> = None;
        for (from, len, ins) in steps {
            let shift = |s: &mut Spot| *s = s.and_then(|at| map_spot(at, from, len, ins));
            self.named.values_mut().for_each(shift);
            self.jumps.iter_mut().flatten().for_each(shift);
            if let Some((a, h, _)) = self.last_selection.as_mut() {
                shift(a);
                shift(h);
            }
            // Of one change's replacements, the `.` mark is the end of the
            // last in the text, as CodeMirror's `iterChanges` leaves it.
            let moved = end.and_then(|e| map_spot(e, from, len, ins));
            end = Some(moved.map_or(from + ins, |e| e.max(from + ins)));
        }
        if let Some(end) = end {
            self.last_edit_end = end;
        }
    }

    /// Sets a mark. codemirror-vim keeps a word character, `<` and `>`;
    /// any other name sets nothing and answers false.
    pub fn set(&mut self, name: char, at: usize) -> bool {
        if !(name.is_ascii_alphanumeric() || matches!(name, '_' | '<' | '>')) {
            return false;
        }
        self.named.insert(name, Some(at));
        true
    }

    /// Where a mark is: `None` when it was never set or its text is gone.
    pub fn get(&self, name: char) -> Option<usize> {
        self.named.get(&name).copied().flatten()
    }

    /// Forgets a mark, as `:delmarks` does.
    pub fn remove(&mut self, name: char) {
        self.named.remove(&name);
    }

    /// The live lower-case marks, by name.
    pub fn lower(&self) -> impl Iterator<Item = usize> + '_ {
        self.named
            .iter()
            .filter(|(c, _)| c.is_ascii_lowercase())
            .filter_map(|(_, s)| *s)
    }

    /// Remembers the visual selection being left: its anchor, its head and
    /// its kind.
    pub fn set_last_selection(&mut self, anchor: usize, head: usize, kind: u8) {
        self.last_selection = Some((Some(anchor), Some(head), kind));
    }

    /// The selection `gv` restores; `None` when there was none or an edit
    /// deleted the text under either end.
    pub fn last_selection(&self) -> Option<(usize, usize, u8)> {
        let (a, h, kind) = self.last_selection?;
        Some((a?, h?, kind))
    }

    /// Where the last change ended.
    pub fn last_edit_end(&self) -> usize {
        self.last_edit_end
    }

    fn slot(&self, pointer: isize) -> Option<Spot> {
        self.jumps[pointer.rem_euclid(JUMPS as isize) as usize]
    }

    fn use_next(&mut self, at: usize) {
        self.pointer += 1;
        let i = self.pointer.rem_euclid(JUMPS as isize) as usize;
        self.jumps[i] = Some(Some(at));
    }

    /// A jump from `old` to `new`: both go on the list, `old` unless it is
    /// already the newest entry.
    pub fn add_jump(&mut self, old: usize, new: usize) {
        if old == new {
            return;
        }
        let current = (self.pointer >= 0)
            .then(|| self.slot(self.pointer))
            .flatten();
        match current {
            // A newest entry whose text was deleted records nothing more
            // for `old`, as codemirror-vim does.
            Some(spot) => {
                if spot.is_some_and(|at| at != old) {
                    self.use_next(old);
                }
            }
            None => self.use_next(old),
        }
        self.use_next(new);
        self.head = self.pointer;
        self.tail = (self.pointer - JUMPS as isize + 1).max(0);
    }

    /// Where stepping `offset` entries (back when negative) from the
    /// pointer lands, skipping entries whose text is gone: the pointer
    /// then, and the entry.
    fn walk(&self, offset: isize, cursor: usize) -> (isize, Option<Spot>) {
        let mut pointer = (self.pointer + offset).clamp(self.tail, self.head);
        let mut mark = self.slot(pointer);
        if mark == Some(None) {
            let inc = if offset > 0 { 1 } else { -1 };
            loop {
                pointer += inc;
                mark = self.slot(pointer);
                if matches!(mark, Some(Some(at)) if at != cursor) {
                    break;
                }
                if !(pointer < self.head && pointer > self.tail) {
                    break;
                }
            }
        }
        (pointer, mark)
    }

    /// `Ctrl-O` and `Ctrl-I`: steps the list's pointer `offset` entries
    /// from a cursor at `cursor`, and gives the entry it lands on.
    pub fn move_jump(&mut self, offset: isize, cursor: usize) -> Option<Spot> {
        let (pointer, mark) = self.walk(offset, cursor);
        self.pointer = pointer;
        mark
    }

    /// The entry `offset` steps away, leaving the pointer where it is: the
    /// `'` and `` ` `` marks are `find_jump(-1)`.
    pub fn find_jump(&self, offset: isize, cursor: usize) -> Option<usize> {
        self.walk(offset, cursor).1.flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_follows_one_replacement() {
        // Before the change, at its start, inside it, at its end, after it.
        assert_eq!(map_spot(2, 5, 3, 1), Some(2));
        assert_eq!(map_spot(5, 5, 3, 1), Some(5));
        assert_eq!(map_spot(6, 5, 3, 1), None);
        assert_eq!(map_spot(8, 5, 3, 1), Some(6));
        assert_eq!(map_spot(10, 5, 3, 1), Some(8));
        // An insertion at the mark goes after it.
        assert_eq!(map_spot(5, 5, 0, 4), Some(5));
    }

    #[test]
    fn the_last_selection_moves_with_the_text() {
        let mut m = Marks::default();
        assert_eq!(m.last_selection(), None);
        m.set_last_selection(4, 9, 2);
        // Text put in between its ends carries the later one along.
        m.map([(6, 0, 3)]);
        assert_eq!(m.last_selection(), Some((4, 12, 2)));
        // A deletion over either end leaves nothing to select again.
        m.map([(10, 5, 0)]);
        assert_eq!(m.last_selection(), None);
        m.set_last_selection(1, 2, 0);
        assert_eq!(m.last_selection(), Some((1, 2, 0)));
    }

    #[test]
    fn names_codemirror_keeps() {
        let mut m = Marks::default();
        for c in ['a', 'Z', '7', '_', '<', '>'] {
            assert!(m.set(c, 1), "{c}");
        }
        for c in ['.', '\'', '`', '[', '"', 'é'] {
            assert!(!m.set(c, 1), "{c}");
        }
    }

    #[test]
    fn the_last_edit_end_is_the_highest_replacement() {
        let mut m = Marks::default();
        // Applied back to front, as `apply_edits` does.
        m.map([(10, 0, 2), (3, 1, 0)]);
        assert_eq!(m.last_edit_end(), 11);
        m.map([(0, 0, 1)]);
        assert_eq!(m.last_edit_end(), 1);
    }

    #[test]
    fn the_jump_list_walks_like_codemirrors() {
        let mut m = Marks::default();
        assert_eq!(m.find_jump(-1, 0), None);
        m.add_jump(5, 20);
        assert_eq!(m.find_jump(-1, 20), Some(5));
        m.add_jump(20, 5);
        assert_eq!(m.find_jump(-1, 5), Some(20));
        m.add_jump(5, 30);
        assert_eq!(m.move_jump(-1, 30), Some(Some(5)));
        assert_eq!(m.move_jump(-1, 5), Some(Some(20)));
        assert_eq!(m.move_jump(1, 20), Some(Some(5)));
        assert_eq!(m.move_jump(1, 5), Some(Some(30)));
        assert_eq!(m.move_jump(1, 30), Some(Some(30)));
    }

    #[test]
    fn the_jump_list_is_a_ring() {
        let mut m = Marks::default();
        for i in 0..300 {
            m.add_jump(i * 2, i * 2 + 1);
        }
        assert_eq!(m.find_jump(-1, 599), Some(598));
        // The oldest entries are gone; walking back stops at the tail.
        let mut last = None;
        for _ in 0..200 {
            last = m.move_jump(-1, 0);
        }
        assert_eq!(last, Some(Some(500)));
    }
}
