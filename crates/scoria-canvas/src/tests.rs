use super::*;

// ---- fixtures ---------------------------------------------------------------
// Copied from `crates/scoria-formats/tests/canvas`: what the Obsidian probe
// wrote into a scratch vault (`*.in`) and what Obsidian 1.14.4 wrote back
// (`*.out`). The writer is scoria-formats' job; what this crate owes is that
// a `Scene` with no edits, or with an edit undone, hands it the same model.

const ORDER_IN: &str = r##"{
  "nodes": [
    {"id": "t1", "type": "text", "text": "A", "x": 0, "y": 0, "width": 100, "height": 50},
    {"id": "g1", "type": "group", "x": -10, "y": -10, "width": 400, "height": 400, "label": "G1"},
    {"id": "t2", "type": "text", "text": "B", "x": 0, "y": 100, "width": 100, "height": 50, "color": "2"},
    {"id": "g2", "type": "group", "x": 500, "y": 500, "width": 100, "height": 100},
    {"id": "t3", "type": "text", "text": "C", "x": 0, "y": 200, "width": 100, "height": 50}
  ],
  "edges": [
    {"id": "e2", "fromNode": "t2", "fromSide": "bottom", "toNode": "t3", "toSide": "top"},
    {"id": "e1", "fromNode": "t1", "fromSide": "bottom", "toNode": "t2", "toSide": "top"},
    {"label": "all four", "color": "5", "toEnd": "none", "fromEnd": "arrow", "id": "e3", "fromNode": "t3", "fromSide": "right", "toNode": "t1", "toSide": "right"}
  ]
}
"##;

const ORDER_OUT: &str = concat!(
    "{\n",
    "\t\"nodes\":[\n",
    "\t\t{\"id\":\"g1\",\"type\":\"group\",\"x\":-10,\"y\":-10,\"width\":400,\"height\":400,\"label\":\"G1\"},\n",
    "\t\t{\"id\":\"g2\",\"type\":\"group\",\"x\":500,\"y\":500,\"width\":100,\"height\":100},\n",
    "\t\t{\"id\":\"t1\",\"type\":\"text\",\"text\":\"A\",\"x\":0,\"y\":0,\"width\":100,\"height\":50},\n",
    "\t\t{\"id\":\"t2\",\"type\":\"text\",\"text\":\"B\",\"x\":0,\"y\":100,\"width\":100,\"height\":50,\"color\":\"2\"},\n",
    "\t\t{\"id\":\"t3\",\"type\":\"text\",\"text\":\"C\",\"x\":10,\"y\":210,\"width\":100,\"height\":50}\n",
    "\t],\n",
    "\t\"edges\":[\n",
    "\t\t{\"id\":\"e2\",\"fromNode\":\"t2\",\"fromSide\":\"bottom\",\"toNode\":\"t3\",\"toSide\":\"top\"},\n",
    "\t\t{\"id\":\"e1\",\"fromNode\":\"t1\",\"fromSide\":\"bottom\",\"toNode\":\"t2\",\"toSide\":\"top\"},\n",
    "\t\t{\"id\":\"e3\",\"fromNode\":\"t3\",\"fromSide\":\"right\",\"toNode\":\"t1\",\"toSide\":\"right\",\"fromEnd\":\"arrow\",\"toEnd\":\"none\",\"color\":\"5\",\"label\":\"all four\"}\n",
    "\t]\n",
    "}",
);

const SCRAMBLED_OUT: &str = concat!(
    "{\n",
    "\t\"pluginTop\":{\"k\":1},\n",
    "\t\"edges\":[\n",
    "\t\t{\"id\":\"e1\",\"pluginEdge\":true,\"fromNode\":\"t1\",\"fromSide\":\"right\",\"toNode\":\"f1\",\"toSide\":\"left\",\"color\":\"2\",\"label\":\"leads to\"},\n",
    "\t\t{\"id\":\"e2\",\"fromNode\":\"l1\",\"fromSide\":\"top\",\"toNode\":\"f1\",\"toSide\":\"bottom\",\"fromEnd\":\"arrow\",\"toEnd\":\"none\"},\n",
    "\t\t{\"id\":\"e3\",\"fromNode\":\"f1\",\"fromSide\":\"bottom\",\"toNode\":\"t1\",\"toSide\":\"top\",\"color\":\"#00ff00\"},\n",
    "\t\t{\"id\":\"7ef5a6ac5cffca99\",\"fromNode\":\"t1\",\"fromSide\":\"top\",\"toNode\":\"f1\",\"toSide\":\"left\"}\n",
    "\t],\n",
    "\t\"nodes\":[\n",
    "\t\t{\"backgroundStyle\":\"cover\",\"type\":\"group\",\"id\":\"g1\",\"x\":-20,\"y\":-20,\"width\":900,\"height\":800,\"color\":\"4\",\"label\":\"Area\",\"background\":\"pic.png\"},\n",
    "\t\t{\"id\":\"g2\",\"type\":\"group\",\"x\":1000,\"y\":1000,\"width\":200,\"height\":100},\n",
    "\t\t{\n",
    "\t\t\t\"text\":\"Hello\",\n",
    "\t\t\t\"type\":\"text\",\n",
    "\t\t\t\"id\":\"t1\",\n",
    "\t\t\t\"pluginNode\":{\"k\":2},\n",
    "\t\t\t\"x\":0,\n",
    "\t\t\t\"y\":0,\n",
    "\t\t\t\"width\":250,\n",
    "\t\t\t\"height\":60,\n",
    "\t\t\t\"color\":\"1\"\n",
    "\t\t},\n",
    "\t\t{\"subpath\":\"#Goals\",\"file\":\"Plan.md\",\"type\":\"file\",\"id\":\"f1\",\"x\":300,\"y\":0,\"width\":400,\"height\":400,\"color\":\"#ff0000\"},\n",
    "\t\t{\"url\":\"https://example.com\",\"type\":\"link\",\"id\":\"l1\",\"x\":0,\"y\":200,\"width\":300,\"height\":200}\n",
    "\t]\n",
    "}",
);

const NOEDGES_OUT: &str = concat!(
    "{\n",
    "\t\"nodes\":[\n",
    "\t\t{\"id\":\"only\",\"type\":\"text\",\"text\":\"Alone\",\"x\":40,\"y\":30,\"width\":250,\"height\":60}\n",
    "\t],\n",
    "\t\"edges\":[\n",
    "\t\t{\"id\":\"e37fb57204c4107d\",\"fromNode\":\"only\",\"fromSide\":\"top\",\"toNode\":\"f772428526c489f6\",\"toSide\":\"bottom\"}\n",
    "\t]\n",
    "}",
);

// ---- helpers -----------------------------------------------------------------

fn card(id: &str, x: f64, y: f64, w: f64, h: f64) -> Node {
    let mut n = Node::new(id, NodeType::Text, x, y, w, h);
    n.text = Some(id.to_string());
    n
}

fn group(id: &str, x: f64, y: f64, w: f64, h: f64) -> Node {
    Node::new(id, NodeType::Group, x, y, w, h)
}

fn canvas(nodes: Vec<Node>, edges: Vec<Edge>) -> Canvas {
    let mut c = Canvas::default();
    c.nodes = nodes;
    c.edges = edges;
    c
}

fn sided(id: &str, from: &str, from_side: Side, to: &str, to_side: Side) -> Edge {
    let mut e = Edge::new(id, from, to);
    e.from_side = Some(from_side);
    e.to_side = Some(to_side);
    e
}

fn ids(canvas: &Canvas) -> Vec<&str> {
    canvas.nodes.iter().map(|n| n.id.as_str()).collect()
}

fn rect_of(scene: &Scene, id: &str) -> Rect {
    Rect::of(scene.node(id).expect("the node exists"))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn close_point(a: Point, b: Point) -> bool {
    close(a.x, b.x) && close(a.y, b.y)
}

/// A pair of cards side by side with a straight edge between them, the
/// smallest canvas most tests want.
fn two_cards() -> Scene {
    Scene::new(canvas(
        vec![
            card("a", 0.0, 0.0, 100.0, 100.0),
            card("b", 300.0, 0.0, 100.0, 100.0),
        ],
        vec![sided("ab", "a", Side::Right, "b", Side::Left)],
    ))
}

// ---- Rect ----------------------------------------------------------------------

#[test]
fn between_takes_the_corners_either_way_round() {
    let r = Rect::between(Point::new(10.0, 50.0), Point::new(-20.0, 5.0));
    assert_eq!(r, Rect::new(-20.0, 5.0, 30.0, 45.0));
    assert_eq!(
        Rect::between(Point::new(-20.0, 5.0), Point::new(10.0, 50.0)),
        r
    );
    assert_eq!(
        Rect::between(Point::new(1.0, 1.0), Point::new(1.0, 1.0)),
        Rect::new(1.0, 1.0, 0.0, 0.0)
    );
}

#[test]
fn from_center_puts_the_centre_where_asked() {
    let r = Rect::from_center(Point::new(50.0, -10.0), 20.0, 40.0);
    assert_eq!(r, Rect::new(40.0, -30.0, 20.0, 40.0));
    assert_eq!(r.center(), Point::new(50.0, -10.0));
}

#[test]
fn union_covers_both_and_intersection_is_the_overlap() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    let b = Rect::new(50.0, -50.0, 100.0, 100.0);
    assert_eq!(a.union(&b), Rect::new(0.0, -50.0, 150.0, 150.0));
    assert_eq!(b.union(&a), a.union(&b));
    assert_eq!(a.intersection(&b), Some(Rect::new(50.0, 0.0, 50.0, 50.0)));
    assert_eq!(b.intersection(&a), a.intersection(&b));
    // Touching along an edge is no overlap, nor is being apart.
    assert_eq!(a.intersection(&Rect::new(100.0, 0.0, 10.0, 10.0)), None);
    assert_eq!(a.intersection(&Rect::new(500.0, 500.0, 10.0, 10.0)), None);
    // One inside the other: the inner one.
    let inner = Rect::new(10.0, 10.0, 20.0, 20.0);
    assert_eq!(a.intersection(&inner), Some(inner));
}

#[test]
fn encloses_needs_the_whole_rectangle_inside_and_intersects_an_overlap() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert!(a.encloses(&Rect::new(10.0, 10.0, 20.0, 20.0)));
    assert!(a.encloses(&a), "a rectangle encloses itself");
    assert!(!a.encloses(&Rect::new(90.0, 10.0, 20.0, 20.0)));
    assert!(a.intersects(&Rect::new(90.0, 10.0, 20.0, 20.0)));
    assert!(
        !a.intersects(&Rect::new(100.0, 0.0, 20.0, 20.0)),
        "touching is not overlapping"
    );
    assert!(!a.intersects(&Rect::new(-50.0, -50.0, 20.0, 20.0)));
    assert!(a.contains(Point::new(100.0, 100.0)), "the border counts");
    assert!(!a.contains(Point::new(100.1, 50.0)));
    assert_eq!(a.translate(5.0, -5.0), Rect::new(5.0, -5.0, 100.0, 100.0));
    assert_eq!(a.inflate(10.0), Rect::new(-10.0, -10.0, 120.0, 120.0));
    assert_eq!(a.right(), 100.0);
    assert_eq!(a.bottom(), 100.0);
}

#[test]
fn bounds_spans_the_nodes_and_is_none_for_none() {
    let nodes = [
        card("a", 0.0, 0.0, 100.0, 50.0),
        card("b", 400.0, -100.0, 100.0, 50.0),
    ];
    assert_eq!(bounds(&nodes), Some(Rect::new(0.0, -100.0, 500.0, 150.0)));
    assert_eq!(bounds(&[]), None);
}

// ---- Viewport --------------------------------------------------------------------

#[test]
fn screen_and_canvas_coordinates_invert_each_other() {
    let size = (800.0, 600.0);
    for zoom in [-2.5, -1.0, 0.0, 0.5] {
        let vp = Viewport {
            x: 100.0,
            y: -50.0,
            zoom,
        };
        let p = Point::new(123.0, 456.0);
        assert!(close_point(vp.to_canvas(vp.to_screen(p, size), size), p));
        let s = Point::new(10.0, 590.0);
        assert!(close_point(vp.to_screen(vp.to_canvas(s, size), size), s));
    }
}

#[test]
fn the_viewport_position_is_the_canvas_point_at_the_centre_of_the_view() {
    let vp = Viewport {
        x: 100.0,
        y: -50.0,
        zoom: 1.0,
    };
    let size = (800.0, 600.0);
    assert_eq!(vp.scale(), 2.0);
    assert_eq!(
        vp.to_screen(Point::new(100.0, -50.0), size),
        Point::new(400.0, 300.0)
    );
    // One canvas unit is `scale` pixels.
    assert_eq!(
        vp.to_screen(Point::new(101.0, -50.0), size),
        Point::new(402.0, 300.0)
    );
    assert_eq!(
        vp.rect_to_screen(Rect::new(100.0, -50.0, 10.0, 20.0), size),
        Rect::new(400.0, 300.0, 20.0, 40.0)
    );
}

#[test]
fn panning_moves_the_content_with_the_pointer() {
    let size = (800.0, 600.0);
    let mut vp = Viewport {
        x: 0.0,
        y: 0.0,
        zoom: -1.0,
    };
    let under = vp.to_canvas(Point::new(100.0, 100.0), size);
    vp.pan(10.0, -30.0);
    assert!(close_point(
        vp.to_screen(under, size),
        Point::new(110.0, 70.0)
    ));
}

#[test]
fn zoom_at_keeps_the_point_under_the_pointer_and_clamps() {
    let size = (800.0, 600.0);
    let at = Point::new(100.0, 500.0);
    let mut vp = Viewport::default();
    let before = vp.to_canvas(at, size);
    vp.zoom_at(0.5, at, size);
    assert!(close(vp.zoom, 0.5f64.clamp(ZOOM_MIN, ZOOM_MAX)));
    assert!(close_point(vp.to_canvas(at, size), before));
    vp.zoom_at(1000.0, at, size);
    assert_eq!(vp.zoom, ZOOM_MAX);
    assert!(close_point(vp.to_canvas(at, size), before));
    vp.zoom_at(-1000.0, at, size);
    assert_eq!(vp.zoom, ZOOM_MIN);
    assert!(close_point(vp.to_canvas(at, size), before));
}

#[test]
fn fit_frames_the_rectangle_with_padding_and_clamps() {
    let size = (800.0, 600.0);
    let rect = Rect::new(0.0, 0.0, 1400.0, 500.0);
    let vp = Viewport::fit(rect, size, 50.0);
    // Width is the tighter side: 700 px for 1400 units.
    let raw = 0.5f64.log2();
    assert!(close(vp.zoom, raw.clamp(ZOOM_MIN, ZOOM_MAX)));
    assert_eq!(Point::new(vp.x, vp.y), rect.center());
    if close(vp.zoom, raw) {
        let on_screen = vp.rect_to_screen(rect, size);
        assert!(close(on_screen.x, 50.0) && close(on_screen.width, 700.0));
        assert!(close(on_screen.center().y, 300.0));
    }
    // A tiny rectangle would zoom in without limit; the range stops it.
    let tiny = Viewport::fit(Rect::new(0.0, 0.0, 1.0, 1.0), size, 0.0);
    assert_eq!(tiny.zoom, ZOOM_MAX);
    // A huge one zooms out no further than the range either.
    let huge = Viewport::fit(Rect::new(0.0, 0.0, 1e9, 1e9), size, 0.0);
    assert_eq!(huge.zoom, ZOOM_MIN);
}

