//! Orthogonal wire routing. Pure geometry: rectangles and terminals in, polylines out.
//!
//! Every wire is an A* search over grid lanes, as in JointJS's "manhattan" router, with
//! libavoid's idea of pricing bends, crossings and shared paths. Obstacles are expensive
//! rather than forbidden, so overlapping parts still get a route. Junction dots follow
//! KiCad's rule: three or more branches of one net.
use std::{cmp::Reverse, collections::BinaryHeap};

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
/// A pin on the edge of a part; the wire leaves away from that edge.
#[derive(Clone, Copy, Debug)]
pub struct Terminal {
    pub at: Point,
    pub side: Side,
}
#[derive(Clone, Copy, Debug)]
pub struct Wire {
    pub from: Terminal,
    pub to: Terminal,
    pub net: usize,
}
#[derive(Default)]
pub struct Routes {
    /// Corner points of each wire, pin to pin, in the order the wires were given.
    pub paths: Vec<Vec<Point>>,
    /// Where branches of one net meet, with the net.
    pub junctions: Vec<(Point, usize)>,
}

const LANE: f32 = 10.;
/// Free space around the drawing for wires that go around everything.
const MARGIN: f32 = 80.;
const CLEARANCE: f32 = 9.;
/// Different nets running closer than this look like one wire.
const SEPARATION: f32 = 7.;

// Costs are per unit of length, in tenths.
const COST_JOINED: f32 = 10.;
const COST_FRESH: f32 = 15.;
const COST_CLEARANCE: f32 = 80.;
const COST_BODY: f32 = 600.;
const COST_FOREIGN: f32 = 200.;
const COST_DOUBLED: f32 = 30.;
// Costs per event, in the same unit.
const COST_BEND: u32 = 250;
const COST_CROSSING: u32 = 350;
const COST_BEND_ON_FOREIGN: u32 = 900;

const RIGHT: usize = 0;
const DOWN: usize = 1;
const LEFT: usize = 2;
const UP: usize = 3;

/// Route all wires. Later passes reroute each wire around the others.
pub fn route(obstacles: &[Rect], wires: &[Wire], passes: usize) -> Routes {
    let grid = Grid::new(obstacles, wires);
    let mut order: Vec<usize> = (0..wires.len()).collect();
    order.sort_by(|&a, &b| span(&wires[a]).total_cmp(&span(&wires[b])));
    let mut paths = vec![Vec::new(); wires.len()];
    for _ in 0..passes.max(1) {
        for &index in &order {
            paths[index].clear();
            let traffic = Traffic::new(&grid, wires, &paths, wires[index].net);
            paths[index] = grid.search(&wires[index], &traffic);
        }
    }
    let junctions = junctions(wires, &paths);
    Routes { paths, junctions }
}
fn span(wire: &Wire) -> f32 {
    (wire.from.at.0 - wire.to.at.0).abs() + (wire.from.at.1 - wire.to.at.1).abs()
}

