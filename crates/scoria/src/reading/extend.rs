//! Extending the reading view's selection: Shift+click, and Shift with the
//! arrows, Home, End and the page keys, as Obsidian 1.15.1 was observed
//! doing it ([[Specification#The 2026-12-24 pass: the reading view's selection, and the inline title's blur]]).
//!
//! The keys move the selection's head over the note's runs of text in
//! document order. Two rules come from the observation rather than from any
//! editor's habits: a key extends a range and never a bare click, and the
//! lines Up and Down walk are the document's own, so the cells of a table row
//! are stepped through one by one rather than jumped over.
//!
//! No gpui here: what needs the painted text asks a [`Geometry`], so the
//! rules are tested over one made up for the test.

use super::view::{word_at, ReadingPos, Run, SelectGesture};
use std::ops::Range;

/// What a key does to the head of the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motion {
    /// Shift+Left and Right: a character, and past the end of a run onto
    /// the start of the next. `forward` is Right; in a right-to-left run
    /// Left is the way forward, here and for [`Motion::Word`].
    Step { forward: bool },
    /// Ctrl+Shift+Left and Right: to the start or the end of a word.
    Word { forward: bool },
    /// Shift+Up and Down, with Ctrl or without.
    Line { down: bool },
    /// Shift+Home and End: the ends of the line on screen.
    Edge { end: bool },
}

/// A caret in the painted text: its x, and the line it stands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    pub x: f32,
    pub top: f32,
    pub height: f32,
}

/// The box a run is painted in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Where the runs of the note are on screen, by [`Run::rich`]. A run that is
/// not painted (off screen, or in a fold) answers `None`.
pub(crate) trait Geometry {
    fn area(&self, rich: usize) -> Option<Area>;
    /// The caret at `offset`. Where a line wraps, one offset is both the end
    /// of a line and the start of the next, and this is the end.
    fn spot(&self, rich: usize, offset: usize) -> Option<Spot>;
    /// The offset nearest a point.
    fn offset_at(&self, rich: usize, x: f32, y: f32) -> Option<usize>;
}

/// The head of a selection on its way: the place, which line it belongs to
/// where a line wraps, and the x that Up and Down keep to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Head {
    pub pos: ReadingPos,
    /// At a wrap, the head is at the end of the line above it (Shift+End
    /// put it there) rather than at the start of the one below.
    pub line_end: bool,
    pub goal: Option<f32>,
}

impl Head {
    pub(crate) fn at(pos: ReadingPos) -> Head {
        Head {
            pos,
            line_end: false,
            goal: None,
        }
    }
}

/// What a motion came to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Moved {
    To(Head),
    /// The line it goes to is in this run, an index into the runs, which is
    /// not painted: scroll it into view and call [`land`].
    Offscreen {
        run: usize,
        goal: f32,
    },
}

fn pos(run: &Run<'_>, offset: usize) -> ReadingPos {
    ReadingPos {
        block: run.block,
        rich: run.rich,
        offset,
    }
}

/// Whether a run is written right to left.
fn rtl(run: &Run<'_>) -> bool {
    scoria_text::bidi::strong_direction(run.text) == Some(scoria_text::bidi::Direction::Rtl)
}