#[test]
fn fit_nodes_frames_their_bounds_and_is_none_for_none() {
    let size = (800.0, 600.0);
    let nodes = [
        card("a", 0.0, 0.0, 100.0, 100.0),
        card("b", 400.0, 0.0, 100.0, 100.0),
    ];
    let vp = Viewport::fit_nodes(&nodes, size, 40.0).expect("two nodes frame");
    assert_eq!(
        vp,
        Viewport::fit(Rect::new(0.0, 0.0, 500.0, 100.0), size, 40.0)
    );
    assert_eq!(Viewport::fit_nodes(&[], size, 40.0), None);
}

#[test]
fn open_fit_waits_for_a_size_with_area() {
    let mut fit = OpenFit::default();
    let none = Viewport::default();
    // A frame laid out with no height, or none at all, is not framed:
    // fitting it would frame the content into one pixel (zoom -4).
    assert!(!fit.needs_fit((0.0, 0.0), none));
    assert!(!fit.needs_fit((706.0, 0.0), none));
    assert!(!fit.needs_fit((0.0, 770.0), none));
    assert!(!fit.needs_fit((f64::NAN, 770.0), none));
    assert_eq!(fit, OpenFit::Pending);
    assert!(fit.needs_fit((706.0, 770.0), none));
}

#[test]
fn open_fit_follows_the_size_until_the_view_is_moved() {
    let rect = Rect::new(-760.0, -300.0, 2100.0, 760.0);
    let mut fit = OpenFit::default();
    let frame = |fit: &mut OpenFit, size: (f64, f64), vp: Viewport| {
        if fit.needs_fit(size, vp) {
            let vp = Viewport::fit(rect, size, 40.0);
            fit.fitted(size, vp);
            vp
        } else {
            vp
        }
    };
    // A provisional first frame, then the pane's real size: the second
    // fit replaces the first rather than keeping its zoom.
    let first = frame(&mut fit, (300.0, 200.0), Viewport::default());
    let real = frame(&mut fit, (706.0, 770.0), first);
    assert_eq!(real, Viewport::fit(rect, (706.0, 770.0), 40.0));
    assert!(real.zoom > first.zoom);
    // The same size again frames nothing new.
    assert!(!fit.needs_fit((706.0, 770.0), real));
    // A wheel zoom moves the view: from then on a resize keeps it.
    let mut moved = real;
    moved.zoom_step(-0.5, (706.0, 770.0));
    assert_eq!(frame(&mut fit, (900.0, 770.0), moved), moved);
    assert_eq!(fit, OpenFit::Settled);
}

#[test]
fn open_fit_settled_stays_settled() {
    let mut fit = OpenFit::default();
    fit.fitted((706.0, 770.0), Viewport::default());
    // A press on the canvas, or the leaf's recorded view, settles it.
    fit.settle();
    assert!(!fit.needs_fit((900.0, 770.0), Viewport::default()));
    assert_eq!(fit, OpenFit::Settled);
}

#[test]
fn visible_is_the_canvas_rectangle_the_view_shows() {
    let size = (800.0, 600.0);
    assert_eq!(
        Viewport::default().visible(size),
        Rect::new(-400.0, -300.0, 800.0, 600.0)
    );
    let vp = Viewport {
        x: 100.0,
        y: 100.0,
        zoom: 1.0,
    };
    let (w, h) = (size.0 / vp.scale(), size.1 / vp.scale());
    assert_eq!(
        vp.visible(size),
        Rect::new(100.0 - w / 2.0, 100.0 - h / 2.0, w, h)
    );
}

#[test]
fn zoom_step_zooms_around_the_centre_and_reset_goes_home() {
    let size = (800.0, 600.0);
    let mut vp = Viewport {
        x: 100.0,
        y: 50.0,
        zoom: 0.0,
    };
    vp.zoom_step(0.5, size);
    assert!(close(vp.zoom, 0.5f64.clamp(ZOOM_MIN, ZOOM_MAX)));
    assert!(
        close(vp.x, 100.0) && close(vp.y, 50.0),
        "the centre stays put"
    );
    vp.zoom_step(-100.0, size);
    assert_eq!(vp.zoom, ZOOM_MIN);
    vp.reset();
    assert_eq!(vp, Viewport::default());
}

// ---- Color ---------------------------------------------------------------------

#[test]
fn colors_parse_presets_hex_and_reject_garbage() {
    for n in 1..=6u8 {
        assert_eq!(Color::parse(Some(&n.to_string())), Color::Preset(n));
    }
    assert_eq!(Color::parse(Some("#ff0000")), Color::Hex(0xff0000));
    assert_eq!(
        Color::parse(Some("#FF00aB")),
        Color::Hex(0xff00ab),
        "case does not matter"
    );
    assert_eq!(Color::parse(Some("#0f0")), Color::Hex(0x00ff00));
    assert_eq!(Color::parse(Some("#aBc")), Color::Hex(0xaabbcc));
    for bad in [
        "0", "7", "9", "", " 1", "red", "#abcd", "#ggg", "#+12", "#gggggg", "#+12345", "#ff00000",
        "ff0000",
    ] {
        assert_eq!(Color::parse(Some(bad)), Color::Default, "{bad:?}");
    }
    assert_eq!(Color::parse(None), Color::Default);
}

#[test]
fn colors_write_what_the_file_carries_and_round_trip() {
    assert_eq!(Color::Default.to_file(), None);
    assert_eq!(Color::Preset(3).to_file().as_deref(), Some("3"));
    assert_eq!(Color::Hex(0x00ff00).to_file().as_deref(), Some("#00ff00"));
    assert_eq!(
        Color::Hex(0xab).to_file().as_deref(),
        Some("#0000ab"),
        "six digits, zero padded"
    );
    for c in [Color::Default, Color::Preset(6), Color::Hex(0x123abc)] {
        assert_eq!(Color::parse(c.to_file().as_deref()), c);
    }
}

// ---- anchors and sides -----------------------------------------------------------

#[test]
fn anchors_are_the_middles_of_the_sides() {
    let r = Rect::new(10.0, 20.0, 100.0, 40.0);
    assert_eq!(anchor(&r, Side::Top), Point::new(60.0, 20.0));
    assert_eq!(anchor(&r, Side::Right), Point::new(110.0, 40.0));
    assert_eq!(anchor(&r, Side::Bottom), Point::new(60.0, 60.0));
    assert_eq!(anchor(&r, Side::Left), Point::new(10.0, 40.0));
    for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
        let n = side_normal(side);
        assert!(close(n.x * n.x + n.y * n.y, 1.0));
        // Stepping along the normal from the anchor leaves the rectangle.
        let a = anchor(&r, side);
        assert!(!r.contains(Point::new(a.x + n.x, a.y + n.y)));
    }
}

#[test]
fn facing_side_is_the_side_the_target_lies_beyond() {
    let square = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert_eq!(facing_side(&square, Point::new(300.0, 50.0)), Side::Right);
    assert_eq!(facing_side(&square, Point::new(-300.0, 50.0)), Side::Left);
    assert_eq!(facing_side(&square, Point::new(50.0, 300.0)), Side::Bottom);
    assert_eq!(facing_side(&square, Point::new(50.0, -300.0)), Side::Top);
    // A point in a quadrant still picks by which side's cone it is in.
    assert_eq!(facing_side(&square, Point::new(300.0, 120.0)), Side::Right);
    assert_eq!(facing_side(&square, Point::new(-10.0, -300.0)), Side::Top);
    // A wide card is reached from above or below for the same diagonal
    // point that a tall card is reached from the side.
    let wide = Rect::new(0.0, 0.0, 400.0, 100.0);
    let tall = Rect::new(0.0, 0.0, 100.0, 400.0);
    assert_eq!(facing_side(&wide, Point::new(300.0, 300.0)), Side::Bottom);
    assert_eq!(facing_side(&tall, Point::new(300.0, 300.0)), Side::Right);
    // Inside the rectangle is still an answer.
    assert_eq!(facing_side(&square, Point::new(60.0, 50.0)), Side::Right);
}

// ---- edge geometry ---------------------------------------------------------------

#[test]
fn a_straight_edge_runs_between_the_anchors() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    let b = Rect::new(300.0, 0.0, 100.0, 100.0);
    let path = edge_path(&a, Side::Right, &b, Side::Left);
    // The curve starts and ends `EDGE_INSET` out from the cards' edges; the
    // stubs (or arrows) cover the rest.
    assert_eq!(path.from, Point::new(100.0 + EDGE_INSET, 50.0));
    assert_eq!(path.to, Point::new(300.0 - EDGE_INSET, 50.0));
    assert_eq!(
        edge_stub(anchor(&a, Side::Right), Side::Right),
        (Point::new(100.0, 50.0), path.from)
    );
    assert!(
        path.c1.x > path.from.x && path.c1.y == 50.0,
        "leaves along the right normal"
    );
    assert!(
        path.c2.x < path.to.x && path.c2.y == 50.0,
        "arrives along the left normal"
    );
    assert_eq!(path.point_at(0.0), path.from);
    assert_eq!(path.point_at(1.0), path.to);
    assert!(close_point(path.midpoint(), Point::new(200.0, 50.0)));
    assert!(close_point(path.midpoint(), path.point_at(0.5)));
    let pts = path.flatten(4);
    assert_eq!(pts.len(), 5);
    assert_eq!((pts[0], pts[4]), (path.from, path.to));
    assert!(
        pts.windows(2).all(|w| w[0].x <= w[1].x),
        "monotone along a straight edge"
    );
    assert!(close(path.length(), 200.0 - 2.0 * EDGE_INSET));
    assert!(close(path.distance_to(Point::new(200.0, 150.0)), 100.0));
    assert!(
        close(
            path.distance_to(Point::new(400.0, 50.0)),
            100.0 + EDGE_INSET
        ),
        "beyond the end, the end is nearest"
    );
    assert!(path.distance_to(path.midpoint()) < 1e-9);
    assert_eq!(
        path.flatten(0).len(),
        2,
        "no segments still gives both ends"
    );
}

#[test]
fn tangents_follow_the_side_normals_at_the_ends() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    let below_right = Rect::new(300.0, 300.0, 100.0, 100.0);
    let path = edge_path(&a, Side::Right, &below_right, Side::Left);
    // Leaving a right side heads right; arriving at a left side heads right too.
    assert!(close_point(path.tangent_at(0.0), Point::new(1.0, 0.0)));
    assert!(close_point(path.tangent_at(1.0), Point::new(1.0, 0.0)));
    let down = edge_path(&a, Side::Bottom, &below_right, Side::Top);
    assert!(close_point(down.tangent_at(0.0), Point::new(0.0, 1.0)));
    assert!(close_point(down.tangent_at(1.0), Point::new(0.0, 1.0)));
    // In between it is a unit vector pointing roughly from a towards b.
    let mid = path.tangent_at(0.5);
    assert!(close(mid.x * mid.x + mid.y * mid.y, 1.0));
    assert!(mid.x > 0.0 && mid.y > 0.0);
    // A free end: the arrow head's base sits behind the tip along the tangent.
    let head = arrow_head(path.to, path.tangent_at(1.0), ARROW);
    assert!(head[1].x < path.to.x && head[2].x < path.to.x);
}

#[test]
fn a_degenerate_curve_still_has_a_tangent() {
    let flat = EdgePath {
        from: Point::new(0.0, 0.0),
        c1: Point::new(0.0, 0.0),
        c2: Point::new(10.0, 5.0),
        to: Point::new(10.0, 5.0),
    };
    // Control points on the anchors: zero derivative at both ends, so the chord.
    let chord = Point::new(10.0 / 125f64.sqrt(), 5.0 / 125f64.sqrt());
    assert!(close_point(flat.tangent_at(0.0), chord));
    assert!(close_point(flat.tangent_at(1.0), chord));
    let dot = EdgePath {
        from: Point::new(3.0, 3.0),
        c1: Point::new(3.0, 3.0),
        c2: Point::new(3.0, 3.0),
        to: Point::new(3.0, 3.0),
    };
    assert_eq!(dot.tangent_at(0.5), Point::new(1.0, 0.0));
    assert_eq!(dot.length(), 0.0);
    assert_eq!(dot.bounds(), Rect::new(3.0, 3.0, 0.0, 0.0));
}

#[test]
fn edge_bounds_contain_every_point_of_the_curve() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    let b = Rect::new(-300.0, 400.0, 100.0, 100.0);
    for (fs, ts) in [
        (Side::Right, Side::Left),
        (Side::Bottom, Side::Top),
        (Side::Top, Side::Bottom),
        (Side::Left, Side::Right),
    ] {
        let path = edge_path(&a, fs, &b, ts);
        let bounds = path.bounds();
        for p in path.flatten(64) {
            assert!(
                bounds.inflate(1e-9).contains(p),
                "{fs:?}->{ts:?} {p:?} outside {bounds:?}"
            );
        }
        assert!(bounds.contains(path.from) && bounds.contains(path.to));
        assert!(
            path.length() >= path.from.distance(path.to) - 1e-9,
            "never shorter than the chord"
        );
    }
}

#[test]
fn edge_path_points_is_the_curve_behind_edge_path() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    let b = Rect::new(300.0, 0.0, 100.0, 100.0);
    assert_eq!(
        edge_path(&a, Side::Right, &b, Side::Left),
        edge_path_points(
            anchor(&a, Side::Right),
            Side::Right,
            anchor(&b, Side::Left),
            Side::Left
        )
    );
    // Two anchors on top of each other still get a drawable curve.
    let p = Point::new(5.0, 5.0);
    let tiny = edge_path_points(p, Side::Right, p, Side::Left);
    assert!(
        tiny.c1.x > p.x && tiny.c2.x < p.x,
        "the minimum reach keeps the loop open"
    );
}