struct Grid {
    xs: Vec<f32>,
    ys: Vec<f32>,
    /// Cost of the edge to the right of, and below, each node before other wires.
    across: Vec<Edge>,
    down: Vec<Edge>,
}
#[derive(Clone, Copy)]
struct Edge {
    length: f32,
    obstruction: f32,
}
impl Grid {
    fn new(obstacles: &[Rect], wires: &[Wire]) -> Self {
        let pins: Vec<Point> = wires.iter().flat_map(|w| [w.from.at, w.to.at]).collect();
        let xs = lanes(
            pins.iter().map(|p| p.0).collect(),
            obstacles.iter().flat_map(|r| [r.x, r.x + r.w]),
        );
        let ys = lanes(
            pins.iter().map(|p| p.1).collect(),
            obstacles.iter().flat_map(|r| [r.y, r.y + r.h]),
        );
        let mut grid = Self {
            across: Vec::with_capacity(xs.len() * ys.len()),
            down: Vec::with_capacity(xs.len() * ys.len()),
            xs,
            ys,
        };
        for iy in 0..grid.ys.len() {
            for ix in 0..grid.xs.len() {
                let (x, y) = (grid.xs[ix], grid.ys[iy]);
                let right = grid.xs.get(ix + 1).copied().unwrap_or(x);
                let below = grid.ys.get(iy + 1).copied().unwrap_or(y);
                grid.across.push(Edge {
                    length: right - x,
                    obstruction: obstruction(obstacles, ((x + right) / 2., y)),
                });
                grid.down.push(Edge {
                    length: below - y,
                    obstruction: obstruction(obstacles, (x, (y + below) / 2.)),
                });
            }
        }
        grid
    }
    fn node(&self, point: Point) -> usize {
        nearest(&self.ys, point.1) * self.xs.len() + nearest(&self.xs, point.0)
    }
    /// The neighboring node in a direction, and the index of the edge between them.
    fn step(&self, node: usize, direction: usize) -> Option<(usize, usize)> {
        let width = self.xs.len();
        let (ix, iy) = (node % width, node / width);
        match direction {
            RIGHT if ix + 1 < width => Some((node + 1, node)),
            LEFT if ix > 0 => Some((node - 1, node - 1)),
            DOWN if iy + 1 < self.ys.len() => Some((node + width, node)),
            UP if iy > 0 => Some((node - width, node - width)),
            _ => None,
        }
    }
    fn search(&self, wire: &Wire, traffic: &Traffic) -> Vec<Point> {
        let (start, goal) = (self.node(wire.from.at), self.node(wire.to.at));
        let leave = outward(wire.from.side);
        let arrive = (outward(wire.to.side) + 2) % 4;
        let width = self.xs.len();
        let remaining = |node: usize| {
            let dx = (self.xs[node % width] - self.xs[goal % width]).abs();
            let dy = (self.ys[node / width] - self.ys[goal / width]).abs();
            ((dx + dy) * COST_JOINED) as u32
        };
        // A state is a node and the direction the wire was travelling when it got there.
        let states = width * self.ys.len() * 4;
        let mut best = vec![u32::MAX; states];
        let mut previous = vec![usize::MAX; states];
        let first = start * 4 + leave;
        best[first] = 0;
        let mut queue = BinaryHeap::from([Reverse((remaining(start), first))]);
        while let Some(Reverse((estimate, state))) = queue.pop() {
            let (node, heading) = (state / 4, state % 4);
            let cost = best[state];
            if estimate > cost.saturating_add(remaining(node)) {
                continue;
            }
            if node == goal && heading == arrive {
                return self.trace(state, &previous, wire);
            }
            for direction in [heading, (heading + 1) % 4, (heading + 3) % 4] {
                let turning = direction != heading;
                // Wires leave a pin straight out from its part.
                if turning && state == first {
                    continue;
                }
                let Some((next, edge)) = self.step(node, direction) else {
                    continue;
                };
                let horizontal = direction % 2 == 0;
                let mut total = cost + traffic.edge(self, edge, horizontal);
                if turning {
                    total += COST_BEND;
                    if traffic.across_nodes[node] || traffic.down_nodes[node] {
                        total += COST_BEND_ON_FOREIGN;
                    }
                }
                let crossed = if horizontal {
                    traffic.down_nodes[next]
                } else {
                    traffic.across_nodes[next]
                };
                if crossed {
                    total += COST_CROSSING;
                }
                let next_state = next * 4 + direction;
                if total < best[next_state] {
                    best[next_state] = total;
                    previous[next_state] = state;
                    queue.push(Reverse((total + remaining(next), next_state)));
                }
            }
        }
        // Only reachable if the two pins coincide.
        vec![wire.from.at, wire.to.at]
    }
    /// Walk back from the goal, keeping only the corners.
    fn trace(&self, goal: usize, previous: &[usize], wire: &Wire) -> Vec<Point> {
        let mut path = vec![wire.to.at];
        let mut state = goal;
        while previous[state] != usize::MAX {
            let before = previous[state];
            if before % 4 != state % 4 {
                let node = before / 4;
                path.push((self.xs[node % self.xs.len()], self.ys[node / self.xs.len()]));
            }
            state = before;
        }
        path.push(wire.from.at);
        path.reverse();
        path
    }
}
fn outward(side: Side) -> usize {
    match side {
        Side::Left => LEFT,
        Side::Top => UP,
        Side::Right => RIGHT,
        Side::Bottom => DOWN,
    }
}
/// Evenly spaced lanes plus one through every pin. Lanes that would nearly touch a pin's
/// own lane are dropped.
fn lanes(mut pins: Vec<f32>, edges: impl Iterator<Item = f32>) -> Vec<f32> {
    let (low, high) = edges
        .chain(pins.iter().copied())
        .fold((f32::MAX, f32::MIN), |(low, high), v| {
            (low.min(v), high.max(v))
        });
    pins.sort_by(f32::total_cmp);
    pins.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    let mut all = pins.clone();
    if low <= high {
        let first = ((low - MARGIN) / LANE).floor() as i32;
        let last = ((high + MARGIN) / LANE).ceil() as i32;
        all.extend(
            (first..=last)
                .map(|lane| lane as f32 * LANE)
                .filter(|lane| (pins[nearest(&pins, *lane)] - lane).abs() > LANE * 0.4),
        );
    }
    all.sort_by(f32::total_cmp);
    all
}
fn nearest(sorted: &[f32], value: f32) -> usize {
    let after = sorted
        .partition_point(|v| *v < value)
        .min(sorted.len().saturating_sub(1));
    if after > 0 && value - sorted[after - 1] < (sorted[after] - value).abs() {
        after - 1
    } else {
        after
    }
}
fn obstruction(obstacles: &[Rect], (x, y): Point) -> f32 {
    let inside = |r: &Rect, grow: f32| {
        x > r.x - grow && x < r.x + r.w + grow && y > r.y - grow && y < r.y + r.h + grow
    };
    if obstacles.iter().any(|r| inside(r, -0.5)) {
        COST_BODY
    } else if obstacles.iter().any(|r| inside(r, CLEARANCE)) {
        COST_CLEARANCE
    } else {
        0.
    }
}

