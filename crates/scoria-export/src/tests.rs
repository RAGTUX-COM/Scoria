use super::*;
use crate::layout::{Item, Page, PathOp};
use std::sync::Arc;

const REGULAR: &[u8] = include_bytes!("../../scoria/assets/fonts/Inter-Regular.ttf");
const ITALIC: &[u8] = include_bytes!("../../scoria/assets/fonts/Inter-Italic.ttf");
const BOLD: &[u8] = include_bytes!("../../scoria/assets/fonts/Inter-Bold.ttf");
const BOLD_ITALIC: &[u8] = include_bytes!("../../scoria/assets/fonts/Inter-BoldItalic.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../../scoria/assets/fonts/Inter-SemiBold.ttf");
const DISPLAY: &[u8] = include_bytes!("../../scoria/assets/fonts/Rubik-Black.ttf");
const INFO: &str = include_str!("../../scoria/assets/icons/info.svg");

pub(crate) fn fonts() -> Fonts {
    Fonts::new(FontFiles {
        regular: REGULAR,
        italic: ITALIC,
        bold: BOLD,
        bold_italic: BOLD_ITALIC,
        semibold: SEMIBOLD,
        display: DISPLAY,
    })
}

pub(crate) fn para(text: &str) -> Block {
    Block::Paragraph(vec![Inline::plain(text)])
}

fn lorem(n: usize) -> Vec<Block> {
    (1..=n)
        .map(|i| {
            para(&format!(
                "Paragraph {i}. Lorem ipsum dolor sit amet, consectetur adipiscing elit. \
                 Lorem ipsum dolor sit amet, consectetur adipiscing elit. Lorem ipsum dolor \
                 sit amet, consectetur adipiscing elit."
            ))
        })
        .collect()
}

// ---- settings and geometry ------------------------------------------------------

#[test]
fn page_sizes_are_chromiums_points_and_landscape_swaps_them() {
    let mut s = PdfSettings::default();
    assert_eq!(s.page_size, PageSize::Letter);
    assert_eq!(s.geometry().width, 612.0);
    assert_eq!(s.geometry().height, 792.0);
    s.page_size = PageSize::A4;
    assert_eq!(s.page_size.points(), (595.92, 842.88));
    s.landscape = true;
    let g = s.geometry();
    assert_eq!((g.width, g.height), (842.88, 595.92));
    assert_eq!(PageSize::parse("Tabloid"), Some(PageSize::Tabloid));
    assert_eq!(PageSize::parse("letter"), None);
}

#[test]
fn margin_values_are_obsidians_strings_and_the_text_edge_is_where_it_was_measured() {
    assert_eq!(Margin::Default.value(), "0");
    assert_eq!(Margin::None.value(), "1");
    assert_eq!(Margin::Minimal.value(), "2");
    assert_eq!(Margin::parse("2"), Some(Margin::Minimal));
    let labels: Vec<_> = Margin::ALL.iter().map(|m| m.label()).collect();
    assert_eq!(labels, ["Default", "Minimal", "None"]);
    let mut s = PdfSettings::default();
    assert_eq!(s.geometry().origin.0, 51.75);
    s.margin = Margin::Minimal;
    assert_eq!(s.geometry().origin.0, 24.0);
    s.margin = Margin::None;
    assert_eq!(s.geometry().origin.0, 24.0);
}

#[test]
fn downscale_widens_the_content_box_in_layout_pixels() {
    let mut s = PdfSettings::default();
    let full = s.geometry();
    s.downscale_percent = 50;
    let half = s.geometry();
    assert!((half.content.0 - 2.0 * full.content.0).abs() < 0.01);
    assert!((half.scale - 0.375).abs() < 1e-6);
}

// ---- layout and pagination -----------------------------------------------------

#[test]
fn sixty_paragraphs_take_several_letter_pages_and_fewer_at_tabloid_landscape_and_half_scale() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = lorem(60);
    let (_, letter) = paginate("Note", &blocks, &PdfSettings::default(), &fonts, &palette);
    // Obsidian took 5 Letter pages for this fixture; the layout is not
    // Chromium's, so only the neighbourhood is held.
    assert!((4..=7).contains(&letter.len()), "{} pages", letter.len());
    let small = PdfSettings {
        page_size: PageSize::Tabloid,
        landscape: true,
        downscale_percent: 50,
        ..PdfSettings::default()
    };
    let (_, tabloid) = paginate("Note", &blocks, &small, &fonts, &palette);
    assert!((1..=3).contains(&tabloid.len()), "{} pages", tabloid.len());
    // Every paragraph is somewhere, in order.
    let all: String = letter
        .iter()
        .map(|p| p.text())
        .collect::<Vec<_>>()
        .join(" ");
    let first = all.find("Paragraph 1.").unwrap();
    let last = all.find("Paragraph 60.").unwrap();
    assert!(first < last);
}