#[test]
fn arrow_heads_point_along_the_direction() {
    let head = arrow_head(Point::new(100.0, 0.0), Point::new(1.0, 0.0), ARROW);
    assert_eq!(head[0], Point::new(100.0, 0.0), "the tip comes first");
    let base = 100.0 - ARROW;
    assert!(close_point(head[1], Point::new(base, ARROW_WIDTH / 2.0)));
    assert!(close_point(head[2], Point::new(base, -ARROW_WIDTH / 2.0)));
    let down = arrow_head(Point::new(0.0, 0.0), Point::new(0.0, 1.0), ARROW);
    assert!(close_point(down[1], Point::new(-ARROW_WIDTH / 2.0, -ARROW)));
    assert!(close_point(down[2], Point::new(ARROW_WIDTH / 2.0, -ARROW)));
    // The head at `from` points against the start tangent: its base lies
    // further along the curve than the tip.
    let path = edge_path(
        &Rect::new(0.0, 0.0, 100.0, 100.0),
        Side::Right,
        &Rect::new(300.0, 0.0, 100.0, 100.0),
        Side::Left,
    );
    let t = path.tangent_at(0.0);
    let back = arrow_head(path.from, Point::new(-t.x, -t.y), ARROW);
    assert!(back[1].x > path.from.x && back[2].x > path.from.x);
}

#[test]
fn edge_ends_apply_obsidians_defaults() {
    let mut e = Edge::new("e", "a", "b");
    assert_eq!(edge_ends(&e), (false, true), "an arrow at the end only");
    e.from_end = Some(EndStyle::Arrow);
    assert_eq!(edge_ends(&e), (true, true));
    e.to_end = Some(EndStyle::None);
    assert_eq!(edge_ends(&e), (true, false));
    e.from_end = Some(EndStyle::None);
    e.to_end = Some(EndStyle::Arrow);
    assert_eq!(
        edge_ends(&e),
        (false, true),
        "the defaults written out say the same"
    );
}

// ---- hit testing -----------------------------------------------------------------

#[test]
fn hit_node_prefers_the_later_card_and_cards_over_groups() {
    let c = canvas(
        vec![
            group("g", 0.0, 0.0, 500.0, 500.0),
            card("a", 100.0, 100.0, 100.0, 100.0),
            card("b", 150.0, 150.0, 100.0, 100.0),
            group("over", 0.0, 0.0, 500.0, 500.0),
        ],
        vec![],
    );
    assert_eq!(
        hit_node(&c, Point::new(175.0, 175.0)),
        Some(2),
        "later card wins the overlap"
    );
    assert_eq!(
        hit_node(&c, Point::new(110.0, 110.0)),
        Some(1),
        "a group above a card still loses"
    );
    assert_eq!(
        hit_node(&c, Point::new(400.0, 400.0)),
        Some(3),
        "the later group's body"
    );
    assert_eq!(hit_node(&c, Point::new(600.0, 600.0)), None);
    assert_eq!(hit_node(&Canvas::default(), Point::new(0.0, 0.0)), None);
}

#[test]
fn hit_edge_takes_the_nearest_within_tolerance() {
    let c = canvas(
        vec![
            card("a", 0.0, 0.0, 100.0, 100.0),
            card("b", 300.0, 0.0, 100.0, 100.0),
            card("c", 0.0, 100.0, 100.0, 100.0),
            card("d", 300.0, 100.0, 100.0, 100.0),
        ],
        vec![
            sided("ab", "a", Side::Right, "b", Side::Left), // y = 50
            sided("cd", "c", Side::Right, "d", Side::Left), // y = 150
            Edge::new("dangling", "a", "gone"),
        ],
    );
    assert_eq!(hit_edge(&c, Point::new(200.0, 55.0), 8.0), Some(0));
    assert_eq!(
        hit_edge(&c, Point::new(200.0, 70.0), 8.0),
        None,
        "20 away misses"
    );
    assert_eq!(hit_edge(&c, Point::new(200.0, 70.0), 25.0), Some(0));
    assert_eq!(
        hit_edge(&c, Point::new(200.0, 90.0), 100.0),
        Some(0),
        "nearer to ab"
    );
    assert_eq!(
        hit_edge(&c, Point::new(200.0, 110.0), 100.0),
        Some(1),
        "nearer to cd"
    );
    assert_eq!(
        hit_edge(&c, Point::new(50.0, 50.0), 0.0),
        None,
        "inside a card is not on the line"
    );
}

#[test]
fn resolved_edge_path_fills_in_facing_sides_and_skips_a_missing_node() {
    let c = canvas(
        vec![
            card("a", 0.0, 0.0, 100.0, 100.0),
            card("b", 300.0, 0.0, 100.0, 100.0),
        ],
        vec![],
    );
    let plain = Edge::new("e", "a", "b");
    let path = resolved_edge_path(&c, &plain).expect("both nodes exist");
    assert_eq!(path.from, Point::new(100.0 + EDGE_INSET, 50.0));
    assert_eq!(path.to, Point::new(300.0 - EDGE_INSET, 50.0));
    let mut explicit = Edge::new("f", "a", "b");
    explicit.from_side = Some(Side::Top);
    explicit.to_side = Some(Side::Bottom);
    let path = resolved_edge_path(&c, &explicit).expect("both nodes exist");
    assert_eq!(path.from, Point::new(50.0, -EDGE_INSET));
    assert_eq!(path.to, Point::new(350.0, 100.0 + EDGE_INSET));
    assert!(resolved_edge_path(&c, &Edge::new("g", "a", "zzz")).is_none());
    assert!(resolved_edge_path(&c, &Edge::new("h", "zzz", "b")).is_none());
}

#[test]
fn a_marquee_and_the_view_take_the_nodes_they_touch() {
    let c = canvas(
        vec![
            card("a", 0.0, 0.0, 100.0, 100.0),
            card("b", 200.0, 0.0, 100.0, 100.0),
            card("c", 1000.0, 1000.0, 100.0, 100.0),
        ],
        vec![],
    );
    let marquee = Rect::new(50.0, 50.0, 200.0, 20.0);
    assert_eq!(
        nodes_in(&c, &marquee),
        vec![0, 1],
        "half covered still counts"
    );
    assert_eq!(visible_nodes(&c, &marquee), vec![0, 1]);
    assert_eq!(
        nodes_in(&c, &Rect::new(100.0, 0.0, 100.0, 100.0)),
        Vec::<usize>::new(),
        "touching edges is not inside"
    );
    assert_eq!(
        visible_nodes(&c, &Rect::new(-1e6, -1e6, 2e6, 2e6)),
        vec![0, 1, 2]
    );
}

#[test]
fn group_members_are_the_nodes_wholly_inside() {
    let c = canvas(
        vec![
            group("g", 0.0, 0.0, 500.0, 500.0),
            card("inside", 10.0, 10.0, 100.0, 100.0),
            card("straddling", 450.0, 10.0, 100.0, 100.0),
            group("nested", 200.0, 200.0, 100.0, 100.0),
            card("outside", 900.0, 900.0, 10.0, 10.0),
            card("flush", 400.0, 400.0, 100.0, 100.0),
        ],
        vec![],
    );
    assert_eq!(
        group_members(&c, 0),
        vec![1, 3, 5],
        "the group itself is not a member"
    );
    assert_eq!(group_members(&c, 3), Vec::<usize>::new());
    assert_eq!(group_members(&c, 99), Vec::<usize>::new());
}

// ---- resize handles ----------------------------------------------------------------

#[test]
fn handle_positions_sit_on_the_rectangle() {
    let r = Rect::new(0.0, 0.0, 200.0, 100.0);
    assert_eq!(Handle::Top.position(&r), Point::new(100.0, 0.0));
    assert_eq!(Handle::Right.position(&r), Point::new(200.0, 50.0));
    assert_eq!(Handle::Bottom.position(&r), Point::new(100.0, 100.0));
    assert_eq!(Handle::Left.position(&r), Point::new(0.0, 50.0));
    assert_eq!(Handle::TopLeft.position(&r), Point::new(0.0, 0.0));
    assert_eq!(Handle::TopRight.position(&r), Point::new(200.0, 0.0));
    assert_eq!(Handle::BottomLeft.position(&r), Point::new(0.0, 100.0));
    assert_eq!(Handle::BottomRight.position(&r), Point::new(200.0, 100.0));
    assert_eq!(Handle::ALL.len(), 8);
}

#[test]
fn each_handle_moves_only_its_sides() {
    let r = Rect::new(100.0, 100.0, 400.0, 300.0);
    let (dx, dy) = (10.0, 20.0);
    let cases = [
        (Handle::Top, Rect::new(100.0, 120.0, 400.0, 280.0)),
        (Handle::Right, Rect::new(100.0, 100.0, 410.0, 300.0)),
        (Handle::Bottom, Rect::new(100.0, 100.0, 400.0, 320.0)),
        (Handle::Left, Rect::new(110.0, 100.0, 390.0, 300.0)),
        (Handle::TopLeft, Rect::new(110.0, 120.0, 390.0, 280.0)),
        (Handle::TopRight, Rect::new(100.0, 120.0, 410.0, 280.0)),
        (Handle::BottomLeft, Rect::new(110.0, 100.0, 390.0, 320.0)),
        (Handle::BottomRight, Rect::new(100.0, 100.0, 410.0, 320.0)),
    ];
    for (handle, expected) in cases {
        assert_eq!(handle.resize(&r, dx, dy, MIN_NODE), expected, "{handle:?}");
        // The side opposite a moved one never moves.
        let out = handle.resize(&r, dx, dy, MIN_NODE);
        match handle {
            Handle::Left | Handle::TopLeft | Handle::BottomLeft => {
                assert_eq!(out.right(), r.right())
            }
            Handle::Right | Handle::TopRight | Handle::BottomRight => assert_eq!(out.x, r.x),
            _ => {}
        }
    }
}

#[test]
fn resizing_past_the_opposite_side_stops_at_the_minimum() {
    let r = Rect::new(100.0, 100.0, 400.0, 300.0);
    let (mw, mh) = MIN_NODE;
    let left = Handle::Left.resize(&r, 1000.0, 0.0, MIN_NODE);
    assert_eq!(
        left,
        Rect::new(r.right() - mw, 100.0, mw, 300.0),
        "the right side stays put"
    );
    let top = Handle::Top.resize(&r, 0.0, 1000.0, MIN_NODE);
    assert_eq!(top, Rect::new(100.0, r.bottom() - mh, 400.0, mh));
    let right = Handle::Right.resize(&r, -1000.0, 0.0, MIN_NODE);
    assert_eq!(right, Rect::new(100.0, 100.0, mw, 300.0));
    let bottom = Handle::Bottom.resize(&r, 0.0, -1000.0, MIN_NODE);
    assert_eq!(bottom, Rect::new(100.0, 100.0, 400.0, mh));
    let corner = Handle::TopLeft.resize(&r, 1000.0, 1000.0, MIN_NODE);
    assert_eq!(corner, Rect::new(r.right() - mw, r.bottom() - mh, mw, mh));
    let other = Handle::BottomRight.resize(&r, -1000.0, -1000.0, MIN_NODE);
    assert_eq!(other, Rect::new(100.0, 100.0, mw, mh));
    // Exactly at the minimum is allowed.
    let exact = Handle::Right.resize(&r, mw - 400.0, 0.0, MIN_NODE);
    assert_eq!(exact.width, mw);
}

#[test]
fn hit_handle_finds_the_handle_within_its_size_and_nothing_elsewhere() {
    let r = Rect::new(0.0, 0.0, 200.0, 100.0);
    let half = HANDLE / 2.0;
    assert_eq!(
        hit_handle(&r, Point::new(200.0 + half, 50.0), HANDLE),
        Some(Handle::Right)
    );
    assert_eq!(
        hit_handle(&r, Point::new(200.0 + half + 0.1, 50.0), HANDLE),
        None
    );
    assert_eq!(
        hit_handle(&r, Point::new(0.0, 0.0), HANDLE),
        Some(Handle::TopLeft)
    );
    assert_eq!(
        hit_handle(&r, Point::new(100.0, 0.0), HANDLE),
        Some(Handle::Top)
    );
    assert_eq!(
        hit_handle(&r, Point::new(200.0, 100.0), HANDLE),
        Some(Handle::BottomRight)
    );
    assert_eq!(
        hit_handle(&r, Point::new(2.0, 97.0), HANDLE),
        Some(Handle::BottomLeft)
    );
    assert_eq!(
        hit_handle(&r, Point::new(100.0, 50.0), HANDLE),
        None,
        "the middle is a drag, not a resize"
    );
}

// ---- snapping and ids ----------------------------------------------------------------

#[test]
fn snap_rounds_to_the_grid() {
    assert_eq!(snap(0.0), 0.0);
    assert_eq!(snap(GRID * 1.4), GRID);
    assert_eq!(snap(GRID * 1.6), 2.0 * GRID);
    assert_eq!(snap(-GRID * 0.6), -GRID);
    assert_eq!(snap(GRID * 7.0), GRID * 7.0);
    assert_eq!(
        snap_point(Point::new(GRID * 2.3, -GRID * 2.7)),
        Point::new(2.0 * GRID, -3.0 * GRID)
    );
}

#[test]
fn new_ids_are_sixteen_lowercase_hex_digits_and_differ() {
    let a = new_id();
    let b = new_id();
    for id in [&a, &b] {
        assert_eq!(id.len(), 16, "{id}");
        assert!(
            id.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "{id}"
        );
    }
    assert_ne!(a, b);
}

// ---- Selection -------------------------------------------------------------------------

#[test]
fn selection_toggles_and_queries() {
    let mut s = Selection::default();
    assert!(s.is_empty());
    s.toggle_node("a");
    s.toggle_edge("e");
    assert!(s.has_node("a") && s.has_edge("e") && !s.is_empty());
    assert!(!s.has_node("e") && !s.has_edge("a"));
    s.toggle_node("a");
    assert!(!s.has_node("a"), "a second toggle removes");
    s.toggle_node("b");
    s.toggle_node("c");
    assert_eq!(s.nodes, ["b", "c"], "order of selection is kept");
    s.clear();
    assert!(s.is_empty());
    assert_eq!(
        Selection::only_node("n"),
        Selection {
            nodes: vec!["n".into()],
            edges: vec![]
        }
    );
    assert_eq!(
        Selection::only_edge("e"),
        Selection {
            nodes: vec![],
            edges: vec!["e".into()]
        }
    );
}

#[test]
fn retain_present_drops_ids_the_canvas_lost() {
    let scene = two_cards();
    let mut s = Selection {
        nodes: vec!["a".into(), "gone".into(), "b".into()],
        edges: vec!["ab".into(), "nope".into()],
    };
    s.retain_present(&scene.canvas);
    assert_eq!(s.nodes, ["a", "b"]);
    assert_eq!(s.edges, ["ab"]);
}

// ---- Scene: history ---------------------------------------------------------------------

#[test]
fn a_drag_is_one_undo_step() {
    let mut scene = two_cards();
    assert!(!scene.can_undo() && !scene.can_redo() && !scene.is_dirty());
    scene.selection = Selection::only_node("a");
    scene.begin();
    for _ in 0..10 {
        scene.move_selection(1.0, 2.0);
    }
    scene.commit();
    assert_eq!(rect_of(&scene, "a"), Rect::new(10.0, 20.0, 100.0, 100.0));
    assert!(scene.can_undo() && !scene.can_redo() && scene.is_dirty());
    assert!(scene.undo());
    assert_eq!(rect_of(&scene, "a"), Rect::new(0.0, 0.0, 100.0, 100.0));
    assert!(!scene.can_undo() && scene.can_redo());
    assert!(!scene.undo(), "nothing left");
    assert!(scene.redo());
    assert_eq!(rect_of(&scene, "a"), Rect::new(10.0, 20.0, 100.0, 100.0));
    assert!(!scene.redo());
}