/// What the wires already placed do to the cost of routing one more.
struct Traffic {
    across: Vec<f32>,
    down: Vec<f32>,
    across_joined: Vec<bool>,
    down_joined: Vec<bool>,
    /// Nodes another net passes through horizontally, and vertically.
    across_nodes: Vec<bool>,
    down_nodes: Vec<bool>,
}
impl Traffic {
    fn new(grid: &Grid, wires: &[Wire], paths: &[Vec<Point>], net: usize) -> Self {
        let nodes = grid.xs.len() * grid.ys.len();
        let mut traffic = Self {
            across: vec![0.; nodes],
            down: vec![0.; nodes],
            across_joined: vec![false; nodes],
            down_joined: vec![false; nodes],
            across_nodes: vec![false; nodes],
            down_nodes: vec![false; nodes],
        };
        for (wire, path) in wires.iter().zip(paths) {
            for segment in path.windows(2) {
                traffic.add(grid, segment[0], segment[1], wire.net == net);
            }
        }
        traffic
    }
    fn add(&mut self, grid: &Grid, a: Point, b: Point, same_net: bool) {
        let width = grid.xs.len();
        let horizontal = a.1 == b.1;
        // Along the segment, and across it.
        let (along, beside, from, to, at) = if horizontal {
            (&grid.xs, &grid.ys, a.0.min(b.0), a.0.max(b.0), a.1)
        } else {
            (&grid.ys, &grid.xs, a.1.min(b.1), a.1.max(b.1), a.0)
        };
        let index = |i: usize, lane: usize| {
            if horizontal {
                lane * width + i
            } else {
                i * width + lane
            }
        };
        let (penalty, joined, nodes) = if horizontal {
            (
                &mut self.across,
                &mut self.across_joined,
                &mut self.across_nodes,
            )
        } else {
            (&mut self.down, &mut self.down_joined, &mut self.down_nodes)
        };
        let first = beside.partition_point(|v| *v <= at - SEPARATION);
        for lane in (first..beside.len()).take_while(|&lane| beside[lane] < at + SEPARATION) {
            let exact = (beside[lane] - at).abs() < 0.01;
            let start = along.partition_point(|v| *v < from - 0.01);
            for i in (start..along.len()).take_while(|&i| along[i] <= to + 0.01) {
                if exact && !same_net {
                    nodes[index(i, lane)] = true;
                }
                if i + 1 < along.len() && along[i + 1] <= to + 0.01 {
                    match (same_net, exact) {
                        (true, true) => joined[index(i, lane)] = true,
                        (true, false) => penalty[index(i, lane)] += COST_DOUBLED,
                        (false, _) => penalty[index(i, lane)] += COST_FOREIGN,
                    }
                }
            }
        }
    }
    fn edge(&self, grid: &Grid, edge: usize, horizontal: bool) -> u32 {
        let (base, penalty, joined) = if horizontal {
            (
                grid.across[edge],
                self.across[edge],
                self.across_joined[edge],
            )
        } else {
            (grid.down[edge], self.down[edge], self.down_joined[edge])
        };
        // A net may run along itself: that is one wire with a branch.
        let copper = if joined {
            COST_JOINED
        } else {
            COST_FRESH + penalty
        };
        (base.length * (copper + base.obstruction)).ceil() as u32
    }
}