#[test]
fn nothing_is_drawn_below_the_content_box() {
    let fonts = fonts();
    let palette = Palette::light();
    let (g, pages) = paginate(
        "Note",
        &lorem(30),
        &PdfSettings::default(),
        &fonts,
        &palette,
    );
    for page in &pages {
        for item in &page.items {
            if let Item::Text(run) = item {
                assert!(run.y <= g.content.1 + 0.01, "{} at {}", run.text, run.y);
                assert!(
                    run.x + run.width() <= g.content.0 + 0.5,
                    "{} too wide",
                    run.text
                );
            }
        }
    }
}

#[test]
fn the_title_comes_first_only_when_asked_for() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![para("Body")];
    let (_, without) = paginate(
        "My note",
        &blocks,
        &PdfSettings::default(),
        &fonts,
        &palette,
    );
    assert_eq!(without[0].text(), "Body");
    let with = PdfSettings {
        include_name: true,
        ..PdfSettings::default()
    };
    let (_, pages) = paginate("My note", &blocks, &with, &fonts, &palette);
    assert_eq!(pages[0].text(), "My note Body");
}

#[test]
fn a_long_word_is_broken_rather_than_overflowing() {
    let fonts = fonts();
    let palette = Palette::light();
    let word = "x".repeat(400);
    let (pages, _) = layout::layout(&[para(&word)], None, 300.0, None, &fonts, &palette);
    let mut lines = 0;
    for item in &pages[0].items {
        if let Item::Text(run) = item {
            assert!(run.x + run.width() <= 300.5);
            lines += 1;
        }
    }
    assert!(lines > 1);
}

#[test]
fn a_heading_is_bold_and_larger_than_body_text() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![
        Block::Heading {
            level: 1,
            content: vec![Inline::plain("Title")],
        },
        para("Body"),
    ];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let runs: Vec<_> = pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(runs[0].face, Face::Bold);
    assert!(runs[0].size > runs[1].size);
    assert!(runs[0].y < runs[1].y);
}

#[test]
fn code_is_set_in_the_typewriter_face_and_highlighted() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![Block::Code {
        language: Some("rust".into()),
        text: "fn main() {\n    let x = 1;\n}\n".into(),
    }];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let runs: Vec<_> = pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text(r) => Some(r),
            _ => None,
        })
        .collect();
    assert!(runs.iter().all(|r| r.face == Face::Mono));
    let keyword = runs.iter().find(|r| r.text == "fn").unwrap();
    assert_eq!(keyword.color, palette.code[2]);
    // The indentation is kept: `let` sits right of `fn`.
    let let_ = runs.iter().find(|r| r.text.contains("let")).unwrap();
    assert!(let_.x > keyword.x);
    // The block's ground is painted behind it.
    assert!(pages[0]
        .items
        .iter()
        .any(|i| matches!(i, Item::Rect { color, .. } if *color == palette.code_background)));
}

#[test]
fn math_is_typeset_in_the_katex_faces() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![
        Block::Math(r"\frac{a}{b}".into()),
        Block::Paragraph(vec![Inline::plain("so "), Inline::Math("x^2".into())]),
    ];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let math: Vec<_> = pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text(r) if matches!(r.face, Face::Math(_)) => Some(r),
            _ => None,
        })
        .collect();
    assert!(math.len() >= 4, "{math:?}");
    assert!(math
        .iter()
        .all(|r| r.glyphs[0].id != 0 && r.glyphs[0].id != u16::MAX));
    // The fraction bar.
    assert!(pages[0]
        .items
        .iter()
        .any(|i| matches!(i, Item::Rect { .. })));
}