#[test]
fn a_commit_without_change_records_nothing_and_begin_twice_keeps_the_first_snapshot() {
    let mut scene = two_cards();
    scene.begin();
    scene.commit();
    assert!(!scene.can_undo() && !scene.is_dirty());
    scene.selection = Selection::only_node("a");
    scene.begin();
    scene.move_selection(5.0, 0.0);
    scene.begin();
    scene.move_selection(5.0, 0.0);
    scene.commit();
    assert!(scene.undo());
    assert_eq!(
        rect_of(&scene, "a").x,
        0.0,
        "one step back is the very start"
    );
    // A mutator called with no `begin` still changes the canvas; it is
    // simply not undoable, which is what a view that forgot `begin` gets.
    scene.move_selection(1.0, 0.0);
    scene.commit();
    assert!(!scene.can_undo());
    assert_eq!(rect_of(&scene, "a").x, 1.0);
}

#[test]
fn edit_wraps_a_closure_and_a_new_edit_clears_the_redo_stack() {
    let mut scene = two_cards();
    scene.edit(|c| c.nodes[0].x = 50.0);
    assert!(scene.can_undo() && scene.is_dirty());
    scene.edit(|_| {});
    assert_eq!(
        scene.undo_depth(),
        1,
        "an edit that changes nothing is not a step"
    );
    scene.undo();
    assert!(scene.can_redo());
    scene.edit(|c| c.nodes[1].y = 7.0);
    assert!(!scene.can_redo(), "a new edit forgets what was undone");
    assert_eq!(rect_of(&scene, "a").x, 0.0);
    assert_eq!(rect_of(&scene, "b").y, 7.0);
}

#[test]
fn reload_takes_the_new_file_and_forgets_the_history() {
    let mut scene = two_cards();
    scene.edit(|c| c.nodes[0].x = 50.0);
    scene.undo();
    scene.selection = Selection {
        nodes: vec!["a".into(), "b".into()],
        edges: vec!["ab".into()],
    };
    scene.reload(canvas(vec![card("b", 0.0, 0.0, 10.0, 10.0)], vec![]));
    assert_eq!(ids(&scene.canvas), ["b"]);
    assert_eq!(scene.selection, Selection::only_node("b"));
    assert!(!scene.can_undo() && !scene.can_redo() && !scene.is_dirty());
}

#[test]
fn mark_saved_clears_dirty_and_history_moves_dirty_it_again() {
    let mut scene = two_cards();
    scene.edit(|c| c.nodes[0].x = 50.0);
    scene.mark_saved();
    assert!(!scene.is_dirty());
    scene.undo();
    assert!(
        scene.is_dirty(),
        "the file no longer matches what was saved"
    );
    scene.mark_saved();
    scene.redo();
    assert!(scene.is_dirty());
}

#[test]
fn undo_and_redo_prune_the_selection() {
    let mut scene = Scene::new(Canvas::default());
    scene.begin();
    let id = scene.add_text_card(Point::new(0.0, 0.0), "a");
    scene.commit();
    assert_eq!(scene.selection, Selection::only_node(&id));
    scene.undo();
    assert!(scene.selection.is_empty());
    scene.redo();
    assert!(
        scene.selection.is_empty(),
        "the node is back; the selection was already gone"
    );
}

// ---- Scene: lookups ----------------------------------------------------------------------

#[test]
fn lookups_find_nodes_and_edges_by_id() {
    let mut scene = two_cards();
    assert_eq!(scene.node_index("b"), Some(1));
    assert_eq!(scene.node_index("zzz"), None);
    assert_eq!(scene.node("a").map(|n| n.x), Some(0.0));
    assert!(scene.node("zzz").is_none());
    assert_eq!(scene.edge("ab").map(|e| e.from_node.as_str()), Some("a"));
    assert!(scene.edge("zzz").is_none());
    scene.node_mut("a").expect("a exists").x = 9.0;
    scene.edge_mut("ab").expect("ab exists").label = Some("L".into());
    assert_eq!(scene.node("a").map(|n| n.x), Some(9.0));
    assert_eq!(scene.edge("ab").and_then(|e| e.label.as_deref()), Some("L"));
    assert!(scene.node_mut("zzz").is_none() && scene.edge_mut("zzz").is_none());
}

#[test]
fn selection_bounds_spans_the_selected_nodes() {
    let mut scene = two_cards();
    assert_eq!(scene.selection_bounds(), None);
    scene.selection = Selection::only_node("a");
    assert_eq!(
        scene.selection_bounds(),
        Some(Rect::new(0.0, 0.0, 100.0, 100.0))
    );
    scene.selection.toggle_node("b");
    scene.selection.toggle_node("missing");
    assert_eq!(
        scene.selection_bounds(),
        Some(Rect::new(0.0, 0.0, 400.0, 100.0))
    );
    scene.selection = Selection::only_edge("ab");
    assert_eq!(
        scene.selection_bounds(),
        None,
        "edges have no bounds of their own"
    );
}

#[test]
fn edges_of_lists_both_directions_in_file_order() {
    let mut scene = two_cards();
    scene.canvas.nodes.push(card("c", 0.0, 300.0, 100.0, 100.0));
    scene.canvas.edges.push(Edge::new("ca", "c", "a"));
    scene.canvas.edges.push(Edge::new("bc", "b", "c"));
    let of = |id: &str| {
        scene
            .edges_of(id)
            .into_iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(of("a"), ["ab", "ca"]);
    assert_eq!(of("c"), ["ca", "bc"]);
    assert_eq!(of("zzz"), Vec::<&str>::new());
}

#[test]
fn jump_targets_are_the_labelled_groups_in_order() {
    let mut named = group("named", 0.0, 0.0, 10.0, 10.0);
    named.label = Some("Area".into());
    let mut blank = group("blank", 0.0, 0.0, 10.0, 10.0);
    blank.label = Some(String::new());
    let mut labelled_card = card("card", 0.0, 0.0, 10.0, 10.0);
    labelled_card.label = Some("Not a group".into());
    let mut second = group("second", 0.0, 0.0, 10.0, 10.0);
    second.label = Some("Zone".into());
    let scene = Scene::new(canvas(
        vec![
            named,
            group("plain", 0.0, 0.0, 1.0, 1.0),
            blank,
            labelled_card,
            second,
        ],
        vec![],
    ));
    let targets: Vec<&str> = scene
        .jump_targets()
        .into_iter()
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(targets, ["named", "second"]);
}

// ---- Scene: adding ------------------------------------------------------------------------

#[test]
fn adding_cards_uses_the_default_sizes_and_selects_them() {
    let mut scene = Scene::new(Canvas::default());
    scene.begin();
    let t = scene.add_text_card(Point::new(10.0, 20.0), "hello");
    let text = scene.node(&t).expect("added");
    assert_eq!(text.kind, NodeType::Text);
    assert_eq!(text.text.as_deref(), Some("hello"));
    assert_eq!(
        Rect::of(text),
        Rect::new(10.0, 20.0, DEFAULT_CARD.0, DEFAULT_CARD.1)
    );
    assert_eq!(scene.selection, Selection::only_node(&t));

    let f = scene.add_file_card(Point::new(0.0, 0.0), "Notes/Plan.md", Some("#Goals"));
    let file = scene.node(&f).expect("added");
    assert_eq!(file.kind, NodeType::File);
    assert_eq!(file.file.as_deref(), Some("Notes/Plan.md"));
    assert_eq!(file.subpath.as_deref(), Some("#Goals"));
    assert_eq!((file.width, file.height), DEFAULT_FILE_CARD);
    assert_eq!(
        scene.selection,
        Selection::only_node(&f),
        "the newest is the selection"
    );
    let plain = scene.add_file_card(Point::new(0.0, 0.0), "a.png", None);
    assert_eq!(scene.node(&plain).and_then(|n| n.subpath.as_deref()), None);

    let l = scene.add_link_card(Point::new(0.0, 0.0), "https://example.com");
    let link = scene.node(&l).expect("added");
    assert_eq!(link.kind, NodeType::Link);
    assert_eq!(link.url.as_deref(), Some("https://example.com"));
    scene.commit();
    assert_eq!(scene.canvas.nodes.len(), 4);
    assert_eq!(
        ids(&scene.canvas).last().copied(),
        Some(l.as_str()),
        "added on top"
    );
    assert_eq!(scene.undo_depth(), 1);
    // Ids are fresh and distinct.
    let mut all = vec![t, f, plain, l];
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 4);
}

#[test]
fn add_node_puts_any_node_on_top_and_selects_it() {
    let mut scene = two_cards();
    let id = scene.add_node(card("c", 0.0, 0.0, 1.0, 1.0));
    assert_eq!(id, "c");
    assert_eq!(ids(&scene.canvas), ["a", "b", "c"]);
    assert_eq!(scene.selection, Selection::only_node("c"));
}

#[test]
fn add_group_goes_beneath_every_card_and_gets_the_default_label() {
    let mut scene = Scene::new(canvas(
        vec![
            group("g0", 0.0, 0.0, 10.0, 10.0),
            card("a", 0.0, 0.0, 10.0, 10.0),
            card("b", 0.0, 0.0, 10.0, 10.0),
        ],
        vec![],
    ));
    let g = scene.add_group(Rect::new(1.0, 2.0, 30.0, 40.0), None);
    assert_eq!(ids(&scene.canvas), ["g0", g.as_str(), "a", "b"]);
    let node = scene.node(&g).expect("added");
    assert_eq!(node.kind, NodeType::Group);
    assert_eq!(node.label.as_deref(), Some("Untitled group"));
    assert_eq!(Rect::of(node), Rect::new(1.0, 2.0, 30.0, 40.0));
    assert_eq!(scene.selection, Selection::only_node(&g));

    let mut cards_only = two_cards();
    let g = cards_only.add_group(Rect::new(0.0, 0.0, 1.0, 1.0), Some("Named"));
    assert_eq!(ids(&cards_only.canvas), [g.as_str(), "a", "b"]);
    assert_eq!(
        cards_only.node(&g).and_then(|n| n.label.as_deref()),
        Some("Named")
    );

    let mut empty = Scene::new(Canvas::default());
    let g = empty.add_group(Rect::new(0.0, 0.0, 1.0, 1.0), None);
    assert_eq!(ids(&empty.canvas), [g.as_str()]);
}

#[test]
fn add_edge_records_both_sides_and_selects_the_edge() {
    let mut scene = two_cards();
    let id = scene.add_edge("b", Side::Top, "a", Side::Bottom);
    let e = scene.edge(&id).expect("added");
    assert_eq!((e.from_node.as_str(), e.to_node.as_str()), ("b", "a"));
    assert_eq!(
        (e.from_side, e.to_side),
        (Some(Side::Top), Some(Side::Bottom))
    );
    assert_eq!(
        (e.from_end, e.to_end),
        (None, None),
        "default ends are not written"
    );
    assert_eq!(scene.selection, Selection::only_edge(&id));
    assert_eq!(scene.canvas.edges.len(), 2);
}

// ---- Scene: moving and resizing ---------------------------------------------------------------

#[test]
fn moving_a_group_carries_its_members_exactly_once() {
    let mut scene = Scene::new(canvas(
        vec![
            group("g", 0.0, 0.0, 500.0, 500.0),
            card("m", 100.0, 100.0, 100.0, 100.0),
            card("n", 300.0, 300.0, 100.0, 100.0),
            card("o", 600.0, 600.0, 100.0, 100.0),
        ],
        vec![],
    ));
    // The member is selected as well as its group; it still moves once.
    scene.selection = Selection {
        nodes: vec!["m".into(), "g".into()],
        edges: vec![],
    };
    assert_eq!(scene.carried_nodes(), vec![0, 1, 2]);
    scene.move_selection(10.0, 20.0);
    assert_eq!(rect_of(&scene, "g"), Rect::new(10.0, 20.0, 500.0, 500.0));
    assert_eq!(rect_of(&scene, "m"), Rect::new(110.0, 120.0, 100.0, 100.0));
    assert_eq!(rect_of(&scene, "n"), Rect::new(310.0, 320.0, 100.0, 100.0));
    assert_eq!(
        rect_of(&scene, "o"),
        Rect::new(600.0, 600.0, 100.0, 100.0),
        "outside the group"
    );
    // A selected card alone moves only itself.
    scene.selection = Selection::only_node("o");
    scene.move_selection(-100.0, 0.0);
    assert_eq!(rect_of(&scene, "o").x, 500.0);
    assert_eq!(rect_of(&scene, "g").x, 10.0);
    // Ids the canvas lacks are ignored.
    scene.selection = Selection::only_node("zzz");
    scene.move_selection(1.0, 1.0);
    assert_eq!(rect_of(&scene, "g").x, 10.0);
}

#[test]
fn nudging_lands_every_carried_node_on_the_grid() {
    let mut scene = Scene::new(canvas(
        vec![
            group("g", GRID * 0.3, 0.0, GRID * 20.0, GRID * 20.0),
            card("m", GRID * 1.3, GRID * 2.6, GRID, GRID),
        ],
        vec![],
    ));
    scene.selection = Selection::only_node("g");
    scene.nudge_selection(GRID, 0.0);
    assert_eq!(rect_of(&scene, "g").x, GRID, "0.3 + 1 grid rounds to 1");
    assert_eq!(rect_of(&scene, "m").x, 2.0 * GRID);
    assert_eq!(rect_of(&scene, "m").y, 3.0 * GRID);
    scene.nudge_selection(0.0, -GRID);
    assert_eq!(rect_of(&scene, "m").y, 2.0 * GRID);
}

#[test]
fn resize_node_and_set_node_rect_change_the_geometry() {
    let mut scene = two_cards();
    scene.resize_node("a", Handle::BottomRight, 50.0, 25.0);
    assert_eq!(rect_of(&scene, "a"), Rect::new(0.0, 0.0, 150.0, 125.0));
    scene.resize_node("a", Handle::Left, -1000.0, 0.0);
    assert_eq!(rect_of(&scene, "a"), Rect::new(-1000.0, 0.0, 1150.0, 125.0));
    scene.resize_node("a", Handle::Top, 0.0, 1e6);
    assert_eq!(
        rect_of(&scene, "a").height,
        MIN_NODE.1,
        "the minimum applies"
    );
    scene.set_node_rect("a", Rect::new(1.0, 2.0, 3.0, 4.0));
    assert_eq!(
        rect_of(&scene, "a"),
        Rect::new(1.0, 2.0, 3.0, 4.0),
        "set_node_rect takes the rect as given"
    );
    scene.resize_node("zzz", Handle::Top, 1.0, 1.0);
    scene.set_node_rect("zzz", Rect::new(1.0, 2.0, 3.0, 4.0));
    assert_eq!(scene.canvas.nodes.len(), 2);
}

