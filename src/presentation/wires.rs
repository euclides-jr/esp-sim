//! Draws the routed wires: one color per net, rounded corners, a dot where a net
//! branches, and a hop where different nets cross.
use super::{
    Studio, part_shape,
    wire_router::{self, Point, Routes, Wire},
};
use crate::domain::Layout;
use gpui::{AnyElement, Context, PathBuilder, Pixels, Rgba, div, prelude::*, px, rgb};
use std::{collections::HashMap, rc::Rc};

const CORNER: f32 = 7.;
const HOP: f32 = 4.;
const POWER: u32 = 0xe5645c;
const GROUND: u32 = 0x8f99a6;
const SIGNALS: [u32; 8] = [
    0x5bb8f0, 0xf0b849, 0x6fd08c, 0xc792ea, 0xf28fb1, 0x4fd1c5, 0xf08c4a, 0xa5b4fc,
];

/// Routes for the layout they were made from, so an unchanged circuit is not rerouted.
#[derive(Default)]
pub(super) struct WireCache {
    layout: Option<Layout>,
    /// Made during a drag; refined once the part is dropped.
    quick: bool,
    drawing: Rc<Drawing>,
}
#[derive(Default)]
struct Drawing {
    wires: Vec<Wire>,
    routes: Routes,
    colors: Vec<Rgba>,
}
impl WireCache {
    /// While a part is dragged one pass keeps up with the pointer.
    fn update(&mut self, layout: &Layout, dragging: bool) -> Rc<Drawing> {
        if self.layout.as_ref() != Some(layout) || (self.quick && !dragging) {
            self.drawing = Rc::new(draw(layout, if dragging { 1 } else { 3 }));
            self.layout = Some(layout.clone());
            self.quick = dragging;
        }
        self.drawing.clone()
    }
}
fn draw(layout: &Layout, passes: usize) -> Drawing {
    let obstacles: Vec<_> = layout.components.iter().map(part_shape::bounds).collect();
    let nets = layout.nets();
    // Validated layouts only have known pins, so every connection gets a wire.
    let wires: Vec<_> = layout
        .connections
        .iter()
        .zip(&nets)
        .filter_map(|(connection, &net)| {
            Some(Wire {
                from: part_shape::find(layout, &connection.from)?,
                to: part_shape::find(layout, &connection.to)?,
                net,
            })
        })
        .collect();
    let colors = colors(layout, &nets);
    let colors = wires.iter().map(|wire| colors[&wire.net]);
    Drawing {
        colors: colors.collect(),
        routes: wire_router::route(&obstacles, &wires, passes),
        wires,
    }
}
/// Red for 3V3, gray for ground, and the palette in turn for every other net.
fn colors(layout: &Layout, nets: &[usize]) -> HashMap<usize, Rgba> {
    let on_board = |net: usize, board_pin: &str| {
        layout.connections.iter().zip(nets).any(|(c, &n)| {
            n == net
                && [&c.from, &c.to]
                    .iter()
                    .any(|p| p.component == "board" && p.pin == board_pin)
        })
    };
    let mut signals = SIGNALS.iter().cycle();
    let mut colors = HashMap::new();
    for &net in nets {
        colors.entry(net).or_insert_with(|| {
            rgb(if on_board(net, "GND") {
                GROUND
            } else if on_board(net, "3V3") {
                POWER
            } else {
                *signals.next().expect("the palette repeats")
            })
        });
    }
    colors
}