/// The run `at` is in.
fn index(runs: &[Run<'_>], at: ReadingPos) -> Option<usize> {
    runs.iter()
        .position(|r| r.block == at.block && r.rich == at.rich)
}

/// The caret of `head`, on the line it belongs to.
pub(crate) fn spot_of(geo: &impl Geometry, run: &Run<'_>, head: Head) -> Option<Spot> {
    let offset = head.pos.offset;
    let here = geo.spot(run.rich, offset)?;
    // At a wrap the geometry answers the line above. The next character
    // tells whether this is one: it is on the line below, with no line break
    // of the text's own in between.
    let rest = run.text.get(offset..).unwrap_or("");
    if head.line_end || rest.is_empty() || rest.starts_with('\n') {
        return Some(here);
    }
    let next = geo.spot(
        run.rich,
        scoria_text::next_grapheme_boundary(run.text, offset),
    )?;
    if next.top <= here.top + here.height / 2. {
        return Some(here);
    }
    let area = geo.area(run.rich)?;
    Some(Spot {
        x: if rtl(run) { area.right } else { area.left },
        ..next
    })
}

/// Moves `head` one `motion` over `runs`. `None` when the head is not in
/// `runs`, or is not painted and the motion needs the painted text.
pub(crate) fn extend(
    runs: &[Run<'_>],
    geo: &impl Geometry,
    head: Head,
    motion: Motion,
) -> Option<Moved> {
    let ix = index(runs, head.pos)?;
    let run = &runs[ix];
    let offset = head.pos.offset;
    let to = |at: ReadingPos| Some(Moved::To(Head::at(at)));
    match motion {
        Motion::Step { forward } | Motion::Word { forward } => {
            let word = matches!(motion, Motion::Word { .. });
            let forward = forward != rtl(run);
            // The end of one run and the start of the next are two places,
            // and each is a stop.
            if forward && offset >= run.text.len() {
                return to(runs.get(ix + 1).map_or(head.pos, |r| pos(r, 0)));
            }
            if !forward && offset == 0 {
                let above = ix.checked_sub(1).map(|i| &runs[i]);
                return to(above.map_or(head.pos, |r| pos(r, r.text.len())));
            }
            to(pos(
                run,
                match (word, forward) {
                    (false, true) => scoria_text::next_grapheme_boundary(run.text, offset),
                    (false, false) => scoria_text::prev_grapheme_boundary(run.text, offset),
                    (true, true) => scoria_text::next_word_end(run.text, offset),
                    (true, false) => scoria_text::prev_word_start(run.text, offset),
                },
            ))
        }
        Motion::Edge { end } => {
            let area = geo.area(run.rich)?;
            let spot = spot_of(geo, run, head)?;
            // The end of a line is its left edge where text runs that way.
            let x = if end != rtl(run) {
                area.right + 1.
            } else {
                area.left - 1.
            };
            let at = geo.offset_at(run.rich, x, spot.top + spot.height / 2.)?;
            Some(Moved::To(Head {
                line_end: end,
                ..Head::at(pos(run, at))
            }))
        }
        Motion::Line { down } => {
            let area = geo.area(run.rich)?;
            let spot = spot_of(geo, run, head)?;
            let goal = head.goal.unwrap_or(spot.x);
            let middle = spot.top + spot.height / 2.;
            let y = if down {
                middle + spot.height
            } else {
                middle - spot.height
            };
            if y > area.top && y < area.bottom {
                let at = geo.offset_at(run.rich, goal, y)?;
                return Some(Moved::To(settled(geo, run, at, goal, y)));
            }
            let next = if down {
                Some(ix + 1).filter(|i| *i < runs.len())
            } else {
                ix.checked_sub(1)
            };
            let Some(next) = next else {
                // Past the first line is the start of the note, and past the
                // last one its end.
                return to(pos(run, if down { run.text.len() } else { 0 }));
            };
            Some(match land(runs, geo, next, down, goal) {
                Some(head) => Moved::To(head),
                None => Moved::Offscreen { run: next, goal },
            })
        }
    }
}

/// A head put at `at` by a point at height `y`, belonging to the line the
/// point was on.
fn settled(geo: &impl Geometry, run: &Run<'_>, at: usize, goal: f32, y: f32) -> Head {
    let above = geo
        .spot(run.rich, at)
        .is_some_and(|s| s.top <= y && y <= s.top + s.height);
    Head {
        pos: pos(run, at),
        // The end of a wrapped line reached from a point on that line stays
        // on it; the start of the next one is the same offset seen from a
        // point one line further down.
        line_end: above,
        goal: Some(goal),
    }
}

/// The head on the first line of run `ix` coming down onto it, or the last
/// coming up, as near `goal` as that line goes. `None` while it is not
/// painted.
pub(crate) fn land(
    runs: &[Run<'_>],
    geo: &impl Geometry,
    ix: usize,
    down: bool,
    goal: f32,
) -> Option<Head> {
    let run = runs.get(ix)?;
    let area = geo.area(run.rich)?;
    let edge = if down { 0 } else { run.text.len() };
    let half = geo.spot(run.rich, edge)?.height / 2.;
    let y = if down {
        area.top + half
    } else {
        area.bottom - half
    };
    let at = geo.offset_at(run.rich, goal, y)?;
    Some(settled(geo, run, at, goal, y))
}

/// The place in the painted text nearest a point: what a page of lines away
/// comes to. The run closest to the point's height wins, and among those at
/// one height (the cells of a row) the one closest to its x.
pub(crate) fn nearest(runs: &[Run<'_>], geo: &impl Geometry, x: f32, y: f32) -> Option<Head> {
    let away = |low: f32, high: f32, at: f32| (low - at).max(at - high).max(0.);
    let (run, area) = runs
        .iter()
        .filter_map(|r| Some((r, geo.area(r.rich)?)))
        .min_by(|(_, a), (_, b)| {
            let key = |a: &Area| (away(a.top, a.bottom, y), away(a.left, a.right, x));
            key(a)
                .partial_cmp(&key(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
    let half = (area.bottom - area.top).min(2.) / 2.;
    let y = y.clamp(area.top + half, area.bottom - half);
    let at = geo.offset_at(run.rich, x, y)?;
    Some(settled(geo, run, at, x, y))
}

/// What a double or a triple click took, which a Shift+click after it goes
/// on taking whole: words, or paragraphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grain {
    pub by: SelectGesture,
    pub start: ReadingPos,
    pub end: ReadingPos,
}

/// The range of `run` a double or a triple click at `offset` takes.
pub(crate) fn grain_range(run: &Run<'_>, by: SelectGesture, offset: usize) -> Range<usize> {
    match by {
        SelectGesture::Word => word_at(run.text, offset),
        _ => 0..run.text.len(),
    }
}

/// The anchor and the head a Shift+click at `at` leaves. The anchor stays
/// where the last click or drag began, whichever side of it the press is on;
/// with nothing clicked before it is a plain click. After a double or triple
/// click the word (or paragraph) first taken stays in, and the one pressed on
/// is taken whole.
pub(crate) fn shift_click(
    runs: &[Run<'_>],
    anchor: Option<ReadingPos>,
    grain: Option<Grain>,
    at: ReadingPos,
) -> (ReadingPos, ReadingPos) {
    let Some(anchor) = anchor.filter(|a| index(runs, *a).is_some()) else {
        return (at, at);
    };
    let (Some(grain), Some(ix)) = (grain, index(runs, at)) else {
        return (anchor, at);
    };
    let taken = grain_range(&runs[ix], grain.by, at.offset);
    let before = (Some(ix), at.offset) < (index(runs, grain.start), grain.start.offset);
    if before {
        (grain.end, pos(&runs[ix], taken.start))
    } else {
        (grain.start, pos(&runs[ix], taken.end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAR: f32 = 10.;
    const LINE: f32 = 20.;

    /// A page of runs in a fixed-width face: each has a left edge, a top and
    /// a number of characters to a line. A run left out is not painted.
    struct Page(Vec<(usize, f32, f32, usize, usize)>);

    impl Page {
        /// One run under another from the top of the page, each wrapped at
        /// `cols`.
        fn stacked(runs: &[Run<'_>], cols: usize) -> Page {
            let mut top = 0.;
            let rows = runs.iter().map(|r| {
                let at = top;
                top += LINE * r.text.len().div_ceil(cols).max(1) as f32;
                (r.rich, 0., at, cols, r.text.len())
            });
            Page(rows.collect())
        }

        fn of(&self, rich: usize) -> Option<(f32, f32, usize, usize)> {
            let row = self.0.iter().find(|r| r.0 == rich)?;
            Some((row.1, row.2, row.3, row.4))
        }
    }

    impl Geometry for Page {
        fn area(&self, rich: usize) -> Option<Area> {
            let (left, top, cols, len) = self.of(rich)?;
            Some(Area {
                left,
                top,
                right: left + cols as f32 * CHAR,
                bottom: top + LINE * len.div_ceil(cols).max(1) as f32,
            })
        }

        /// The end of a line where it wraps, as gpui answers.
        fn spot(&self, rich: usize, offset: usize) -> Option<Spot> {
            let (left, top, cols, _) = self.of(rich)?;
            let line = offset.saturating_sub(1) / cols;
            Some(Spot {
                x: left + (offset - line * cols) as f32 * CHAR,
                top: top + line as f32 * LINE,
                height: LINE,
            })
        }

        fn offset_at(&self, rich: usize, x: f32, y: f32) -> Option<usize> {
            let (left, top, cols, len) = self.of(rich)?;
            let line = ((y - top) / LINE).floor().max(0.) as usize;
            let col = ((x - left) / CHAR).round().clamp(0., cols as f32) as usize;
            Some((line * cols + col).min(len))
        }
    }

    fn note<'a>(texts: &[&'a str]) -> Vec<Run<'a>> {
        let run = |(ix, text): (usize, &&'a str)| Run {
            block: ix,
            rich: ix + 100,
            text,
            before: "\n",
        };
        texts.iter().enumerate().map(run).collect()
    }

    fn at(ix: usize, offset: usize) -> ReadingPos {
        ReadingPos {
            block: ix,
            rich: ix + 100,
            offset,
        }
    }

    /// The places the head passes through as `motion` is pressed `n` times.
    fn walk(
        runs: &[Run<'_>],
        page: &Page,
        from: ReadingPos,
        motion: Motion,
        n: usize,
    ) -> Vec<(usize, usize)> {
        let mut head = Head::at(from);
        let mut out = Vec::new();
        for _ in 0..n {
            match extend(runs, page, head, motion) {
                Some(Moved::To(to)) => head = to,
                other => panic!("{other:?}"),
            }
            out.push((head.pos.block, head.pos.offset));
        }
        out
    }

    const SENTENCE: &str = "Alpha beta gamma delta epsilon.";
    const SECOND: &str = "Second paragraph with bold words";

    /// `s16`: the end of a paragraph and the start of the next are a press
    /// apart, both ways.
    #[test]
    fn a_character_step_stops_at_both_sides_of_a_block_break() {
        let runs = note(&[SENTENCE, SECOND]);
        let page = Page::stacked(&runs, 80);
        let right = Motion::Step { forward: true };
        assert_eq!(
            walk(&runs, &page, at(0, 30), right, 4),
            [(0, 31), (1, 0), (1, 1), (1, 2)]
        );
        let left = Motion::Step { forward: false };
        assert_eq!(
            walk(&runs, &page, at(1, 1), left, 3),
            [(1, 0), (0, 31), (0, 30)]
        );
        // The ends of the note hold.
        assert_eq!(walk(&runs, &page, at(0, 1), left, 2), [(0, 0), (0, 0)]);
        let end = SECOND.len();
        assert_eq!(walk(&runs, &page, at(1, end), right, 1), [(1, end)]);
    }

    /// `s16`, `wordRight` and `wordLeft`: forward to the ends of words, back
    /// to their starts, the full stop and the block break each a stop.
    #[test]
    fn a_word_step_goes_to_word_ends_forward_and_word_starts_back() {
        let runs = note(&[SENTENCE, SECOND]);
        let page = Page::stacked(&runs, 80);
        assert_eq!(
            walk(&runs, &page, at(0, 26), Motion::Word { forward: true }, 4),
            [(0, 30), (0, 31), (1, 0), (1, 6)]
        );
        assert_eq!(
            walk(&runs, &page, at(1, 1), Motion::Word { forward: false }, 4),
            [(1, 0), (0, 31), (0, 30), (0, 23)]
        );
    }

    /// `s1d`: in a Hebrew paragraph Left goes on through the text and Right
    /// goes back.
    #[test]
    fn left_is_forward_in_a_right_to_left_run() {
        let runs = note(&["שלום עולם"]);
        let page = Page::stacked(&runs, 80);
        let go = |motion| walk(&runs, &page, at(0, 4), motion, 1)[0].1;
        assert_eq!(go(Motion::Step { forward: false }), 6);
        assert_eq!(go(Motion::Step { forward: true }), 2);
        assert_eq!(go(Motion::Word { forward: false }), 8);
        assert_eq!(go(Motion::Word { forward: true }), 0);
    }

    /// Up and Down keep the x they started from through a shorter line, go
    /// through a paragraph's wrapped lines one at a time, and stop at the
    /// ends of the note.
    #[test]
    fn a_line_step_keeps_its_column_and_walks_wrapped_lines() {
        let runs = note(&["abcdefghijklmnopqrstuvwxyz", "ab", "abcdefghij"]);
        let page = Page::stacked(&runs, 10);
        let down = Motion::Line { down: true };
        assert_eq!(
            walk(&runs, &page, at(0, 7), down, 6),
            [(0, 17), (0, 26), (1, 2), (2, 7), (2, 10), (2, 10)]
        );
        let up = Motion::Line { down: false };
        assert_eq!(
            walk(&runs, &page, at(2, 7), up, 6),
            [(1, 2), (0, 26), (0, 17), (0, 7), (0, 0), (0, 0)]
        );
    }

    /// `s16`, `down`: `A`, `B`, `one`, `two` are four presses, though a row's
    /// cells are at one height.
    #[test]
    fn a_line_step_visits_every_cell_of_a_row() {
        let runs = note(&["before the table", "A", "B", "one", "two", "after"]);
        let page = Page(vec![
            (100, 0., 0., 80, 16),
            (101, 0., 20., 5, 1),
            (102, 60., 20., 5, 1),
            (103, 0., 40., 5, 3),
            (104, 60., 40., 5, 3),
            (105, 0., 60., 80, 5),
        ]);
        assert_eq!(
            walk(&runs, &page, at(0, 14), Motion::Line { down: true }, 5),
            [(1, 1), (2, 1), (3, 3), (4, 3), (5, 5)]
        );
    }

    /// Home and End are the line on screen, and pressing one again stays
    /// there, though the end of a wrapped line and the start of the next are
    /// one offset.
    #[test]
    fn the_line_ends_hold_at_a_wrap() {
        let runs = note(&["abcdefghijklmnopqrstuvwxyz"]);
        let page = Page::stacked(&runs, 10);
        let end = Motion::Edge { end: true };
        assert_eq!(walk(&runs, &page, at(0, 13), end, 2), [(0, 20), (0, 20)]);
        let home = Motion::Edge { end: false };
        assert_eq!(walk(&runs, &page, at(0, 13), home, 2), [(0, 10), (0, 10)]);
        // Down from the end of a line is the end of the next.
        let Some(Moved::To(head)) = extend(&runs, &page, Head::at(at(0, 3)), end) else {
            panic!("End moves");
        };
        let Some(Moved::To(head)) = extend(&runs, &page, head, Motion::Line { down: true }) else {
            panic!("Down moves");
        };
        assert_eq!(head.pos.offset, 20);
    }

    /// A line below the view is asked for rather than guessed at, and is
    /// landed on at the column once it is there.
    #[test]
    fn a_line_that_is_not_painted_is_asked_for() {
        let runs = note(&["abcdefghij", "abcdefghij"]);
        let page = Page(vec![(100, 0., 0., 10, 10)]);
        let down = Motion::Line { down: true };
        assert_eq!(
            extend(&runs, &page, Head::at(at(0, 4)), down),
            Some(Moved::Offscreen { run: 1, goal: 40. })
        );
        assert_eq!(land(&runs, &page, 1, true, 40.), None);
        let page = Page::stacked(&runs, 10);
        let head = land(&runs, &page, 1, true, 40.).expect("painted now");
        assert_eq!((head.pos, head.goal), (at(1, 4), Some(40.)));
    }

    #[test]
    fn a_page_lands_on_the_nearest_run() {
        let runs = note(&["abcdefghij", "ab", "cd"]);
        // A gap under the first, and two cells side by side.
        let page = Page(vec![
            (100, 0., 0., 10, 10),
            (101, 0., 60., 5, 2),
            (102, 60., 60., 5, 2),
        ]);
        let hit = |x, y| nearest(&runs, &page, x, y).map(|h| (h.pos.block, h.pos.offset));
        assert_eq!(hit(30., 25.), Some((0, 3)));
        assert_eq!(hit(10., 70.), Some((1, 1)));
        assert_eq!(hit(70., 500.), Some((2, 1)));
        assert_eq!(nearest(&runs, &Page(Vec::new()), 0., 0.), None);
    }

    /// `s10`: the anchor stays put through any number of Shift+clicks, on
    /// either side of it, and with nothing clicked first there is none.
    #[test]
    fn a_shift_click_moves_only_the_head() {
        let runs = note(&["Heading one", SENTENCE, "Last words here."]);
        let anchor = at(1, 13);
        for head in [at(2, 5), at(1, 19), at(0, 3)] {
            assert_eq!(shift_click(&runs, Some(anchor), None, head), (anchor, head));
        }
        assert_eq!(
            shift_click(&runs, None, None, at(1, 13)),
            (at(1, 13), at(1, 13))
        );
        // An anchor left over from another note is none either.
        assert_eq!(
            shift_click(&runs, Some(at(9, 0)), None, at(1, 2)),
            (at(1, 2), at(1, 2))
        );
    }

    /// `s11`: after a double click on `gamma`, a Shift+click in `epsilon`
    /// takes through its end, and one in `Alpha` takes from its start with
    /// `gamma` still in; after a triple click whole paragraphs are taken.
    #[test]
    fn a_shift_click_after_a_double_or_triple_click_takes_whole_words_or_blocks() {
        let runs = note(&["Heading one", SENTENCE, SECOND]);
        let gamma = Grain {
            by: SelectGesture::Word,
            start: at(1, 11),
            end: at(1, 16),
        };
        let click = |grain: Grain, to| shift_click(&runs, Some(grain.start), Some(grain), to);
        assert_eq!(click(gamma, at(1, 26)), (at(1, 11), at(1, 30)));
        assert_eq!(click(gamma, at(1, 2)), (at(1, 16), at(1, 0)));
        assert_eq!(click(gamma, at(1, 13)), (at(1, 11), at(1, 16)));
        let block = Grain {
            by: SelectGesture::Line,
            start: at(1, 0),
            end: at(1, SENTENCE.len()),
        };
        assert_eq!(click(block, at(2, 10)), (at(1, 0), at(2, SECOND.len())));
        assert_eq!(click(block, at(0, 3)), (at(1, SENTENCE.len()), at(0, 0)));
    }
}