#[test]
fn snap_selection_snaps_the_selected_nodes_only() {
    let mut scene = Scene::new(canvas(
        vec![
            card("a", GRID * 0.4, GRID * 0.6, 10.0, 10.0),
            card("b", GRID * 0.4, GRID * 0.6, 10.0, 10.0),
        ],
        vec![],
    ));
    scene.selection = Selection::only_node("a");
    scene.snap_selection();
    assert_eq!(rect_of(&scene, "a"), Rect::new(0.0, GRID, 10.0, 10.0));
    assert_eq!(rect_of(&scene, "b").x, GRID * 0.4);
}

// ---- Scene: deleting, colours, labels, ends ------------------------------------------------------------

#[test]
fn deleting_the_selection_takes_the_edges_that_touched_it() {
    let mut scene = Scene::new(canvas(
        vec![
            card("a", 0.0, 0.0, 1.0, 1.0),
            card("b", 0.0, 0.0, 1.0, 1.0),
            card("c", 0.0, 0.0, 1.0, 1.0),
        ],
        vec![
            Edge::new("ab", "a", "b"),
            Edge::new("bc", "b", "c"),
            Edge::new("ca", "c", "a"),
        ],
    ));
    scene.selection = Selection {
        nodes: vec!["a".into()],
        edges: vec!["bc".into()],
    };
    scene.edit(|_| {});
    scene.begin();
    scene.delete_selection();
    scene.commit();
    assert_eq!(ids(&scene.canvas), ["b", "c"]);
    assert!(
        scene.canvas.edges.is_empty(),
        "ab and ca touched a; bc was selected"
    );
    assert!(scene.selection.is_empty());
    scene.undo();
    assert_eq!(scene.canvas.edges.len(), 3);
    // Deleting an edge alone leaves its nodes.
    scene.selection = Selection::only_edge("ab");
    scene.delete_selection();
    assert_eq!(scene.canvas.nodes.len(), 3);
    assert_eq!(scene.canvas.edges.len(), 2);
}

#[test]
fn set_selection_color_colours_nodes_and_edges_and_default_clears() {
    let mut scene = two_cards();
    scene.selection = Selection {
        nodes: vec!["a".into()],
        edges: vec!["ab".into()],
    };
    scene.set_selection_color(Color::Preset(4));
    assert_eq!(scene.node("a").and_then(|n| n.color.as_deref()), Some("4"));
    assert_eq!(scene.edge("ab").and_then(|e| e.color.as_deref()), Some("4"));
    assert_eq!(scene.node("b").and_then(|n| n.color.as_deref()), None);
    scene.set_selection_color(Color::Hex(0x0a0b0c));
    assert_eq!(
        scene.node("a").and_then(|n| n.color.as_deref()),
        Some("#0a0b0c")
    );
    scene.set_selection_color(Color::Default);
    assert_eq!(scene.node("a").and_then(|n| n.color.as_deref()), None);
    assert_eq!(scene.edge("ab").and_then(|e| e.color.as_deref()), None);
    assert!(!scene.to_json().contains("color"));
}