pub(super) fn render(studio: &mut Studio, cx: &Context<Studio>) -> Vec<AnyElement> {
    let drawing = studio.wires.update(&studio.layout, studio.drag.is_some());
    let (zoom, pan) = (studio.zoom, studio.pan);
    let hits: Vec<_> = drawing
        .routes
        .paths
        .iter()
        .enumerate()
        .flat_map(|(index, path)| {
            path.windows(2)
                .enumerate()
                .map(move |(segment, ends)| (index, segment, ends[0], ends[1]))
        })
        .map(|(index, segment, a, b)| hit_area(index, segment, a, b, zoom, pan, cx))
        .collect();
    let picture = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let place = |p: Point| {
                bounds.origin + gpui::point(px(p.0 * zoom + pan.0), px(p.1 * zoom + pan.1))
            };
            for (index, color) in drawing.colors.iter().enumerate() {
                if let Some(path) = stroke(&drawing, index, zoom, place) {
                    window.paint_path(path, *color);
                }
            }
            for (point, net) in &drawing.routes.junctions {
                let color = drawing
                    .wires
                    .iter()
                    .position(|w| w.net == *net)
                    .map(|index| drawing.colors[index]);
                let radius = px((4. * zoom).max(2.5));
                let dot =
                    gpui::Bounds::centered_at(place(*point), gpui::size(radius * 2., radius * 2.));
                window.paint_quad(gpui::fill(dot, color.unwrap_or_default()).corner_radii(radius));
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element();
    std::iter::once(picture).chain(hits).collect()
}
fn stroke(
    drawing: &Drawing,
    index: usize,
    zoom: f32,
    place: impl Fn(Point) -> gpui::Point<Pixels>,
) -> Option<gpui::Path<Pixels>> {
    let path = &drawing.routes.paths[index];
    let mut pen = PathBuilder::stroke(px((2.2 * zoom).max(1.4)));
    pen.move_to(place(*path.first()?));
    for (i, ends) in path.windows(2).enumerate() {
        let (a, b) = (ends[0], ends[1]);
        for hop in hops(drawing, index, a, b) {
            let toward = (b.0 - a.0).signum() * HOP;
            pen.line_to(place((hop - toward, a.1)));
            pen.cubic_bezier_to(
                place((hop + toward, a.1)),
                place((hop - toward, a.1 - HOP * 1.6)),
                place((hop + toward, a.1 - HOP * 1.6)),
            );
        }
        let Some(&next) = path.get(i + 2) else {
            pen.line_to(place(b));
            break;
        };
        // A branch meets the wire it joins squarely, under the dot.
        let joined = drawing
            .routes
            .junctions
            .iter()
            .any(|(p, _)| wire_router::close(*p, b));
        let radius = if joined {
            0.
        } else {
            CORNER.min(length(a, b) / 2.).min(length(b, next) / 2.)
        };
        pen.line_to(place(toward(b, a, radius)));
        if radius > 0. {
            pen.curve_to(place(toward(b, next, radius)), place(b));
        }
    }
    pen.build().ok()
}
/// Where a horizontal segment hops over other nets, in drawing order.
fn hops(drawing: &Drawing, index: usize, a: Point, b: Point) -> Vec<f32> {
    if a.1 != b.1 {
        return vec![];
    }
    let net = drawing.wires[index].net;
    let room = HOP + CORNER;
    let mut hops: Vec<f32> = drawing
        .wires
        .iter()
        .zip(&drawing.routes.paths)
        .filter(|(wire, _)| wire.net != net)
        .flat_map(|(_, path)| path.windows(2))
        .filter_map(|s| wire_router::crossing((a, b), (s[0], s[1])))
        .map(|point| point.0)
        .filter(|x| (x - a.0).abs() >= room && (x - b.0).abs() >= room)
        .collect();
    hops.sort_by(f32::total_cmp);
    hops.dedup_by(|a, b| (*a - *b).abs() < 2. * HOP);
    if b.0 < a.0 {
        hops.reverse();
    }
    hops
}
fn length(a: Point, b: Point) -> f32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}
fn toward(from: Point, to: Point, distance: f32) -> Point {
    let full = length(from, to).max(f32::EPSILON);
    (
        from.0 + (to.0 - from.0) * distance / full,
        from.1 + (to.1 - from.1) * distance / full,
    )
}
/// An invisible strip along a segment that opens the wire menu.
fn hit_area(
    index: usize,
    segment: usize,
    a: Point,
    b: Point,
    zoom: f32,
    pan: (f32, f32),
    cx: &Context<Studio>,
) -> AnyElement {
    const REACH: f32 = 4.;
    div()
        .id(gpui::SharedString::from(format!("wire-{index}-{segment}")))
        .absolute()
        .left(px(a.0.min(b.0) * zoom + pan.0 - REACH))
        .top(px(a.1.min(b.1) * zoom + pan.1 - REACH))
        .w(px((a.0 - b.0).abs() * zoom + 2. * REACH))
        .h(px((a.1 - b.1).abs() * zoom + 2. * REACH))
        .cursor_pointer()
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                v.wire_menu = Some((index, e.position));
                cx.notify();
            }),
        )
        .into_any_element()
}