#[test]
fn a_mermaid_fence_is_drawn_as_its_diagram() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![Block::Code {
        language: Some("mermaid".into()),
        text: "flowchart LR\n    A[Start] --> B[End]\n".into(),
    }];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let items = &pages[0].items;
    let texts: Vec<_> = items
        .iter()
        .filter_map(|i| match i {
            Item::Text(r) => Some(r.text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        texts.contains(&"Start") && texts.contains(&"End"),
        "{texts:?}"
    );
    // Two node boxes filled, their borders and the edge stroked, the arrow.
    assert!(
        items
            .iter()
            .filter(|i| matches!(i, Item::Path { fill: true, .. }))
            .count()
            >= 3
    );
    assert!(items
        .iter()
        .any(|i| matches!(i, Item::Path { fill: false, .. })));
    // No code band behind it.
    assert!(!items
        .iter()
        .any(|i| matches!(i, Item::Rect { color, .. } if *color == palette.code_background)));

    // A broken fence prints the message in the error colour.
    let blocks = vec![Block::Code {
        language: Some("mermaid".into()),
        text: "notADiagram\n".into(),
    }];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let words: String = pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text(r) if r.color == palette.math_error => Some(r.text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(words.contains("diagram"), "{words}");
}

#[test]
fn a_dotted_mermaid_edge_is_dashed_and_a_solid_one_is_not() {
    let fonts = fonts();
    let palette = Palette::light();
    let dashed = |text: &str| {
        let blocks = vec![Block::Code {
            language: Some("mermaid".into()),
            text: text.into(),
        }];
        let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
        pages[0]
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Path {
                    fill: false, dash, ..
                } if !dash.is_empty() => Some(dash.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let dots = dashed("flowchart LR\n    A -.-> B\n");
    assert_eq!(dots.len(), 1, "{dots:?}");
    assert!(dots[0].len() % 2 == 0 && dots[0].iter().all(|d| *d >= 0.0));
    assert!(dashed("flowchart LR\n    A --> B\n").is_empty());
}

#[test]
fn a_dash_array_is_scaled_made_even_and_solid_when_it_cannot_dash() {
    assert_eq!(layout::dash_array(&[3.0], 2.0), vec![6.0, 6.0]);
    assert_eq!(
        layout::dash_array(&[2.0, 1.0, 4.0], 1.0),
        vec![2.0, 1.0, 4.0, 2.0, 1.0, 4.0]
    );
    assert_eq!(layout::dash_array(&[0.0, 4.0], 1.0), vec![0.0, 4.0]);
    assert!(layout::dash_array(&[], 1.0).is_empty());
    assert!(layout::dash_array(&[0.0, 0.0], 1.0).is_empty());
    assert!(layout::dash_array(&[3.0, -1.0], 1.0).is_empty());
}

/// The left edge of the first run of text, and the bounding box of the
/// paths filled in `color`.
fn callout_parts(page: &Page, color: Color) -> (f32, Option<(f32, f32, f32, f32)>) {
    let x = page
        .items
        .iter()
        .find_map(|i| match i {
            Item::Text(r) => Some(r.x),
            _ => None,
        })
        .unwrap();
    let mut b: Option<(f32, f32, f32, f32)> = None;
    for item in &page.items {
        if let Item::Path {
            ops,
            fill: true,
            color: c,
            ..
        } = item
        {
            assert_eq!(*c, color);
            for op in ops {
                let (x, y) = match *op {
                    PathOp::Move(x, y) | PathOp::Line(x, y) => (x, y),
                    PathOp::Quad(_, _, x, y) | PathOp::Cubic(_, _, _, _, x, y) => (x, y),
                    PathOp::Close => continue,
                };
                let (x0, y0, x1, y1) = b.get_or_insert((x, y, x, y));
                *x0 = x0.min(x);
                *y0 = y0.min(y);
                *x1 = x1.max(x);
                *y1 = y1.max(y);
            }
        }
    }
    (x, b)
}

#[test]
fn a_callout_draws_its_icon_in_its_colour_before_the_title() {
    let fonts = fonts();
    let palette = Palette::light();
    let blue = Color::rgb(0x086ddd);
    let callout = |icon: Option<&str>| Block::Callout {
        color: blue,
        icon: icon.map(str::to_string),
        title: vec![Inline::plain("Info")],
        children: vec![para("Body")],
    };
    let (pages, _) = layout::layout(&[callout(None)], None, 500.0, None, &fonts, &palette);
    let (bare, none) = callout_parts(&pages[0], blue);
    assert!(none.is_none());

    let (pages, _) = layout::layout(&[callout(Some(INFO))], None, 500.0, None, &fonts, &palette);
    let (x, icon) = callout_parts(&pages[0], blue);
    // The title moves over by the icon and the reading view's 8 px gap.
    assert!((x - bare - 24.0).abs() < 0.01, "{bare} {x}");
    // The icon is 16 square from the column's left, centred on the
    // title's line; its circle (radius 10 on the 24 grid, 2 wide) reaches
    // to 1 unit, two thirds of a pixel, from the box's edges.
    let (x0, y0, x1, y1) = icon.unwrap();
    let unit = 16.0 / 24.0;
    let top = 12.0 + (layout::BASE * layout::LINE_HEIGHT - 16.0) / 2.0;
    let near = |a: f32, b: f32| (a - b).abs() < 0.3;
    assert!(
        near(x0, bare + unit) && near(x1, bare + 23.0 * unit),
        "{icon:?}"
    );
    assert!(
        near(y0, top + unit) && near(y1, top + 23.0 * unit),
        "{icon:?}"
    );

    // A drawing that does not parse leaves the title where it was.
    let (pages, _) = layout::layout(
        &[callout(Some("not svg"))],
        None,
        500.0,
        None,
        &fonts,
        &palette,
    );
    assert_eq!(callout_parts(&pages[0], blue), (bare, None));
}

#[test]
fn every_stroke_of_an_icon_becomes_a_filled_outline() {
    // info: a circle and two lines, the dot a zero-length line that only
    // its round caps draw.
    let paths = layout::icon_paths(INFO);
    assert_eq!(paths.len(), 3);
    assert!(paths.iter().all(|p| p.len() > 2));
    assert!(layout::icon_paths("<svg").is_empty());
}

#[test]
fn a_container_broken_across_pages_paints_its_bar_on_both() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![Block::Quote(lorem(40))];
    let (pages, _) = layout::layout(&blocks, None, 400.0, Some(500.0), &fonts, &palette);
    assert!(pages.len() > 1);
    for page in &pages {
        assert!(page.items.iter().any(
            |i| matches!(i, Item::Rect { color, w, .. } if *color == palette.quote_border && *w == 2.0)
        ));
    }
}

#[test]
fn lists_draw_markers_and_tables_their_rules() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![
        Block::List {
            tight: true,
            items: vec![
                ListItem {
                    marker: Marker::Number(1),
                    children: vec![para("one")],
                },
                ListItem {
                    marker: Marker::Task { done: true },
                    children: vec![para("done")],
                },
            ],
        },
        Block::Table {
            alignments: vec![Align::Left, Align::Right],
            header: vec![vec![Inline::plain("A")], vec![Inline::plain("B")]],
            rows: vec![vec![vec![Inline::plain("1")], vec![Inline::plain("2")]]],
        },
    ];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let text = pages[0].text();
    assert!(text.contains("1. one"), "{text}");
    assert!(text.contains("A B 1 2"), "{text}");
    // The done task is struck through.
    assert!(pages[0]
        .items
        .iter()
        .any(|i| matches!(i, Item::Line { .. })));
    assert!(pages[0]
        .items
        .iter()
        .any(|i| matches!(i, Item::Path { .. })));
}

// ---- the written PDF ------------------------------------------------------------

/// The inked runs along row `y` of a rendered page, as (start, length).
fn ink_runs(bitmap: &scoria_pdf::Bitmap, y: u32, x0: u32, x1: u32) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for x in x0..x1 {
        let i = ((y * bitmap.width + x) * 4) as usize;
        if bitmap.rgba[i] < 128 {
            match runs.last_mut() {
                Some((start, len)) if *start + *len == x => *len += 1,
                _ => runs.push((x, 1)),
            }
        }
    }
    runs
}

#[test]
fn a_dashed_path_prints_dashed_in_the_pdf() {
    let fonts = fonts();
    let palette = Palette::light();
    let geometry = PdfSettings::default().geometry();
    let line = |dash: Vec<f32>| Item::Path {
        ops: vec![PathOp::Move(0.0, 10.0), PathOp::Line(400.0, 10.0)],
        fill: false,
        stroke: 4.0,
        color: Color::rgb(0x000000),
        dash,
    };
    let page = Page {
        items: vec![line(vec![20.0, 20.0])],
    };
    let bytes = pdf::write_pdf("x", &geometry, &[page], &fonts, &palette).unwrap();
    let doc = scoria_pdf::Document::open(bytes).unwrap();
    let bitmap = doc.render(0, 1.0).unwrap();
    let (ox, oy) = geometry.origin;
    let k = geometry.scale;
    let y = (oy + 10.0 * k) as u32;
    let (x0, x1) = (ox as u32, (ox + 400.0 * k) as u32);
    // 20 px on, 20 off, at 0.75 pt a pixel: ten dashes of 15 pt.
    let runs = ink_runs(&bitmap, y, x0, x1 + 1);
    assert_eq!(runs.len(), 10, "{runs:?}");
    for (_, len) in &runs {
        assert!((13..=17).contains(len), "{runs:?}");
    }

    // Solid stays one run.
    let page = Page {
        items: vec![line(Vec::new())],
    };
    let bytes = pdf::write_pdf("x", &geometry, &[page], &fonts, &palette).unwrap();
    let bitmap = scoria_pdf::Document::open(bytes)
        .unwrap()
        .render(0, 1.0)
        .unwrap();
    assert_eq!(ink_runs(&bitmap, y, x0, x1 + 1).len(), 1);
}

#[test]
fn a_callouts_icon_prints_in_the_pdf_in_its_colour() {
    let fonts = fonts();
    let palette = Palette::light();
    let settings = PdfSettings::default();
    let geometry = settings.geometry();
    let blue = Color::rgb(0x086ddd);
    // Where the icon sits: the callout's content edge, 24 px in, and the
    // title's line, 12 px down. The title is empty, so only the icon can
    // ink it.
    let inked = |icon: Option<&str>| {
        let blocks = vec![Block::Callout {
            color: blue,
            icon: icon.map(str::to_string),
            title: Vec::new(),
            children: Vec::new(),
        }];
        let bytes = export_pdf("x", &blocks, &settings, &fonts, &palette).unwrap();
        let bitmap = scoria_pdf::Document::open(bytes)
            .unwrap()
            .render(0, 2.0)
            .unwrap();
        let (ox, oy) = geometry.origin;
        let k = geometry.scale * 2.0;
        let px = |v: f32| v as u32;
        let mut n = 0;
        for y in px(oy * 2.0 + 12.0 * k)..px(oy * 2.0 + 36.0 * k) {
            for x in px(ox * 2.0 + 24.0 * k)..px(ox * 2.0 + 40.0 * k) {
                let i = ((y * bitmap.width + x) * 4) as usize;
                let (r, b) = (bitmap.rgba[i], bitmap.rgba[i + 2]);
                if r < 100 && b > 150 {
                    n += 1;
                }
            }
        }
        n
    };
    assert_eq!(inked(None), 0);
    assert!(inked(Some(INFO)) > 50);
}

#[test]
fn the_pdf_reads_back_with_its_pages_size_title_and_text() {
    let fonts = fonts();
    let palette = Palette::light();
    let mut blocks = vec![Block::Heading {
        level: 1,
        content: vec![Inline::plain("Heading")],
    }];
    blocks.push(Block::Paragraph(vec![
        Inline::plain("A link to "),
        Inline::Text {
            text: "the site".into(),
            style: SpanStyle::default(),
            link: Some("https://scoria.cc/".into()),
        },
        Inline::plain(" and café."),
    ]));
    blocks.extend(lorem(60));
    let settings = PdfSettings::default();
    let (_, pages) = paginate("Note", &blocks, &settings, &fonts, &palette);
    let bytes = export_pdf("Note", &blocks, &settings, &fonts, &palette).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let doc = scoria_pdf::Document::open(bytes.clone()).unwrap();
    assert_eq!(doc.page_count(), pages.len());
    let size = doc.page_size(0).unwrap();
    assert_eq!((size.width, size.height), (612.0, 792.0));
    assert_eq!(doc.title().as_deref(), Some("Note"));
    let text = doc.page_text(0).unwrap();
    assert!(text.contains("Heading"), "{text}");
    assert!(text.contains("café"), "{text}");
    assert!(text.contains("Paragraph 1."), "{text}");
    let last = doc.page_text(doc.page_count() - 1).unwrap();
    assert!(last.contains("Paragraph 60."), "{last}");
    // The link is an annotation.
    let raw = String::from_utf8_lossy(&bytes);
    assert!(
        raw.contains("/Annot") || raw.contains("/Link"),
        "no link annotation"
    );
    // The fonts are embedded subsets.
    assert!(raw.contains("FontFile2") || raw.contains("FontFile3"));
}

#[test]
fn a_landscape_a5_pdf_has_the_swapped_size() {
    let fonts = fonts();
    let palette = Palette::light();
    let settings = PdfSettings {
        page_size: PageSize::A5,
        landscape: true,
        ..PdfSettings::default()
    };
    let bytes = export_pdf("x", &[para("Hello")], &settings, &fonts, &palette).unwrap();
    let doc = scoria_pdf::Document::open(bytes).unwrap();
    let size = doc.page_size(0).unwrap();
    assert_eq!((size.width, size.height), (595.92, 420.0));
}

#[test]
fn an_empty_note_is_still_one_page() {
    let fonts = fonts();
    let palette = Palette::light();
    let bytes = export_pdf("x", &[], &PdfSettings::default(), &fonts, &palette).unwrap();
    let doc = scoria_pdf::Document::open(bytes).unwrap();
    assert_eq!(doc.page_count(), 1);
}

fn png(w: u32, h: u32) -> Arc<Vec<u8>> {
    let mut png = Vec::new();
    image::RgbaImage::new(w, h)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    Arc::new(png)
}

/// A picture among words stands on their baseline, between them, and
/// makes its line as tall as itself: the words after it are on the same
/// line, to its right, with their baseline at the picture's foot.
#[test]
fn a_picture_among_words_stands_on_their_baseline() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![
        Block::Paragraph(vec![
            Inline::plain("Look: "),
            Inline::Image {
                data: png(80, 40),
                width: None,
                height: None,
            },
            Inline::plain(" here"),
        ]),
        para("next"),
    ];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let items = &pages[0].items;
    let (ix, iy, iw, ih) = items
        .iter()
        .find_map(|i| match i {
            Item::Image { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .expect("the picture is drawn");
    assert_eq!((iw, ih), (80.0, 40.0));
    let run = |t: &str| {
        items
            .iter()
            .find_map(|i| match i {
                Item::Text(r) if r.text.contains(t) => Some((r.x, r.y)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{t} not drawn"))
    };
    let (look_x, look_y) = run("Look");
    let (here_x, here_y) = run("here");
    assert!(look_x < ix && ix + iw < here_x, "between the words");
    assert!((look_y - here_y).abs() < 0.01, "one line");
    assert!((iy + ih - look_y).abs() < 0.01, "the foot on the baseline");
    // The line's top is the picture's: it starts where the page does, and
    // the words sit a picture's height down.
    assert!(iy.abs() < 0.01, "the line rises to hold the picture: {iy}");
    assert!(look_y >= ih);
}

/// A picture wider than the line is drawn as wide as the line, its ratio
/// kept, and its size hint is honoured as a block image's is.
#[test]
fn a_picture_among_words_is_capped_at_the_line_and_takes_its_hint() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![Block::Paragraph(vec![
        Inline::plain("a "),
        Inline::Image {
            data: png(1000, 100),
            width: None,
            height: None,
        },
        Inline::plain(" b "),
        Inline::Image {
            data: png(80, 40),
            width: Some(20.0),
            height: None,
        },
    ])];
    let (pages, _) = layout::layout(&blocks, None, 500.0, None, &fonts, &palette);
    let sizes: Vec<(f32, f32)> = pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Image { w, h, .. } => Some((*w, *h)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [(500.0, 50.0), (20.0, 10.0)]);
}

#[test]
fn an_image_is_drawn_into_the_pdf() {
    let fonts = fonts();
    let palette = Palette::light();
    let mut png = Vec::new();
    {
        let mut img = image::RgbaImage::new(40, 20);
        for p in img.pixels_mut() {
            *p = image::Rgba([200, 30, 30, 255]);
        }
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
    }
    let blocks = vec![Block::Image {
        data: Arc::new(png),
        width: Some(200.0),
        height: None,
    }];
    let bytes = export_pdf("x", &blocks, &PdfSettings::default(), &fonts, &palette).unwrap();
    let doc = scoria_pdf::Document::open(bytes).unwrap();
    let page = doc.render(0, 1.0).unwrap();
    // Somewhere near the top left of the content box is the red.
    let at = |x: u32, y: u32| {
        let i = ((y * page.width + x) * 4) as usize;
        (page.rgba[i], page.rgba[i + 1], page.rgba[i + 2])
    };
    let (r, g, b) = at(60, 60);
    assert!(r > 150 && g < 80 && b < 80, "{:?}", (r, g, b));
}

#[test]
fn a_tables_header_row_goes_over_with_its_first_row() {
    let fonts = fonts();
    let palette = Palette::light();
    let blocks = vec![
        para("Above"),
        Block::Table {
            alignments: vec![Align::Left],
            header: vec![vec![Inline::plain("Head")]],
            rows: vec![vec![vec![Inline::plain("Body")]]],
        },
    ];
    let (pages, _) = layout::layout(&blocks, None, 300.0, Some(90.0), &fonts, &palette);
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].text(), "Above");
    assert_eq!(pages[1].text(), "Head Body");
}