/// The 2026-12-24 probe's objects and what the custom colour wrote on each:
/// `color` after a card's geometry, before a group's and an edge's label. A
/// key Obsidian does not know, the short hex and the upper case one stay as
/// they are on every line the pick was not for.
#[test]
fn a_custom_colour_changes_nothing_else_in_the_file() {
    const LINES: [&str; 5] = [
        r##"{"id":"g1","type":"group","x":-40,"y":560,"width":520,"height":260,"label":"Group"}"##,
        r##"{"id":"t1","type":"text","text":"plain","kept":{"a":1},"x":0,"y":0,"width":250,"height":120}"##,
        r##"{"id":"t3","type":"text","text":"hex","x":800,"y":0,"width":250,"height":120,"color":"#AbC123"}"##,
        r##"{"id":"t4","type":"text","text":"short","x":1200,"y":0,"width":250,"height":120,"color":"#0f0"}"##,
        r##"{"id":"e1","fromNode":"t1","fromSide":"right","toNode":"t3","toSide":"left","label":"kept"}"##,
    ];
    let file = |l: &[&str]| {
        format!(
            "{{\n\t\"nodes\":[\n\t\t{}\n\t],\n\t\"edges\":[\n\t\t{}\n\t],\n\t\"future\":true\n}}",
            l[..4].join(",\n\t\t"),
            l[4]
        )
    };
    let start = Scene::new(Canvas::from_json(&file(&LINES)).unwrap()).to_json();
    // `t1` holds an object, which Obsidian breaks over lines: the edit is
    // checked against Scoria's own unedited save of the file.
    let picked = |ids: &[&str], edges: &[&str]| {
        let mut scene = Scene::new(Canvas::from_json(&file(&LINES)).unwrap());
        scene.selection = Selection {
            nodes: ids.iter().map(|s| s.to_string()).collect(),
            edges: edges.iter().map(|s| s.to_string()).collect(),
        };
        let before = scene.selection_colors();
        // A drag: every colour on the way shows, one step is made.
        scene.begin();
        for v in [0xe8bbbb, 0xc96464, 0xb63535] {
            scene.set_selection_color(Color::Hex(v));
        }
        scene.commit();
        let after = scene.to_json();
        assert_eq!(scene.undo_depth(), 1);
        // Escape: the colours as the file spelled them.
        scene.begin();
        scene.set_colors(&before);
        scene.commit();
        assert_eq!(scene.to_json(), start);
        after
    };
    let group = LINES[0].replace(r#""label""#, r##""color":"#b63535","label""##);
    assert_eq!(picked(&["g1"], &[]), start.replace(LINES[0], &group));
    let hex = LINES[2].replace("#AbC123", "#b63535");
    assert_eq!(picked(&["t3"], &[]), start.replace(LINES[2], &hex));
    let short = LINES[3].replace("#0f0", "#b63535");
    let edge = LINES[4].replace(r#""label""#, r##""color":"#b63535","label""##);
    assert_eq!(
        picked(&["t4"], &["e1"]),
        start.replace(LINES[3], &short).replace(LINES[4], &edge)
    );
    // The uncoloured card: `color` after its height.
    let plain = picked(&["t1"], &[]);
    assert_eq!(plain.matches("#b63535").count(), 1);
    let gained = plain
        .replace(",\n\t\t\t\"color\":\"#b63535\"", "")
        .replace(",\"color\":\"#b63535\"", "");
    assert_eq!(gained, start);
}

#[test]
fn set_text_replaces_a_cards_text() {
    let mut scene = two_cards();
    scene.set_text("a", "new words");
    assert_eq!(
        scene.node("a").and_then(|n| n.text.as_deref()),
        Some("new words")
    );
    scene.set_text("a", "");
    assert_eq!(
        scene.node("a").and_then(|n| n.text.as_deref()),
        Some(""),
        "a text card always has text"
    );
    scene.set_text("zzz", "x");
}

#[test]
fn an_empty_label_removes_the_key() {
    let mut scene = two_cards();
    let g = scene.add_group(Rect::new(0.0, 0.0, 1.0, 1.0), Some("Area"));
    scene.set_edge_label("ab", "leads to");
    assert_eq!(
        scene.edge("ab").and_then(|e| e.label.as_deref()),
        Some("leads to")
    );
    assert!(scene.to_json().contains("\"label\":\"leads to\""));
    scene.set_edge_label("ab", "");
    assert_eq!(scene.edge("ab").and_then(|e| e.label.as_deref()), None);
    scene.set_group_label(&g, "Renamed");
    assert_eq!(
        scene.node(&g).and_then(|n| n.label.as_deref()),
        Some("Renamed")
    );
    scene.set_group_label(&g, "");
    assert_eq!(scene.node(&g).and_then(|n| n.label.as_deref()), None);
    assert!(!scene.to_json().contains("label"));
}

#[test]
fn set_edge_ends_writes_only_the_non_default_styles() {
    let mut scene = two_cards();
    let json_ends = |scene: &Scene| {
        let json = scene.to_json();
        (json.contains("fromEnd"), json.contains("toEnd"))
    };
    scene.set_edge_ends("ab", false, true);
    assert_eq!(
        scene.edge("ab").map(|e| (e.from_end, e.to_end)),
        Some((None, None))
    );
    assert_eq!(
        json_ends(&scene),
        (false, false),
        "the defaults are not written"
    );
    assert_eq!(scene.edge("ab").map(edge_ends), Some((false, true)));
    scene.set_edge_ends("ab", true, false);
    assert_eq!(
        scene.edge("ab").map(|e| (e.from_end, e.to_end)),
        Some((Some(EndStyle::Arrow), Some(EndStyle::None)))
    );
    assert!(scene
        .to_json()
        .contains("\"fromEnd\":\"arrow\",\"toEnd\":\"none\""));
    assert_eq!(scene.edge("ab").map(edge_ends), Some((true, false)));
    scene.set_edge_ends("ab", true, true);
    assert_eq!(json_ends(&scene), (true, false));
    scene.set_edge_ends("ab", false, false);
    assert_eq!(json_ends(&scene), (false, true));
    assert_eq!(scene.edge("ab").map(edge_ends), Some((false, false)));
}

#[test]
fn flip_edge_swaps_the_ends_with_their_sides() {
    let mut scene = two_cards();
    scene.flip_edge("ab");
    let e = scene.edge("ab").expect("exists");
    assert_eq!((e.from_node.as_str(), e.to_node.as_str()), ("b", "a"));
    assert_eq!(
        (e.from_side, e.to_side),
        (Some(Side::Left), Some(Side::Right))
    );
    scene.canvas.edges[0].to_side = None;
    scene.flip_edge("ab");
    let e = scene.edge("ab").expect("exists");
    assert_eq!((e.from_node.as_str(), e.to_node.as_str()), ("a", "b"));
    assert_eq!(
        (e.from_side, e.to_side),
        (None, Some(Side::Left)),
        "a missing side travels too"
    );
    scene.flip_edge("zzz");
}

#[test]
fn select_all_takes_every_node_and_edge() {
    let mut scene = two_cards();
    scene.select_all();
    assert_eq!(scene.selection.nodes, ["a", "b"]);
    assert_eq!(scene.selection.edges, ["ab"]);
}

#[test]
fn raise_selection_lifts_cards_in_their_order_and_leaves_groups() {
    let mut scene = Scene::new(canvas(
        vec![
            group("g", 0.0, 0.0, 1.0, 1.0),
            card("a", 0.0, 0.0, 1.0, 1.0),
            card("b", 0.0, 0.0, 1.0, 1.0),
            card("c", 0.0, 0.0, 1.0, 1.0),
        ],
        vec![],
    ));
    scene.selection = Selection {
        nodes: vec!["a".into(), "g".into()],
        edges: vec![],
    };
    scene.raise_selection();
    assert_eq!(ids(&scene.canvas), ["g", "b", "c", "a"]);
    scene.selection = Selection {
        nodes: vec!["c".into(), "a".into()],
        edges: vec![],
    };
    scene.raise_selection();
    assert_eq!(
        ids(&scene.canvas),
        ["g", "b", "c", "a"],
        "z-order among the raised is kept: c stays beneath a"
    );
    scene.selection = Selection::only_node("b");
    scene.raise_selection();
    assert_eq!(ids(&scene.canvas), ["g", "c", "a", "b"]);
    scene.selection.clear();
    scene.raise_selection();
    assert_eq!(ids(&scene.canvas), ["g", "c", "a", "b"]);
}

#[test]
fn a_raise_inside_a_move_is_one_undo_step_with_it() {
    let mut scene = Scene::new(canvas(
        vec![
            card("a", 0.0, 0.0, 1.0, 1.0),
            card("b", 10.0, 0.0, 1.0, 1.0),
            card("c", 20.0, 0.0, 1.0, 1.0),
        ],
        vec![],
    ));
    scene.selection = Selection::only_node("a");
    scene.begin();
    scene.raise_selection();
    scene.move_selection(5.0, 5.0);
    scene.commit();
    assert_eq!(ids(&scene.canvas), ["b", "c", "a"]);
    assert_eq!(scene.undo_depth(), 1);
    assert!(scene.undo());
    assert_eq!(ids(&scene.canvas), ["a", "b", "c"]);
    assert_eq!(
        (scene.node("a").unwrap().x, scene.node("a").unwrap().y),
        (0.0, 0.0)
    );

    // A card already on top: the raise changes nothing, and a drag that
    // never moved records no step.
    scene.selection = Selection::only_node("c");
    scene.begin();
    scene.raise_selection();
    scene.commit();
    assert_eq!(scene.undo_depth(), 0);
}

// ---- Scene: groups ------------------------------------------------------------------------------

#[test]
fn align_group_to_members_wraps_them_with_padding() {
    let mut scene = Scene::new(canvas(
        vec![
            group("g", 0.0, 0.0, 1000.0, 1000.0),
            card("m", 100.0, 100.0, 100.0, 100.0),
            card("n", 300.0, 300.0, 100.0, 100.0),
            group("empty", 2000.0, 2000.0, 100.0, 100.0),
        ],
        vec![],
    ));
    scene.align_group_to_members("g", 20.0);
    assert_eq!(rect_of(&scene, "g"), Rect::new(80.0, 80.0, 340.0, 340.0));
    assert_eq!(
        rect_of(&scene, "m"),
        Rect::new(100.0, 100.0, 100.0, 100.0),
        "members do not move"
    );
    scene.align_group_to_members("empty", 20.0);
    assert_eq!(
        rect_of(&scene, "empty"),
        Rect::new(2000.0, 2000.0, 100.0, 100.0)
    );
    scene.align_group_to_members("m", 20.0);
    assert_eq!(
        rect_of(&scene, "m"),
        Rect::new(100.0, 100.0, 100.0, 100.0),
        "a card is not a group"
    );
    scene.align_group_to_members("zzz", 20.0);
}

#[test]
fn group_selection_makes_a_group_around_the_selection() {
    let mut scene = two_cards();
    scene.selection = Selection {
        nodes: vec!["a".into(), "b".into()],
        edges: vec!["ab".into()],
    };
    scene.begin();
    let g = scene.group_selection(30.0).expect("two nodes make a group");
    scene.commit();
    assert_eq!(
        ids(&scene.canvas),
        [g.as_str(), "a", "b"],
        "the group goes beneath"
    );
    assert_eq!(rect_of(&scene, &g), Rect::new(-30.0, -30.0, 460.0, 160.0));
    assert_eq!(
        scene.node(&g).and_then(|n| n.label.as_deref()),
        Some("Untitled group")
    );
    assert_eq!(scene.selection, Selection::only_node(&g));
    assert_eq!(group_members(&scene.canvas, 0), vec![1, 2]);
    scene.undo();
    assert_eq!(ids(&scene.canvas), ["a", "b"]);
    // Nothing to group: no change and no step.
    scene.selection = Selection::only_edge("ab");
    scene.begin();
    assert_eq!(scene.group_selection(30.0), None);
    scene.commit();
    assert_eq!(scene.canvas.nodes.len(), 2);
    assert_eq!(scene.selection, Selection::only_edge("ab"));
}

// ---- Scene: clipboard ------------------------------------------------------------------------------

/// Three cards in a row, a group around the first two, edges a→b and b→c.
fn chain() -> Scene {
    Scene::new(canvas(
        vec![
            group("g", -50.0, -50.0, 500.0, 200.0),
            card("a", 0.0, 0.0, 100.0, 100.0),
            card("b", 300.0, 0.0, 100.0, 100.0),
            card("c", 600.0, 0.0, 100.0, 100.0),
        ],
        vec![
            sided("ab", "a", Side::Right, "b", Side::Left),
            sided("bc", "b", Side::Right, "c", Side::Left),
        ],
    ))
}

#[test]
fn copy_selection_takes_the_nodes_and_the_edges_among_them_with_ids_kept() {
    let mut scene = chain();
    scene.selection = Selection {
        nodes: vec!["b".into(), "a".into()],
        edges: vec!["bc".into()],
    };
    let clip = scene.copy_selection();
    assert_eq!(ids(&clip), ["a", "b"], "z-order, not selection order");
    assert_eq!(clip.edges.len(), 1);
    assert_eq!(
        clip.edges[0].id, "ab",
        "bc leads out of the selection, even though selected"
    );
    assert_eq!(
        clip.nodes[0], scene.canvas.nodes[1],
        "a copy, byte for byte"
    );
    // A selected group brings its members.
    scene.selection = Selection::only_node("g");
    let clip = scene.copy_selection();
    assert_eq!(ids(&clip), ["g", "a", "b"]);
    assert_eq!(clip.edges.len(), 1);
    // Nothing selected, nothing copied; the original is untouched throughout.
    scene.selection.clear();
    assert_eq!(scene.copy_selection().nodes.len(), 0);
    assert_eq!(scene.canvas.nodes.len(), 4);
    assert!(!scene.can_undo());
}

#[test]
fn the_clipboard_text_is_a_canvas_file() {
    let mut scene = chain();
    scene.selection = Selection {
        nodes: vec!["a".into(), "b".into()],
        edges: vec![],
    };
    let text = scene.copy_selection().to_json();
    assert!(text.starts_with("{\n\t\"nodes\":[\n"));
    let back = Canvas::from_json(&text).expect("the clipboard parses as a canvas");
    assert_eq!(back, scene.copy_selection());
}

#[test]
fn paste_gives_fresh_ids_remaps_edges_and_lands_at_the_point() {
    let mut scene = chain();
    scene.selection = Selection {
        nodes: vec!["a".into(), "b".into()],
        edges: vec![],
    };
    let clip = scene.copy_selection();
    scene.begin();
    let pasted = scene.paste(&clip, Some(Point::new(1000.0, 2000.0)));
    scene.commit();
    assert_eq!(pasted.len(), 2);
    assert_eq!(scene.canvas.nodes.len(), 6);
    assert_eq!(
        ids(&scene.canvas)[4..],
        [pasted[0].as_str(), pasted[1].as_str()],
        "appended on top, in clip order"
    );
    assert!(pasted
        .iter()
        .all(|id| id.len() == 16 && id != "a" && id != "b"));
    // The clip's bounding box top-left (0, 0) lands at the point.
    assert_eq!(
        rect_of(&scene, &pasted[0]),
        Rect::new(1000.0, 2000.0, 100.0, 100.0)
    );
    assert_eq!(
        rect_of(&scene, &pasted[1]),
        Rect::new(1300.0, 2000.0, 100.0, 100.0)
    );
    assert_eq!(
        scene.node(&pasted[0]).and_then(|n| n.text.as_deref()),
        Some("a")
    );
    // The edge between them came along, onto the new ids, with its sides.
    assert_eq!(scene.canvas.edges.len(), 3);
    let e = &scene.canvas.edges[2];
    assert_eq!(
        (e.from_node.as_str(), e.to_node.as_str()),
        (pasted[0].as_str(), pasted[1].as_str())
    );
    assert_eq!(
        (e.from_side, e.to_side),
        (Some(Side::Right), Some(Side::Left))
    );
    assert_ne!(e.id, "ab");
    assert_eq!(
        scene.selection,
        Selection {
            nodes: pasted.clone(),
            edges: vec![]
        }
    );
    // The originals are where they were, and one undo removes the paste.
    assert_eq!(rect_of(&scene, "a"), Rect::new(0.0, 0.0, 100.0, 100.0));
    scene.undo();
    assert_eq!(scene.canvas.nodes.len(), 4);
    assert_eq!(scene.canvas.edges.len(), 2);
}

#[test]
fn paste_in_place_steps_one_grid_cell_and_drops_edges_to_nodes_outside_the_clip() {
    let mut scene = chain();
    let mut clip = canvas(
        vec![
            card("x", 100.0, 200.0, 50.0, 50.0),
            card("y", 400.0, 300.0, 50.0, 50.0),
        ],
        vec![Edge::new("xy", "x", "y"), Edge::new("xq", "x", "q")],
    );
    clip.nodes[0].color = Some("3".into());
    let pasted = scene.paste(&clip, None);
    assert_eq!(
        rect_of(&scene, &pasted[0]),
        Rect::new(100.0 + GRID, 200.0 + GRID, 50.0, 50.0)
    );
    assert_eq!(
        rect_of(&scene, &pasted[1]),
        Rect::new(400.0 + GRID, 300.0 + GRID, 50.0, 50.0)
    );
    assert_eq!(
        scene.node(&pasted[0]).and_then(|n| n.color.as_deref()),
        Some("3")
    );
    assert_eq!(scene.canvas.edges.len(), 3, "xq has no q to attach to");
    assert_eq!(scene.canvas.edges[2].to_node, pasted[1]);
    // An empty clip does nothing.
    let before = scene.canvas.clone();
    let selection = scene.selection.clone();
    assert!(scene.paste(&Canvas::default(), None).is_empty());
    assert_eq!(scene.canvas, before);
    assert_eq!(scene.selection, selection);
}

#[test]
fn a_paste_from_the_clipboard_text_matches_the_copy_bar_ids_and_position() {
    let mut scene = chain();
    scene.selection = Selection::only_node("g");
    let text = scene.copy_selection().to_json();
    let clip = Canvas::from_json(&text).expect("parses");
    let pasted = scene.paste(&clip, Some(Point::new(0.0, 1000.0)));
    assert_eq!(pasted.len(), 3);
    // The group's top-left is the clip's top-left.
    assert_eq!(
        rect_of(&scene, &pasted[0]),
        Rect::new(0.0, 1000.0, 500.0, 200.0)
    );
    assert_eq!(
        rect_of(&scene, &pasted[1]),
        Rect::new(50.0, 1050.0, 100.0, 100.0)
    );
    let kinds: Vec<NodeType> = pasted
        .iter()
        .filter_map(|id| scene.node(id))
        .map(|n| n.kind)
        .collect();
    assert_eq!(kinds, [NodeType::Group, NodeType::Text, NodeType::Text]);
    // The pasted group encloses its pasted members, so it moves them again.
    let gi = scene.node_index(&pasted[0]).expect("pasted");
    assert_eq!(group_members(&scene.canvas, gi).len(), 2);
}

#[test]
fn duplicate_selection_copies_with_an_offset_and_selects_the_copies() {
    let mut scene = chain();
    scene.selection = Selection {
        nodes: vec!["a".into(), "b".into()],
        edges: vec!["ab".into()],
    };
    scene.begin();
    let copies = scene.duplicate_selection(Point::new(GRID, GRID));
    scene.commit();
    assert_eq!(copies.len(), 2);
    assert_eq!(scene.canvas.nodes.len(), 6);
    assert_eq!(scene.canvas.edges.len(), 3);
    assert_eq!(
        rect_of(&scene, &copies[0]),
        Rect::new(GRID, GRID, 100.0, 100.0)
    );
    assert_eq!(
        rect_of(&scene, &copies[1]),
        Rect::new(300.0 + GRID, GRID, 100.0, 100.0)
    );
    assert_eq!(
        rect_of(&scene, "a"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
        "the original stays"
    );
    assert_eq!(scene.selection.nodes, copies);
    assert!(scene.selection.edges.is_empty());
    let dup = &scene.canvas.edges[2];
    assert_eq!(
        (dup.from_node.as_str(), dup.to_node.as_str()),
        (copies[0].as_str(), copies[1].as_str())
    );
    scene.undo();
    assert_eq!(scene.canvas.nodes.len(), 4);
    // Nothing selected duplicates nothing.
    scene.selection.clear();
    assert!(scene.duplicate_selection(Point::new(GRID, GRID)).is_empty());
    assert_eq!(scene.canvas.nodes.len(), 4);
}

// ---- round trips through the writer ---------------------------------------------------------------

fn scene_from(text: &str) -> Scene {
    Scene::new(Canvas::from_json(text).expect("the fixture parses"))
}

#[test]
fn a_file_obsidian_wrote_comes_back_byte_identical_without_edits() {
    for (name, text) in [
        ("order", ORDER_OUT),
        ("scrambled", SCRAMBLED_OUT),
        ("noedges", NOEDGES_OUT),
    ] {
        let scene = scene_from(text);
        assert_eq!(scene.to_json(), text, "{name}");
        assert!(!scene.is_dirty());
    }
}

#[test]
fn moving_a_node_writes_what_obsidian_wrote() {
    let mut scene = scene_from(ORDER_IN);
    scene.selection = Selection::only_node("t3");
    scene.begin();
    // t3 goes from (0, 200) to (10, 210), in two steps of one drag.
    scene.move_selection(4.0, 7.0);
    scene.move_selection(6.0, 3.0);
    scene.commit();
    assert_eq!(scene.to_json(), ORDER_OUT);
    // Undone, the file is what Obsidian would have written unedited.
    let unmoved = ORDER_OUT.replace("\"x\":10,\"y\":210", "\"x\":0,\"y\":200");
    assert_ne!(unmoved, ORDER_OUT);
    assert!(scene.undo());
    assert_eq!(scene.to_json(), unmoved);
    assert!(scene.redo());
    assert_eq!(scene.to_json(), ORDER_OUT);
}

#[test]
fn a_move_and_an_undo_leave_obsidians_bytes_alone() {
    for text in [ORDER_OUT, SCRAMBLED_OUT, NOEDGES_OUT] {
        let mut scene = scene_from(text);
        scene.select_all();
        scene.begin();
        scene.move_selection(37.0, -41.0);
        scene.commit();
        assert_ne!(scene.to_json(), text);
        assert!(scene.undo());
        assert_eq!(scene.to_json(), text);
    }
}

#[test]
fn a_set_of_edits_undone_one_by_one_returns_to_the_file() {
    let mut scene = scene_from(ORDER_OUT);
    scene.selection = Selection::only_node("t1");
    scene.edit(|c| c.nodes[2].x = 77.0);
    scene.begin();
    scene.set_selection_color(Color::Preset(1));
    scene.commit();
    scene.begin();
    scene.delete_selection();
    scene.commit();
    scene.begin();
    scene.add_text_card(Point::new(0.0, 0.0), "new");
    scene.commit();
    assert_eq!(scene.undo_depth(), 4);
    while scene.undo() {}
    assert_eq!(scene.to_json(), ORDER_OUT);
}

#[test]
fn control_points_reach_half_the_span_within_obsidians_bounds() {
    // Observed 2026-10-21: two 160 by 60 cards, right side to left side.
    let a = Rect::new(980.0, 0.0, 160.0, 60.0);
    let close_by = Rect::new(1320.0, 50.0, 160.0, 60.0);
    let path = edge_path(&a, Side::Right, &close_by, Side::Left);
    assert!(close(path.from.x, 1147.0) && close(path.to.x, 1313.0));
    assert!(close(path.c1.x, 1233.6833317310773));
    assert!(close(path.c2.x, 1226.3166682689227));
    // Far apart the reach stops at 150; nearly touching it stays at 70.
    let far = edge_path(
        &a,
        Side::Right,
        &Rect::new(1980.0, 50.0, 160.0, 60.0),
        Side::Left,
    );
    assert!(close(far.c1.x, 1147.0 + EDGE_REACH.1));
    let near = edge_path(
        &a,
        Side::Right,
        &Rect::new(1200.0, 0.0, 160.0, 60.0),
        Side::Left,
    );
    assert!(close(near.c1.x, 1147.0 + EDGE_REACH.0));
    assert!(close(near.c2.x, 1193.0 - EDGE_REACH.0));
}

/// The 2026-12-10 `gate-day5` probe's `s01`: with the view centred on
/// (400, 200), a 200 by 100 card pasted at (300, 150), a 220 by 60 one at
/// (290, 170), and two cards spanning (0, 0) to (500, 140) moved by
/// (150, 130) with the edge between them.
#[test]
fn a_paste_is_centred_on_the_point_whatever_was_copied() {
    let board = || {
        Scene::new(
            Canvas::from_json(
                r##"{"nodes":[
                {"id":"a","type":"text","text":"Card A","x":0,"y":0,"width":200,"height":100,"color":"1"},
                {"id":"b","type":"text","text":"Card B","x":300,"y":40,"width":200,"height":100},
                {"id":"s","type":"text","text":"small","x":800,"y":0,"width":220,"height":60}
            ],"edges":[{"id":"e1","fromNode":"a","fromSide":"right","toNode":"b","toSide":"left"}]}"##,
            )
            .unwrap(),
        )
    };
    let centre = Point::new(400.0, 200.0);
    let place = |ids: &[&str]| {
        let mut scene = board();
        scene.selection = Selection {
            nodes: ids.iter().map(|s| s.to_string()).collect(),
            edges: vec![],
        };
        let clip = scene.copy_selection();
        scene.begin();
        let pasted = scene.paste_centred(&clip, centre);
        scene.commit();
        let at: Vec<(f64, f64)> = pasted
            .iter()
            .map(|id| {
                let n = scene.node(id).unwrap();
                (n.x, n.y)
            })
            .collect();
        // Appended, and selected.
        assert_eq!(scene.selection.nodes, pasted);
        assert_eq!(
            ids_of(&scene)[3..],
            pasted.iter().map(String::as_str).collect::<Vec<_>>()[..]
        );
        (at, scene.canvas.edges.len())
    };
    assert_eq!(place(&["a"]), (vec![(300.0, 150.0)], 1));
    assert_eq!(place(&["s"]), (vec![(290.0, 170.0)], 1));
    assert_eq!(
        place(&["a", "b"]),
        (vec![(150.0, 130.0), (450.0, 170.0)], 2)
    );
}

fn ids_of(scene: &Scene) -> Vec<&str> {
    scene.canvas.nodes.iter().map(|n| n.id.as_str()).collect()
}

/// The probe's `s02`: a file card from a picker is written first.
#[test]
fn a_card_sent_to_the_back_is_first_in_the_array() {
    let mut scene = chain();
    let before = scene.canvas.nodes.len();
    scene.begin();
    let id = scene.add_file_card(Point::new(650.0, 350.0), "Other.md", None);
    scene.send_to_back(&id);
    scene.commit();
    assert_eq!(scene.canvas.nodes.len(), before + 1);
    assert_eq!(scene.canvas.nodes[0].id, id);
    assert_eq!(
        (scene.canvas.nodes[0].x, scene.canvas.nodes[0].y),
        (650.0, 350.0)
    );
    assert_eq!(scene.selection.nodes, vec![id]);
}

// ---- the menus' operations (#48) -------------------------------------------------

/// The probe's three cards (1.14.5, `align-geometry`): box x 2600..3060,
/// y 0..460, all selected, in file order a1, a2, a3 (also their top
/// order), at scale 1 (gap 20).
fn align_fixture() -> Scene {
    let mut scene = Scene::new(canvas(
        vec![
            card("a1", 2600.0, 0.0, 160.0, 80.0),
            card("a2", 2820.0, 160.0, 240.0, 60.0),
            card("a3", 2660.0, 320.0, 120.0, 140.0),
        ],
        vec![],
    ));
    scene.selection.nodes = vec!["a3".into(), "a1".into(), "a2".into()];
    scene
}

fn aligned(how: Align) -> Vec<(f64, f64, f64, f64)> {
    let mut scene = align_fixture();
    let before = scene.canvas.clone();
    scene.begin();
    scene.align_selection(how, 1.0);
    scene.commit();
    let after = ["a1", "a2", "a3"]
        .iter()
        .map(|id| {
            let r = rect_of(&scene, id);
            (r.x, r.y, r.width, r.height)
        })
        .collect();
    // One undo step, and undo puts the ragged layout back exactly.
    assert_eq!(scene.undo_depth(), 1, "{how:?}");
    assert!(scene.undo());
    assert_eq!(scene.canvas, before, "{how:?}");
    after
}

#[test]
fn align_matches_obsidians_numbers_for_the_probes_three_cards() {
    use Align::*;
    type Card = (f64, f64, f64, f64);
    let table: [(Align, [Card; 3]); 12] = [
        (
            Left,
            [
                (2600., 0., 160., 80.),
                (2600., 160., 240., 60.),
                (2600., 320., 120., 140.),
            ],
        ),
        (
            Center,
            [
                (2750., 0., 160., 80.),
                (2710., 160., 240., 60.),
                (2770., 320., 120., 140.),
            ],
        ),
        (
            Right,
            [
                (2900., 0., 160., 80.),
                (2820., 160., 240., 60.),
                (2940., 320., 120., 140.),
            ],
        ),
        (
            Top,
            [
                (2600., 0., 160., 80.),
                (2820., 0., 240., 60.),
                (2660., 0., 120., 140.),
            ],
        ),
        (
            Middle,
            [
                (2600., 190., 160., 80.),
                (2820., 200., 240., 60.),
                (2660., 160., 120., 140.),
            ],
        ),
        (
            Bottom,
            [
                (2600., 380., 160., 80.),
                (2820., 400., 240., 60.),
                (2660., 320., 120., 140.),
            ],
        ),
        (
            Row,
            [
                (2600., 0., 160., 80.),
                (2780., 0., 240., 60.),
                (3040., 0., 120., 140.),
            ],
        ),
        (
            Column,
            [
                (2600., 0., 160., 80.),
                (2600., 100., 240., 60.),
                (2600., 180., 120., 140.),
            ],
        ),
        (
            DistributeHorizontal,
            [
                (2600., 0., 160., 80.),
                (2820., 160., 240., 60.),
                (2730., 320., 120., 140.),
            ],
        ),
        (
            DistributeVertical,
            [
                (2600., 0., 160., 80.),
                (2820., 170., 240., 60.),
                (2660., 320., 120., 140.),
            ],
        ),
        (
            JustifyHorizontal,
            [
                (2600., 0., 460., 80.),
                (2600., 160., 460., 60.),
                (2600., 320., 460., 140.),
            ],
        ),
        (
            JustifyVertical,
            [
                (2600., 0., 160., 460.),
                (2820., 0., 240., 460.),
                (2660., 0., 120., 460.),
            ],
        ),
    ];
    for (how, want) in table {
        assert_eq!(aligned(how), want.to_vec(), "{how:?}");
    }
}

/// Selects `ids` of a scene of cards `(id, x, y, w, h)` in file order,
/// applies `how` as one undo step at scale 0.5 (where the probe's view
/// was: gap 40), and hands back every card's `(x, y)` afterwards, undo
/// having put the layout back exactly.
fn arranged(cards: &[(&str, f64, f64, f64, f64)], how: Align) -> Vec<(f64, f64)> {
    let mut scene = Scene::new(canvas(
        cards
            .iter()
            .map(|&(id, x, y, w, h)| card(id, x, y, w, h))
            .collect(),
        vec![],
    ));
    scene.selection.nodes = cards.iter().map(|c| c.0.to_string()).collect();
    let before = scene.canvas.clone();
    scene.begin();
    scene.align_selection(how, 0.5);
    scene.commit();
    let after = cards
        .iter()
        .map(|c| {
            let r = rect_of(&scene, c.0);
            (r.x, r.y)
        })
        .collect();
    if scene.canvas != before {
        assert_eq!(scene.undo_depth(), 1, "{how:?}");
        assert!(scene.undo());
        assert_eq!(scene.canvas, before, "{how:?}");
    }
    after
}

/// The 2026-12-12 probe's `p` cards: file order, `x` order (p2 p4 p1 p3)
/// and top order (p3 p1 p4 p2) all differ.
const P: [(&str, f64, f64, f64, f64); 4] = [
    ("p1", 6300., 3200., 140., 90.),
    ("p2", 6000., 3500., 180., 70.),
    ("p3", 6600., 3000., 120., 110.),
    ("p4", 6150., 3350., 160., 60.),
];

#[test]
fn arranging_goes_by_the_cards_tops_from_the_first_one() {
    // Observed in 1.14.5 and 1.15.1 alike: p3, the top card, stays; the
    // rest follow in order of their top, 40 apart.
    assert_eq!(
        arranged(&P, Align::Row),
        vec![
            (6760., 3000.),
            (7140., 3000.),
            (6600., 3000.),
            (6940., 3000.)
        ]
    );
    assert_eq!(
        arranged(&P, Align::Column),
        vec![
            (6600., 3150.),
            (6600., 3380.),
            (6600., 3000.),
            (6600., 3280.)
        ]
    );
    // No two overlap vertically, so the grid is one column at the box's
    // left.
    assert_eq!(
        arranged(&P, Align::Grid),
        vec![
            (6000., 3150.),
            (6000., 3380.),
            (6000., 3000.),
            (6000., 3280.)
        ]
    );
    // Distribute keeps the first and last (by x) and spaces the rest.
    assert_eq!(
        arranged(&P, Align::DistributeHorizontal),
        vec![
            (6420., 3200.),
            (6000., 3500.),
            (6600., 3000.),
            (6220., 3350.)
        ]
    );
}

/// The probe's `r9`: nine ragged cards, file order the reverse of their
/// scatter. Rows are the cards that overlap vertically, each row left to
/// right by `x`, as tall as its tallest card, 40 apart.
#[test]
fn arrange_in_a_grid_makes_rows_of_the_cards_that_overlap() {
    let r9: Vec<(&str, f64, f64, f64, f64)> = vec![
        ("r9_0", 396., 11788., 100., 60.),
        ("r9_1", 259., 11577., 137., 113.),
        ("r9_2", 122., 11366., 174., 66.),
        ("r9_3", 685., 11155., 211., 119.),
        ("r9_4", 548., 11844., 128., 72.),
        ("r9_5", 411., 11633., 165., 125.),
        ("r9_6", 274., 11422., 202., 78.),
        ("r9_7", 137., 11211., 119., 131.),
        ("r9_8", 0., 11000., 156., 84.),
    ];
    assert_eq!(
        arranged(&r9, Align::Grid),
        vec![
            (0., 11578.),
            (0., 11413.),
            (0., 11295.),
            (159., 11124.),
            (140., 11578.),
            (177., 11413.),
            (214., 11295.),
            (0., 11124.),
            (0., 11000.),
        ]
    );
    // `u7`: seven 200 by 100 cards; two pairs share a row.
    let u7: Vec<(&str, f64, f64, f64, f64)> = vec![
        ("u7_0", 3122., 9366., 200., 100.),
        ("u7_1", 3685., 9155., 200., 100.),
        ("u7_2", 3548., 9844., 200., 100.),
        ("u7_3", 3411., 9633., 200., 100.),
        ("u7_4", 3274., 9422., 200., 100.),
        ("u7_5", 3137., 9211., 200., 100.),
        ("u7_6", 3000., 9000., 200., 100.),
    ];
    assert_eq!(
        arranged(&u7, Align::Grid),
        vec![
            (3000., 9280.),
            (3240., 9140.),
            (3000., 9560.),
            (3000., 9420.),
            (3240., 9280.),
            (3000., 9140.),
            (3000., 9000.),
        ]
    );
}

/// The probe's `g3`: a group at 2000,1200 900 by 700 with three cards in
/// it, the group alone selected.
fn group_fixture() -> Scene {
    let mut scene = Scene::new(canvas(
        vec![
            group("g3", 2000., 1200., 900., 700.),
            card("n1", 2300., 1500., 160., 80.),
            card("n2", 2060., 1300., 200., 140.),
            card("n3", 2600., 1700., 120., 60.),
            card("out", 3000., 0., 50., 50.),
        ],
        vec![],
    ));
    scene.selection = Selection::only_node("g3");
    scene
}

#[test]
fn align_on_a_single_group_lays_out_its_members_inside_it() {
    use Align::*;
    type R = (f64, f64, f64, f64);
    let table: [(Align, [R; 3]); 13] = [
        (
            Left,
            [
                (2020., 1500., 160., 80.),
                (2020., 1300., 200., 140.),
                (2020., 1700., 120., 60.),
            ],
        ),
        (
            Center,
            [
                (2370., 1500., 160., 80.),
                (2350., 1300., 200., 140.),
                (2390., 1700., 120., 60.),
            ],
        ),
        (
            Right,
            [
                (2720., 1500., 160., 80.),
                (2680., 1300., 200., 140.),
                (2760., 1700., 120., 60.),
            ],
        ),
        (
            Top,
            [
                (2300., 1220., 160., 80.),
                (2060., 1220., 200., 140.),
                (2600., 1220., 120., 60.),
            ],
        ),
        (
            Middle,
            [
                (2300., 1510., 160., 80.),
                (2060., 1480., 200., 140.),
                (2600., 1520., 120., 60.),
            ],
        ),
        (
            Bottom,
            [
                (2300., 1800., 160., 80.),
                (2060., 1740., 200., 140.),
                (2600., 1820., 120., 60.),
            ],
        ),
        (
            Row,
            [
                (2300., 1300., 160., 80.),
                (2060., 1300., 200., 140.),
                (2500., 1300., 120., 60.),
            ],
        ),
        (
            Column,
            [
                (2060., 1480., 160., 80.),
                (2060., 1300., 200., 140.),
                (2060., 1600., 120., 60.),
            ],
        ),
        (
            Grid,
            [
                (2020., 1400., 160., 80.),
                (2020., 1220., 200., 140.),
                (2020., 1520., 120., 60.),
            ],
        ),
        (
            DistributeHorizontal,
            [
                (2450., 1500., 160., 80.),
                (2060., 1300., 200., 140.),
                (2600., 1700., 120., 60.),
            ],
        ),
        (
            DistributeVertical,
            [
                (2300., 1630., 160., 80.),
                (2060., 1300., 200., 140.),
                (2600., 1700., 120., 60.),
            ],
        ),
        (
            JustifyHorizontal,
            [
                (2020., 1500., 860., 80.),
                (2020., 1300., 860., 140.),
                (2020., 1700., 860., 60.),
            ],
        ),
        (
            JustifyVertical,
            [
                (2300., 1220., 160., 660.),
                (2060., 1220., 200., 660.),
                (2600., 1220., 120., 660.),
            ],
        ),
    ];
    for (how, want) in table {
        let mut scene = group_fixture();
        let before = scene.canvas.clone();
        scene.begin();
        scene.align_selection(how, 0.5);
        scene.commit();
        let got: Vec<R> = ["n1", "n2", "n3"]
            .iter()
            .map(|id| {
                let r = rect_of(&scene, id);
                (r.x, r.y, r.width, r.height)
            })
            .collect();
        assert_eq!(got, want.to_vec(), "{how:?}");
        // The group stays, and so does a card outside it.
        assert_eq!(rect_of(&scene, "g3"), Rect::new(2000., 1200., 900., 700.));
        assert_eq!(rect_of(&scene, "out"), Rect::new(3000., 0., 50., 50.));
        assert_eq!(scene.undo_depth(), 1, "{how:?}");
        assert!(scene.undo());
        assert_eq!(scene.canvas, before, "{how:?}");
    }
    // A group and a card selected together are two nodes like any other:
    // the members stay (observed: g2 and m1, Align left moved m1 alone).
    let mut scene = group_fixture();
    scene.selection.nodes = vec!["g3".into(), "n1".into()];
    scene.align_selection(Left, 0.5);
    assert_eq!(rect_of(&scene, "n1").x, 2000.);
    assert_eq!(rect_of(&scene, "n2").x, 2060.);
    // An empty group has nothing to lay out.
    let mut scene = Scene::new(canvas(vec![group("g", 0., 0., 400., 400.)], vec![]));
    scene.selection = Selection::only_node("g");
    let before = scene.canvas.clone();
    scene.align_selection(Grid, 0.5);
    assert_eq!(scene.canvas, before);
}

/// The gap the probe measured at each scale, *Arrange in a row* on the
/// `p` cards; and the same row at scale 1 is 20 apart, which is what the
/// 2026-10-25 run (at scale 1) saw.
#[test]
fn the_arrange_gap_follows_the_zoom() {
    for (scale, gap) in [
        (2.0, 20.),
        (1.414, 20.),
        (1.0, 20.),
        (0.9, 20.),
        (0.75, 20.),
        (0.6, 20.),
        (0.55, 20.),
        (0.5, 40.),
        (0.45, 40.),
        (0.3, 40.),
        (0.25, 40.),
        (0.177, 80.),
        (0.1, 160.),
    ] {
        assert_eq!(arrange_gap(scale), gap, "scale {scale}");
    }
    let mut scene = Scene::new(canvas(
        P.iter()
            .map(|&(id, x, y, w, h)| card(id, x, y, w, h))
            .collect(),
        vec![],
    ));
    scene.selection.nodes = P.iter().map(|c| c.0.to_string()).collect();
    scene.align_selection(Align::Row, 1.0);
    let xs: Vec<f64> = ["p3", "p1", "p4", "p2"]
        .iter()
        .map(|id| rect_of(&scene, id).x)
        .collect();
    assert_eq!(xs, vec![6600., 6740., 6900., 7080.]);
}

/// The lines the 2026-12-12 probe's canvas held after Obsidian's own
/// first save, the nodes the menus' writing rows were tried on.
const MENUS2: [&str; 6] = [
    r##"{"id":"g1","type":"group","x":0,"y":1200,"width":520,"height":360,"label":"Bg group"}"##,
    r##"{"id":"f1","type":"file","file":"Plan.md","x":0,"y":0,"width":360,"height":260}"##,
    r##"{"id":"f3","type":"file","file":"Plan.md","x":600,"y":0,"width":360,"height":260}"##,
    r##"{"id":"f6","type":"file","file":"Plan.md","subpath":"#Goals","x":2400,"y":0,"width":360,"height":260}"##,
    r##"{"id":"f7","type":"file","file":"pic.png","x":3000,"y":0,"width":260,"height":195}"##,
    r##"{"id":"l1","type":"link","url":"https://example.com","x":0,"y":600,"width":360,"height":260}"##,
];

fn menus2_text(lines: &[&str]) -> String {
    format!(
        "{{\n\t\"nodes\":[\n\t\t{}\n\t],\n\t\"edges\":[\n\t\t{}\n\t]\n}}",
        lines.join(",\n\t\t"),
        r##"{"id":"e1","fromNode":"f1","fromSide":"bottom","toNode":"l1","toSide":"top","label":"kept?"}"##
    )
}

/// Runs `edit` as one undo step on the probe's canvas and checks the
/// whole file against Obsidian's, node `i` replaced by `line`; undo gives
/// the file back byte for byte.
fn writes(i: usize, line: &str, edit: impl FnOnce(&mut Scene)) {
    let text = menus2_text(&MENUS2);
    let mut scene = Scene::new(Canvas::from_json(&text).expect("the fixture parses"));
    assert_eq!(scene.to_json(), text, "an unedited save is the file");
    scene.begin();
    edit(&mut scene);
    scene.commit();
    let mut want = MENUS2.to_vec();
    want[i] = line;
    assert_eq!(scene.to_json(), menus2_text(&want));
    assert_eq!(scene.undo_depth(), 1);
    assert!(scene.undo());
    assert_eq!(scene.to_json(), text);
}

#[test]
fn set_background_writes_the_images_vault_path_after_the_label() {
    writes(
        0,
        r##"{"id":"g1","type":"group","x":0,"y":1200,"width":520,"height":360,"label":"Bg group","background":"img/bg.png"}"##,
        |s| s.set_group_background("g1", Some("img/bg.png")),
    );
    // Repeat appends the style after it; Cover removes it again; Remove
    // background removes the image.
    let mut scene = Scene::new(Canvas::from_json(&menus2_text(&MENUS2)).unwrap());
    scene.edit(|_| {});
    scene.begin();
    scene.set_group_background("g1", Some("img/bg.png"));
    scene.commit();
    scene.begin();
    scene.set_group_background_style("g1", Some(BackgroundStyle::Repeat));
    scene.commit();
    let mut want = MENUS2.to_vec();
    want[0] = r##"{"id":"g1","type":"group","x":0,"y":1200,"width":520,"height":360,"label":"Bg group","background":"img/bg.png","backgroundStyle":"repeat"}"##;
    assert_eq!(scene.to_json(), menus2_text(&want));
    scene.begin();
    scene.set_group_background_style("g1", None);
    scene.commit();
    want[0] = r##"{"id":"g1","type":"group","x":0,"y":1200,"width":520,"height":360,"label":"Bg group","background":"img/bg.png"}"##;
    assert_eq!(scene.to_json(), menus2_text(&want));
    scene.begin();
    scene.set_group_background("g1", None);
    scene.commit();
    assert_eq!(scene.to_json(), menus2_text(&MENUS2));
    assert_eq!(scene.undo_depth(), 4);
    // Only a group takes one.
    let before = scene.canvas.clone();
    scene.set_group_background("f1", Some("img/bg.png"));
    assert_eq!(scene.canvas, before);
}

#[test]
fn keep_aspect_ratio_writes_ratio_and_fits_the_groups_width_to_the_image() {
    let mut lines = MENUS2.to_vec();
    lines[0] = r##"{"id":"g1","type":"group","x":0,"y":1200,"width":520,"height":360,"label":"Bg group","background":"img/bg.png"}"##;
    let mut scene = Scene::new(Canvas::from_json(&menus2_text(&lines)).unwrap());
    scene.begin();
    scene.keep_group_background_ratio("g1", Some((80, 60)));
    scene.commit();
    lines[0] = r##"{"id":"g1","type":"group","x":0,"y":1200,"width":480,"height":360,"label":"Bg group","background":"img/bg.png","backgroundStyle":"ratio"}"##;
    assert_eq!(scene.to_json(), menus2_text(&lines));
    assert_eq!(scene.undo_depth(), 1);
    // The width stays when another style is picked after it (observed).
    scene.begin();
    scene.set_group_background_style("g1", Some(BackgroundStyle::Repeat));
    scene.commit();
    assert_eq!(rect_of(&scene, "g1").width, 480.0);
}

#[test]
fn swap_file_rewrites_the_file_in_place_and_drops_the_subpath() {
    writes(
        1,
        r##"{"id":"f1","type":"file","file":"Other.md","x":0,"y":0,"width":360,"height":260}"##,
        |s| s.swap_file("f1", "Other.md"),
    );
    writes(
        3,
        r##"{"id":"f6","type":"file","file":"Other.md","x":2400,"y":0,"width":360,"height":260}"##,
        |s| s.swap_file("f6", "Other.md"),
    );
    // Its edge keeps naming it: the id does not change.
    let mut scene = Scene::new(Canvas::from_json(&menus2_text(&MENUS2)).unwrap());
    scene.swap_file("f1", "Other.md");
    assert_eq!(scene.edge("e1").unwrap().from_node, "f1");
}

/// The 2026-12-24 probe's six images over a 260 by 195 card: each fits the
/// box the old one had, one undo step with the swap, nothing else moved.
#[test]
fn a_swapped_image_card_takes_its_new_images_proportions() {
    for (image, w, h) in [
        ((400, 100), 260, 65),
        ((100, 400), 49, 195),
        ((80, 80), 195, 195),
        ((7, 3), 260, 111),
        ((1900, 700), 260, 96),
        ((65, 48), 260, 192),
    ] {
        writes(
            4,
            &format!(
                r##"{{"id":"f7","type":"file","file":"img/new.png","x":3000,"y":0,"width":{w},"height":{h}}}"##
            ),
            |s| {
                s.swap_file("f7", "img/new.png");
                s.fit_to_image("f7", image);
            },
        );
    }
    // An image whose size could not be read leaves the card as it was.
    let mut scene = Scene::new(Canvas::from_json(&menus2_text(&MENUS2)).unwrap());
    let before = scene.canvas.clone();
    scene.fit_to_image("f7", (0, 48));
    scene.fit_to_image("g1", (10, 10));
    assert_eq!(scene.canvas, before);
}

#[test]
fn narrowing_appends_the_subpath_and_show_entire_file_removes_it() {
    writes(
        2,
        r##"{"id":"f3","type":"file","file":"Plan.md","x":600,"y":0,"width":360,"height":260,"subpath":"#Goals"}"##,
        |s| s.set_subpath("f3", Some("#Goals")),
    );
    writes(
        2,
        r##"{"id":"f3","type":"file","file":"Plan.md","x":600,"y":0,"width":360,"height":260,"subpath":"#^89c59f"}"##,
        |s| s.set_subpath("f3", Some("#^89c59f")),
    );
    writes(
        3,
        r##"{"id":"f6","type":"file","file":"Plan.md","x":2400,"y":0,"width":360,"height":260}"##,
        |s| s.set_subpath("f6", None),
    );
}

#[test]
fn change_url_rewrites_the_address_in_place() {
    writes(
        5,
        r##"{"id":"l1","type":"link","url":"https://example.org/page","x":0,"y":600,"width":360,"height":260}"##,
        |s| s.set_link_url("l1", "https://example.org/page"),
    );
    // Save writes an address with a scheme and nothing else (observed:
    // `example.net/x` was dropped).
    assert!(url_has_scheme("https://example.org/page"));
    assert!(url_has_scheme("obsidian://open?vault=x"));
    assert!(!url_has_scheme("example.net/x"));
    assert!(!url_has_scheme(""));
    assert!(!url_has_scheme("://x"));
    // Only a link card takes one.
    let mut scene = Scene::new(Canvas::from_json(&menus2_text(&MENUS2)).unwrap());
    let before = scene.canvas.clone();
    scene.set_link_url("f1", "https://example.org");
    assert_eq!(scene.canvas, before);
}

#[test]
fn align_moves_only_the_selected_nodes() {
    let mut scene = align_fixture();
    scene.canvas.nodes.push(card("x", 0.0, 900.0, 50.0, 50.0));
    scene.align_selection(Align::Left, 1.0);
    assert_eq!(rect_of(&scene, "x"), Rect::new(0.0, 900.0, 50.0, 50.0));
    // Nothing selected: nothing to align.
    scene.selection.clear();
    let before = scene.canvas.clone();
    scene.align_selection(Align::Right, 1.0);
    assert_eq!(scene.canvas, before);
}

#[test]
fn line_direction_sets_and_reads_the_arrows() {
    let mut scene = two_cards();
    scene.selection = Selection::only_edge("ab");
    assert_eq!(
        scene.selection_direction(),
        Some(Direction::Unidirectional),
        "a new edge points at its `to` end"
    );
    for d in Direction::ALL {
        scene.begin();
        scene.set_selection_direction(d);
        scene.commit();
        assert_eq!(scene.selection_direction(), Some(d));
        assert_eq!(edge_ends(scene.edge("ab").unwrap()), d.ends());
    }
    // An arrow at the `from` end alone is none of the three rows.
    let e = scene.edge_mut("ab").unwrap();
    e.from_end = Some(EndStyle::Arrow);
    e.to_end = Some(EndStyle::None);
    assert_eq!(scene.selection_direction(), None);
    // Back to unidirectional writes neither end's key.
    scene.set_selection_direction(Direction::Unidirectional);
    let e = scene.edge("ab").unwrap();
    assert_eq!((e.from_end, e.to_end), (None, None));
}

#[test]
fn edit_label_on_an_edge_and_a_group_is_one_undo_step_each() {
    let mut scene = Scene::new(canvas(
        vec![
            group("g", -50.0, -50.0, 600.0, 300.0),
            card("a", 0.0, 0.0, 100.0, 100.0),
            card("b", 300.0, 0.0, 100.0, 100.0),
        ],
        vec![sided("ab", "a", Side::Right, "b", Side::Left)],
    ));
    scene.begin();
    scene.set_edge_label("ab", "flows to");
    scene.commit();
    scene.begin();
    scene.set_group_label("g", "Stage one");
    scene.commit();
    assert_eq!(scene.edge("ab").unwrap().label.as_deref(), Some("flows to"));
    assert_eq!(scene.node("g").unwrap().label.as_deref(), Some("Stage one"));
    assert_eq!(scene.undo_depth(), 2);
    assert!(scene.undo());
    assert_eq!(scene.node("g").unwrap().label, None);
    assert!(scene.undo());
    assert_eq!(scene.edge("ab").unwrap().label, None);
}

/// The probe's `convert-to-file`: `t1` ("Text card", 220 by 120 at the
/// origin, the `from` end of a labelled edge) became a file card.
#[test]
fn convert_to_file_replaces_the_card_in_place_and_rewires_its_edges() {
    let mut labelled = sided("e1", "t1", Side::Right, "t2", Side::Left);
    labelled.label = Some("labelled".into());
    let mut scene = Scene::new(canvas(
        vec![
            group("g1", 1800.0, 0.0, 520.0, 360.0),
            card("t1", 0.0, 0.0, 220.0, 120.0),
            card("t2", 640.0, 0.0, 220.0, 120.0),
        ],
        vec![labelled, sided("e2", "t2", Side::Bottom, "t1", Side::Top)],
    ));
    scene.selection = Selection::only_node("t1");
    let before = scene.canvas.clone();
    scene.begin();
    let new = scene
        .replace_with_file_card("t1", "Untitled.md")
        .expect("a text card converts");
    scene.commit();
    assert_eq!(new.len(), 16);
    assert!(new.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(ids(&scene.canvas), vec!["g1", new.as_str(), "t2"]);
    assert_eq!(scene.selection, Selection::only_node(&new));
    let e1 = scene.edge("e1").unwrap();
    assert_eq!(
        (e1.from_node.as_str(), e1.label.as_deref()),
        (new.as_str(), Some("labelled"))
    );
    assert_eq!(scene.edge("e2").unwrap().to_node, new);
    // The bytes Obsidian wrote for the node: a made node's key order.
    let json = scene.to_json();
    let line = format!(
        "{{\"id\":\"{new}\",\"x\":0,\"y\":0,\"width\":220,\"height\":120,\"type\":\"file\",\"file\":\"Untitled.md\"}}"
    );
    assert!(json.contains(&line), "{json}");
    assert!(json.contains(&format!(
        "{{\"id\":\"e1\",\"fromNode\":\"{new}\",\"fromSide\":\"right\",\"toNode\":\"t2\",\"toSide\":\"left\",\"label\":\"labelled\"}}"
    )));
    // One step, and undo restores the text card and its edges.
    assert!(scene.undo());
    assert_eq!(scene.canvas, before);
    // Only a text card converts.
    assert_eq!(scene.replace_with_file_card("g1", "X.md"), None);
    assert_eq!(scene.replace_with_file_card("nope", "X.md"), None);
    assert_eq!(scene.canvas, before);
}

/// The autosave can land while a card is being dragged. A drag that ends
/// where it began records no step, but the file holds the place it was
/// caught at, so it still has to be saved; one that was not caught does not.
#[test]
fn a_drag_caught_by_a_save_is_saved_again_when_it_comes_back() {
    let canvas: Canvas = serde_json::from_str(ORDER_IN).unwrap();
    let mut scene = Scene::new(canvas);
    let drag = |scene: &mut Scene, to: f64| scene.node_mut("t1").unwrap().x = to;

    scene.begin();
    drag(&mut scene, 70.0);
    drag(&mut scene, 0.0);
    scene.commit();
    assert!(!scene.is_dirty(), "nothing moved and nothing was saved");

    scene.begin();
    drag(&mut scene, 70.0);
    scene.mark_saved();
    drag(&mut scene, 0.0);
    scene.commit();
    assert!(scene.is_dirty(), "the file holds x = 70");
    assert!(!scene.can_undo());

    // A press that moved nothing owes nothing, save or no save.
    scene.mark_saved();
    scene.begin();
    scene.mark_saved();
    scene.commit();
    assert!(!scene.is_dirty());
}