fn junctions(wires: &[Wire], paths: &[Vec<Point>]) -> Vec<(Point, usize)> {
    let mut found: Vec<(Point, usize)> = vec![];
    for (index, wire) in wires.iter().enumerate() {
        let net: Vec<(Point, Point)> = wires
            .iter()
            .zip(paths)
            .filter(|(other, _)| other.net == wire.net)
            .flat_map(|(_, path)| path.windows(2).map(|s| (s[0], s[1])))
            .collect();
        let corners = &paths[index][1..paths[index].len().saturating_sub(1).max(1)];
        let crossings = paths[index].windows(2).flat_map(|s| {
            net.iter()
                .filter_map(|other| crossing((s[0], s[1]), *other))
        });
        for point in corners.iter().copied().chain(crossings) {
            if branches(&net, point) >= 3 && !found.iter().any(|(p, _)| close(*p, point)) {
                found.push((point, wire.net));
            }
        }
    }
    found
}
/// How many directions a net leaves a point in.
fn branches(segments: &[(Point, Point)], point: Point) -> usize {
    let mut directions = [false; 4];
    for &(a, b) in segments {
        if !on_segment(point, a, b) {
            continue;
        }
        for end in [a, b] {
            if close(end, point) {
                continue;
            }
            let (dx, dy) = (end.0 - point.0, end.1 - point.1);
            directions[match (dx.abs() > dy.abs(), dx > 0., dy > 0.) {
                (true, true, _) => RIGHT,
                (true, false, _) => LEFT,
                (false, _, true) => DOWN,
                (false, _, false) => UP,
            }] = true;
        }
    }
    directions.iter().filter(|used| **used).count()
}
fn on_segment(p: Point, a: Point, b: Point) -> bool {
    p.0 >= a.0.min(b.0) - 0.01
        && p.0 <= a.0.max(b.0) + 0.01
        && p.1 >= a.1.min(b.1) - 0.01
        && p.1 <= a.1.max(b.1) + 0.01
}
pub fn close(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
}
/// Where a horizontal and a vertical segment pass through each other.
pub fn crossing(a: (Point, Point), b: (Point, Point)) -> Option<Point> {
    let horizontal = |s: (Point, Point)| s.0.1 == s.1.1;
    let (h, v) = match (horizontal(a), horizontal(b)) {
        (true, false) => (a, b),
        (false, true) => (b, a),
        _ => return None,
    };
    let point = (v.0.0, h.0.1);
    let inside =
        |value: f32, from: f32, to: f32| value > from.min(to) + 0.01 && value < from.max(to) - 0.01;
    (inside(point.0, h.0.0, h.1.0) && inside(point.1, v.0.1, v.1.1)).then_some(point)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wire(from: Point, a: Side, to: Point, b: Side, net: usize) -> Wire {
        Wire {
            from: Terminal { at: from, side: a },
            to: Terminal { at: to, side: b },
            net,
        }
    }
    fn segments(path: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
        path.windows(2).map(|s| (s[0], s[1]))
    }
    const BLOCK: Rect = Rect {
        x: 100.,
        y: 0.,
        w: 100.,
        h: 200.,
    };
    #[test]
    fn wires_go_around_parts_at_right_angles() {
        let routes = route(
            &[BLOCK],
            &[wire((0., 103.), Side::Right, (300., 97.), Side::Left, 0)],
            1,
        );
        let path = &routes.paths[0];
        assert_eq!((path[0], path[path.len() - 1]), ((0., 103.), (300., 97.)));
        for (a, b) in segments(path) {
            assert!(a.0 == b.0 || a.1 == b.1, "skewed segment {a:?} {b:?}");
            let apart = a.0.max(b.0) <= 100. - CLEARANCE
                || a.0.min(b.0) >= 200. + CLEARANCE
                || a.1.max(b.1) <= -CLEARANCE
                || a.1.min(b.1) >= 200. + CLEARANCE;
            assert!(apart, "wire touches the part: {a:?} {b:?}");
        }
    }
    #[test]
    fn a_wire_leaves_its_part_before_turning_back() {
        let routes = route(
            &[BLOCK],
            &[wire((200., 50.), Side::Right, (100., 50.), Side::Left, 0)],
            1,
        );
        let path = &routes.paths[0];
        assert!(path[1].0 > 200. && path[path.len() - 2].0 < 100.);
        assert_eq!(path.len(), 6);
    }
    #[test]
    fn different_nets_never_share_a_lane() {
        let wires: Vec<_> = (0..6)
            .map(|i| {
                let i = i as f32;
                wire(
                    (0., i * 26.),
                    Side::Right,
                    (200., 300. - i * 46.),
                    Side::Left,
                    i as usize,
                )
            })
            .collect();
        let routes = route(&[], &wires, 3);
        for i in 0..wires.len() {
            for j in 0..i {
                for (a, b) in segments(&routes.paths[i]) {
                    for (c, d) in segments(&routes.paths[j]) {
                        let overlap = |a: f32, b: f32, c: f32, d: f32| {
                            a.max(b).min(c.max(d)) - a.min(b).max(c.min(d)) > 0.01
                        };
                        let shared = (a.1 == b.1 && a.1 == c.1 && c.1 == d.1)
                            && overlap(a.0, b.0, c.0, d.0)
                            || (a.0 == b.0 && a.0 == c.0 && c.0 == d.0)
                                && overlap(a.1, b.1, c.1, d.1);
                        assert!(!shared, "wires {i} and {j} overlap");
                    }
                }
            }
        }
        assert!(routes.junctions.is_empty());
    }
    #[test]
    fn one_net_branches_at_a_junction() {
        let hub = (0., 100.);
        let routes = route(
            &[],
            &[
                wire(hub, Side::Right, (300., 40.), Side::Left, 0),
                wire(hub, Side::Right, (300., 160.), Side::Left, 0),
            ],
            2,
        );
        assert_eq!(routes.junctions.len(), 1);
    }
    #[test]
    fn crossing_nets_are_not_a_junction() {
        let routes = route(
            &[],
            &[
                wire((0., 100.), Side::Right, (200., 100.), Side::Left, 0),
                wire((100., 0.), Side::Bottom, (260., 200.), Side::Left, 1),
            ],
            2,
        );
        assert!(routes.junctions.is_empty());
    }
}
