// Lay out every flow in (across, along) coordinates. Only the final transform
// depends on direction, so headings and edge text always stay upright.
use super::{Border, Edge, Kind, Node, Routing, Scene, Shape};

type Point = (f64, f64);
const PAD: f64 = 16.;
const PORT: f64 = 18.;
const CLEAR: f64 = 6.;

// The parser caps a flowchart at 40 nodes. Walk from real entry points first,
// then use declaration order to break ties in components without a start.
// Only edges to an active ancestor are omitted from the longest-path pass.
// They stay in the original edge list for drawing.
fn ranks(count: usize, edges: &[Edge]) -> Vec<usize> {
    fn visit(node: usize, next: &mut [Vec<usize>], active: &mut [bool], order: &mut Vec<usize>) {
        if order.contains(&node) {
            return;
        }
        active[node] = true;
        next[node].retain(|&to| !active[to]);
        for i in 0..next[node].len() {
            visit(next[node][i], next, active, order);
        }
        active[node] = false;
        order.push(node);
    }
    let mut next = vec![vec![]; count];
    let mut root = vec![true; count];
    for edge in edges {
        if edge.from != edge.to {
            next[edge.from].push(edge.to);
            root[edge.to] = false;
        }
    }
    let mut active = vec![false; count];
    let mut order = vec![];
    for i in (0..count).filter(|&i| root[i]).chain(0..count) {
        visit(i, &mut next, &mut active, &mut order);
    }
    let mut rank = vec![0; count];
    for i in order.into_iter().rev() {
        for &to in &next[i] {
            rank[to] = rank[to].max(rank[i] + 1);
        }
    }
    rank
}

#[derive(Default)]
struct Route {
    // A nonzero side indicates a loop or a connection across intervening ranks.
    side: f64,
    outer: f64,
    exit_side: bool,
    enter_side: bool,
    exit: f64,
    enter: f64,
    first_bend: usize,
    last_bend: usize,
    label: Point,
    label_offset: f64,
}

impl Route {
    fn reserve_side(
        &mut self,
        edge: &Edge,
        rank: &[usize],
        lanes: &[Vec<usize>],
        boxes: &mut [BoxLayout],
        outside: &mut [f64; 2],
    ) {
        let (a, b) = (edge.from, edge.to);
        // A direct side attachment is safe only on the outside of its
        // rank. Interior nodes reach the perimeter via the adjacent gap.
        let free = |node: usize, side: usize| {
            let lane = &lanes[rank[node]];
            !boxes[node].used[side]
                && (if side == 0 { lane.first() } else { lane.last() }) == Some(&node)
        };
        let score = |side| usize::from(free(a, side)) + usize::from(free(b, side));
        let side = usize::from(score(1) >= score(0));
        self.side = if side == 1 { 1. } else { -1. };
        self.exit_side = free(a, side);
        self.enter_side = a != b && free(b, side);
        if self.exit_side {
            boxes[a].used[side] = true;
        }
        if self.enter_side {
            boxes[b].used[side] = true;
        }
        outside[side] += if outside[side] == 0. { 20. } else { PORT };
        self.outer = outside[side];
        self.label_offset = self.side * (self.label.0 / 2. + CLEAR);
        if self.label.0 > 0. {
            outside[side] += self.label.0 + CLEAR;
        }
    }

    fn points(&self, edge: &Edge, rank: &[usize], boxes: &[BoxLayout], gaps: &[Gap]) -> Vec<Point> {
        let (a, b) = (edge.from, edge.to);
        let start = boxes[a].port(self.exit, 1.);
        let end = boxes[b].port(self.enter, -1.);
        let mut points = vec![];
        if self.side == 0. {
            points.push(start);
            if self.exit != self.enter {
                let bend = gaps[rank[b]].bend(self.first_bend);
                points.extend([(self.exit, bend), (self.enter, bend)]);
            }
            points.push(end);
        } else {
            if self.exit_side {
                points.extend([boxes[a].side(self.side), (self.outer, boxes[a].y)]);
            } else {
                let y = gaps[rank[a] + 1].bend(self.first_bend);
                points.extend([start, (self.exit, y), (self.outer, y)]);
            }
            if self.enter_side {
                points.extend([(self.outer, boxes[b].y), boxes[b].side(self.side)]);
            } else {
                let y = gaps[rank[b]].bend(self.last_bend);
                points.extend([(self.outer, y), (self.enter, y), end]);
            }
        }
        points
    }

    fn label_gap(from: usize, to: usize) -> usize {
        // On a long forward edge the last bend can be above the target's
        // label band. The first gap is always alongside the outside leg.
        if to > from { from + 1 } else { from }
    }
}

#[derive(Default)]
struct Gap {
    // Disjoint bends may share a row. Keep an entire band after the last
    // bend for labels alongside the straight approach to each arrowhead.
    tracks: Vec<Vec<(f64, f64)>>,
    label_height: f64,
    top: f64,
    label_center: f64,
}

impl Gap {
    fn track(&mut self, a: f64, b: f64) -> usize {
        let span = (a.min(b), a.max(b));
        let index = self
            .tracks
            .iter()
            .position(|row| {
                row.iter()
                    .all(|&(l, r)| span.1 + CLEAR <= l || r + CLEAR <= span.0)
            })
            .unwrap_or(self.tracks.len());
        if index == self.tracks.len() {
            self.tracks.push(vec![]);
        }
        self.tracks[index].push(span);
        index
    }

    fn bend(&self, index: usize) -> f64 {
        self.top + 12. + index as f64 * 10.
    }

    fn place(&mut self, top: f64, minimum: f64, routing: Routing) -> f64 {
        // Give broad curves space to leave a node and straighten before
        // the arrowhead. Aligned nodes need no extra space.
        let extra = if routing == Routing::Curved && !self.tracks.is_empty() {
            8.
        } else {
            0.
        };
        self.top = top + extra;
        let bottom = if self.tracks.is_empty() {
            top
        } else {
            self.bend(self.tracks.len() - 1)
        };
        let label_space = if self.label_height > 0. {
            self.label_height + CLEAR
        } else {
            0.
        };
        let end = (bottom + label_space + 12. + extra).max(top + minimum);
        self.label_center = end - 12. - self.label_height / 2.;
        end
    }
}

struct BoxLayout {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    slot: f64,
    border: Border,
    used: [bool; 2],
}

impl BoxLayout {
    fn port(&self, x: f64, sign: f64) -> Point {
        let dx = (x - self.x).abs();
        let half = self.height / 2.;
        let offset = match self.border {
            Border::Diamond => half * (1. - 2. * dx / self.width),
            // Intersect the incoming line with the actual circular end cap.
            // This also works in horizontal flows where the axes are swapped.
            Border::Circle | Border::Terminal => {
                let r = half.min(self.width / 2.);
                let u = (dx - self.width / 2. + r).max(0.);
                half - r + (r * r - u * u).max(0.).sqrt()
            }
            _ => half,
        };
        (x, self.y + sign * offset)
    }
    fn side(&self, side: f64) -> Point {
        (self.x + side * self.width / 2., self.y)
    }
}

// Give each incoming and outgoing edge its own attachment point. Reserve
// room for text on the outside of a pair of incoming ports.
fn ports(
    node: &mut BoxLayout,
    routes: &mut [Route],
    incoming: &[usize],
    outgoing: &[usize],
    horizontal: bool,
) {
    let span = outgoing.len().saturating_sub(1) as f64 * PORT;
    node.width = node.width.max(span + 22.);
    for (i, &edge) in outgoing.iter().enumerate() {
        routes[edge].exit = i as f64 * PORT - span / 2.;
    }
    let mut x = 0.;
    let mut low = 0.0_f64;
    let mut high = 0.0_f64;
    for (i, &edge) in incoming.iter().enumerate() {
        let route = &mut routes[edge];
        let width = if route.side == 0. { route.label.0 } else { 0. };
        let left = if incoming.len() == 1 {
            horizontal
        } else {
            i < incoming.len() / 2
        };
        let space = if width > 0. { width + CLEAR } else { 0. };
        if i > 0 {
            x = (x + PORT).max(high + CLEAR + if left { space } else { 0. });
        }
        route.enter = x;
        if route.side == 0. {
            route.label_offset = (width / 2. + CLEAR) * if left { -1. } else { 1. };
        }
        low = low.min(x - if left { space } else { 0. });
        high = x + if left { 0. } else { space };
    }
    for &edge in incoming {
        routes[edge].enter -= x / 2.;
    }
    node.width = node.width.max(x + 16.);
    if matches!(node.border, Border::Circle) {
        node.height = node.width;
    }
    node.slot = node.width.max(x - 2. * low).max(2. * high - x);
}

fn separate_exits(edges: &[Edge], routes: &mut [Route], rank: &[usize], gap_count: usize) {
    // When two connections cross between aligned nodes, an exit can line up
    // with another edge's approach. Offset that exit before allocating bends.
    let mut approaches = vec![vec![]; gap_count];
    for (i, edge) in edges.iter().enumerate() {
        if !routes[i].enter_side {
            approaches[rank[edge.to]].push((i, routes[i].enter));
        }
    }
    for (i, (edge, r)) in edges.iter().zip(routes.iter_mut()).enumerate() {
        if !r.exit_side
            && let Some(&(_, x)) = approaches[rank[edge.from] + 1]
                .iter()
                .find(|&&(j, x)| i != j && (r.exit - x).abs() < CLEAR)
        {
            let sign = if x == r.exit {
                if r.side == 0. {
                    (r.enter - x).signum()
                } else {
                    r.side
                }
            } else {
                (r.exit - x).signum()
            };
            r.exit = x + sign * CLEAR;
        }
    }
}

pub(super) fn layout(
    nodes: &[Node],
    edges: &[Edge],
    horizontal: bool,
    reverse: bool,
    routing: Routing,
) -> Scene {
    let axes = |(w, h)| if horizontal { (h, w) } else { (w, h) };
    let rank = ranks(nodes.len(), edges);
    let depth = rank.iter().max().unwrap() + 1;
    let mut lanes = vec![vec![]; depth];
    for (i, &r) in rank.iter().enumerate() {
        lanes[r].push(i);
    }
    let sizes = crate::paper::diagram_label_sizes(nodes.iter().map(|n| n.label.as_str()));
    let mut circle_widths = crate::paper::diagram_axis_widths(
        nodes
            .iter()
            .filter(|n| matches!(n.border, Border::Circle))
            .map(|n| n.label.as_str()),
    )
    .into_iter();
    let mut boxes: Vec<_> = nodes
        .iter()
        .zip(sizes)
        .map(|(n, (w, h))| {
            let (width, height) = axes(match n.border {
                Border::Diamond => (w * 1.45, h * 1.47),
                Border::Circle => {
                    let text = circle_widths.next().unwrap().min(w - 20.);
                    let diameter = (text + 18.).hypot(h - 8.).max(40.);
                    (diameter, diameter)
                }
                Border::Terminal => (w + (h - 31.).max(0.), h - 5.),
                _ => (w, h - 5.),
            });
            BoxLayout {
                x: 0.,
                y: 0.,
                width,
                height,
                slot: 0.,
                border: n.border,
                used: [false; 2],
            }
        })
        .collect();

    let captions = || edges.iter().filter_map(|e| e.label.as_deref());
    let mut measures = crate::paper::diagram_axis_widths(captions())
        .into_iter()
        .zip(crate::paper::diagram_label_sizes(captions()));
    let mut routes = Vec::new();
    let mut gaps: Vec<_> = (0..=depth).map(|_| Gap::default()).collect();
    let mut incoming = vec![vec![]; nodes.len()];
    let mut outgoing = vec![vec![]; nodes.len()];
    let mut outside = [0., 0.];
    for (i, edge) in edges.iter().enumerate() {
        let (a, b) = (edge.from, edge.to);
        let mut route = Route::default();
        if edge.label.is_some() {
            // The node measurement includes 18 points of box padding.
            let (w, (_, h)) = measures.next().unwrap();
            route.label = axes((w.min(170.), h - 18.));
            let gap = &mut gaps[Route::label_gap(rank[a], rank[b])];
            gap.label_height = gap.label_height.max(route.label.1);
        }
        if rank[b] != rank[a] + 1 {
            route.reserve_side(edge, &rank, &lanes, &mut boxes, &mut outside);
        }
        if !route.exit_side {
            outgoing[a].push(i);
        }
        if !route.enter_side {
            incoming[b].push(i);
        }
        routes.push(route);
    }
    for (i, node) in boxes.iter_mut().enumerate() {
        let key = |e: usize, other: usize| (routes[e].side as i8, other);
        outgoing[i].sort_by_key(|&e| key(e, edges[e].to));
        incoming[i].sort_by_key(|&e| key(e, edges[e].from));
        ports(node, &mut routes, &incoming[i], &outgoing[i], horizontal);
    }
    let gap = if horizontal { 22. } else { 25. };
    let mut content = 0.0_f64;
    for lane in &lanes {
        let width =
            lane.iter().map(|&i| boxes[i].slot).sum::<f64>() + (lane.len() - 1) as f64 * gap;
        content = content.max(width);
        let mut x = -width / 2.;
        for &i in lane {
            boxes[i].x = x + boxes[i].slot / 2.;
            x += boxes[i].slot + gap;
        }
    }

    for (edge, r) in edges.iter().zip(&mut routes) {
        r.exit += boxes[edge.from].x;
        r.enter += boxes[edge.to].x;
        if r.side == 0. && (r.exit - r.enter).abs() < 0.25 {
            r.exit = r.enter;
        }
    }

    separate_exits(edges, &mut routes, &rank, gaps.len());
    // Fan out the outer branches first and merge them last. Non-overlapping
    // bends can reuse the same row on either side of a decision.
    let mut order: Vec<_> = (0..edges.len()).collect();
    order.sort_by(|&i, &j| {
        let weight = |k: usize| {
            let edge = &edges[k];
            let distance = (routes[k].exit - routes[k].enter).abs();
            if outgoing[edge.from].len() > incoming[edge.to].len() {
                -distance
            } else {
                distance
            }
        };
        weight(i).total_cmp(&weight(j))
    });
    for i in order {
        let (a, b) = (edges[i].from, edges[i].to);
        let r = &mut routes[i];
        if r.side == 0. {
            if r.exit != r.enter {
                r.first_bend = gaps[rank[b]].track(r.exit, r.enter);
            }
        } else {
            r.outer = r.side * (content / 2. + r.outer);
            if !r.exit_side {
                r.first_bend = gaps[rank[a] + 1].track(r.exit, r.outer);
            }
            if !r.enter_side {
                r.last_bend = gaps[rank[b]].track(r.enter, r.outer);
            }
        }
    }
    let mut y = PAD;
    for (i, lane) in lanes.iter().enumerate() {
        if i > 0 || !gaps[i].tracks.is_empty() {
            y = gaps[i].place(y, if horizontal { 40. } else { 18. }, routing);
        }
        let height = lane.iter().map(|&n| boxes[n].height).fold(0., f64::max);
        for &n in lane {
            boxes[n].y = y + height / 2.;
        }
        y += height;
    }
    if !gaps[depth].tracks.is_empty() {
        y = gaps[depth].place(y, 0., routing);
    }
    let length = y + PAD;
    let across = content + outside[0] + outside[1] + 2. * PAD;
    let position = |(x, y): Point| {
        axes((
            x + PAD + outside[0] + content / 2.,
            if reverse { length - y } else { y },
        ))
    };
    let (width, height) = axes((across, length));
    let mut scene = Scene::new(Kind::Flow, width, height);
    for (edge, r) in edges.iter().zip(routes) {
        let (a, b) = (edge.from, edge.to);
        let points = r.points(edge, &rank, &boxes, &gaps);
        let points: Vec<_> = points.into_iter().map(position).collect();
        scene.path(&points, edge.arrow, edge.style);
        if let Some(label) = &edge.label {
            let leg = if r.side == 0. { r.enter } else { r.outer };
            let (x, y) = position((
                leg + r.label_offset,
                gaps[Route::label_gap(rank[a], rank[b])].label_center,
            ));
            let (w, h) = axes(r.label);
            scene.label(x - w / 2., y, w, h, label);
        }
    }
    for (node, b) in nodes.iter().zip(boxes) {
        let (x, y) = position((b.x, b.y));
        let (w, h) = axes((b.width, b.height));
        scene.box_at(x - w / 2., y - h / 2., w, h, node.border, 0);
        let usable = if matches!(b.border, Border::Diamond) {
            w / 1.45
        } else {
            w
        };
        scene.label(
            x - (usable - 20.) / 2.,
            y,
            usable - 20.,
            h - 10.,
            &node.label,
        );
    }
    if routing != Routing::Orthogonal {
        smooth(&mut scene, routing);
    }
    scene
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Rect {
    fn overlaps(self, other: Self) -> bool {
        self.left <= other.right
            && other.left <= self.right
            && self.top <= other.bottom
            && other.top <= self.bottom
    }
    fn segment(a: Point, b: Point) -> Self {
        Self {
            left: a.0.min(b.0),
            right: a.0.max(b.0),
            top: a.1.min(b.1),
            bottom: a.1.max(b.1),
        }
    }
}

// Smooth the already routed connectors once, in page coordinates. Every
// renderer consumes these same points, including the final straight segment
// from which it derives the arrow direction.
fn smooth(scene: &mut Scene, routing: Routing) {
    let obstacles: Vec<_> = scene
        .shapes
        .iter()
        .filter_map(|s| match *s {
            Shape::Box { x, y, w, h, .. } => Some(Rect::segment((x, y), (x + w, y + h))),
            Shape::Text {
                x,
                y,
                width,
                height,
                ..
            } => Some(Rect::segment(
                (x, y - height / 2.),
                (x + width, y + height / 2.),
            )),
            _ => None,
        })
        .collect();
    for shape in &mut scene.shapes {
        let Shape::Path { points, .. } = shape else {
            continue;
        };
        if points.len() < 3 {
            continue;
        }
        let mut path = vec![points[0]];
        for (i, triple) in points.windows(3).enumerate() {
            let (a, b, c) = (triple[0], triple[1], triple[2]);
            let reach = |p: Point, endpoint: bool| {
                let length = (b.0 - p.0).hypot(b.1 - p.1);
                // Adjacent bends share their segment. Reserve space for the tip.
                if endpoint {
                    (length - 7.).max(0.)
                } else {
                    length / 2.
                }
            };
            let mut left = reach(a, i == 0);
            let mut right = reach(c, i + 3 == points.len());
            if routing == Routing::Rounded {
                left = left.min(right).min(7.);
                right = left;
            } else {
                left = left.min(90.);
                right = right.min(90.);
            }
            let mut turn = Vec::new();
            // Shorten a turn locally if cutting the corner would run into a
            // box or a caption. The original bend is always the fallback.
            while left.min(right) > 0.25 {
                bend(&mut turn, routing, a, b, c, left, right);
                if !turn.windows(2).any(|pair| {
                    let mut bounds = Rect::segment(pair[0], pair[1]);
                    bounds.left -= 1.;
                    bounds.right += 1.;
                    bounds.top -= 1.;
                    bounds.bottom += 1.;
                    obstacles.iter().any(|item| item.overlaps(bounds))
                }) {
                    break;
                }
                turn.clear();
                left *= 0.5;
                right *= 0.5;
            }
            if turn.is_empty() {
                path.push(b);
            } else {
                let last = path.last().unwrap();
                let joined = (last.0 - turn[0].0).hypot(last.1 - turn[0].1) < 1e-6;
                path.extend_from_slice(&turn[usize::from(joined)..]);
            }
        }
        path.push(*points.last().unwrap());
        *points = path;
    }
}

fn bend(
    turn: &mut Vec<Point>,
    routing: Routing,
    a: Point,
    b: Point,
    c: Point,
    left: f64,
    right: f64,
) {
    let offset = |p: Point, len: f64| {
        let (dx, dy) = (p.0 - b.0, p.1 - b.1);
        let scale = len / dx.hypot(dy);
        (dx * scale, dy * scale)
    };
    let u = offset(a, left);
    let v = offset(c, right);
    let steps = if routing == Routing::Rounded { 8 } else { 16 };
    for j in 0..=steps {
        let t = j as f64 / steps as f64;
        let (s, e) = if routing == Routing::Rounded {
            let (sin, cos) = (t * std::f64::consts::FRAC_PI_2).sin_cos();
            (1. - sin, 1. - cos)
        } else {
            // A quadratic Bezier with the bend as control point.
            ((1. - t) * (1. - t), t * t)
        };
        turn.push((b.0 + u.0 * s + v.0 * e, b.1 + u.1 * s + v.1 * e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::{Shape, cached};

    fn check(scene: &Scene, edges: &[(usize, usize)], labels: &[&str]) {
        let mut boxes = vec![];
        let mut captions = vec![];
        let mut paths = vec![];
        for shape in &scene.shapes {
            match shape {
                Shape::Box { x, y, w, h, .. } => boxes.push(Rect {
                    left: *x,
                    right: x + w,
                    top: *y,
                    bottom: y + h,
                }),
                Shape::Text {
                    x,
                    y,
                    width,
                    height,
                    label,
                    ..
                } if labels.contains(&label.as_str()) => captions.push(Rect {
                    left: *x,
                    right: x + width,
                    top: y - height / 2.,
                    bottom: y + height / 2.,
                }),
                Shape::Path { points, .. } => paths.push(points),
                _ => {}
            }
        }
        assert_eq!(paths.len(), edges.len());
        assert_eq!(captions.len(), labels.len());
        let mut segments = vec![];
        for (points, &(a, b)) in paths.iter().zip(edges) {
            for &(x, y) in points.iter() {
                assert!((0.0..=scene.width).contains(&x) && (0.0..=scene.height).contains(&y));
            }
            let tip = points[points.len() - 1];
            let prev = points[points.len() - 2];
            assert!((tip.0 - prev.0).hypot(tip.1 - prev.1) > 6.);
            let contact = Rect::segment((tip.0 - 1e-6, tip.1 - 1e-6), (tip.0 + 1e-6, tip.1 + 1e-6));
            assert!(
                boxes[b].overlaps(contact),
                "from {a} to {b}, {tip:?} {node:?}",
                node = boxes[b]
            );
            for pair in points.windows(2) {
                let segment = Rect::segment(pair[0], pair[1]);
                assert_ne!(pair[0], pair[1], "points {points:?}");
                for (i, node) in boxes.iter().enumerate() {
                    assert!(
                        i == a || i == b || !node.overlaps(segment),
                        "edge {a} to {b} crosses node {i}"
                    );
                }
                for other in &segments {
                    if segment.overlaps(*other) {
                        let same_x = segment.left == segment.right && other.left == other.right;
                        let same_y = segment.top == segment.bottom && other.top == other.bottom;
                        assert!(!same_x && !same_y, "shared line {segment:?} {other:?}");
                    }
                }
                segments.push(segment);
            }
        }
        for (i, caption) in captions.iter().enumerate() {
            assert!(
                caption.left >= 0.
                    && caption.right <= scene.width
                    && caption.top >= 0.
                    && caption.bottom <= scene.height
            );
            for obstacle in segments.iter().chain(&boxes).chain(&captions[..i]) {
                assert!(
                    !caption.overlaps(*obstacle),
                    "caption {caption:?} overlaps {obstacle:?}"
                );
            }
        }
    }

    #[test]
    fn curved_ports_follow_the_outline_in_every_direction() {
        use crate::mermaid::LineStyle;
        for direction in ["TD", "LR", "BT", "RL"] {
            let scene=cached(&format!("flowchart {direction}\nA([Begin]) ==> B((1))\nA --> C((2))\nB -.-> D([Finish])\nC --> D")).unwrap();
            let boxes: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|s| {
                    if let Shape::Box {
                        x, y, w, h, border, ..
                    } = s
                    {
                        if matches!(border, Border::Circle) {
                            assert_eq!(w, h);
                        }
                        Some((x + w / 2., y + h / 2., *w, *h))
                    } else {
                        None
                    }
                })
                .collect();
            let paths: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|s| {
                    if let Shape::Path { points, style, .. } = s {
                        Some((points, *style))
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(boxes.len(), 4);
            assert_eq!(paths.len(), 4);
            for (i, (from, to, style)) in [
                (0, 1, LineStyle::Thick),
                (0, 2, LineStyle::Solid),
                (1, 3, LineStyle::Dashed),
                (2, 3, LineStyle::Solid),
            ]
            .into_iter()
            .enumerate()
            {
                let (points, actual) = paths[i];
                assert_eq!(actual, style);
                for (node, &(x, y)) in [
                    (from, points.first().unwrap()),
                    (to, points.last().unwrap()),
                ] {
                    let (cx, cy, w, h) = boxes[node];
                    let radius = w.min(h) / 2.;
                    let dx = ((x - cx).abs() - w / 2. + radius).max(0.);
                    let dy = ((y - cy).abs() - h / 2. + radius).max(0.);
                    assert!((dx.hypot(dy) - radius).abs() < 1e-6, "{direction} {node}");
                }
            }
        }
    }

    #[test]
    fn decision_branches_and_return_have_independent_paths() {
        for dir in ["TD", "TB", "BT", "LR", "RL"] {
            let scene=cached(&format!("flowchart {dir}\nA[Start] --> B{{Kontrollert?}}\nB -->|Ja| C[Ferdig]\nB -->|Nei| D[Ny kontroll]\nD --> B")).unwrap();
            check(&scene, &[(0, 1), (1, 2), (1, 3), (3, 1)], &["Ja", "Nei"]);
            let axes = |(x, y): Point| match dir {
                "BT" => (x, -y),
                "LR" => (y, x),
                "RL" => (y, -x),
                _ => (x, y),
            };
            let center = |name: &str| {
                scene
                    .shapes
                    .iter()
                    .find_map(|s| match s {
                        Shape::Text {
                            x, y, width, label, ..
                        } if label == name => Some(axes((x + width / 2., *y))),
                        _ => None,
                    })
                    .unwrap()
            };
            let start = center("Start");
            let choice = center("Kontrollert?");
            let done = center("Ferdig");
            let retry = center("Ny kontroll");
            assert!(start.1 < choice.1 && choice.1 < done.1);
            assert_eq!(done.1, retry.1);
            for (text, near, far) in [("Ja", done, retry), ("Nei", retry, done)] {
                let label = center(text);
                assert!(label.1 > choice.1 && label.1 < near.1);
                assert!((label.0 - near.0).abs() < (label.0 - far.0).abs());
            }
            let paths: Vec<_> = scene
                .shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Path {
                        points,
                        arrow: true,
                        ..
                    } => Some(points),
                    _ => None,
                })
                .collect();
            assert_eq!(paths.len(), 4);
            let back: Vec<_> = paths[3].iter().copied().map(axes).collect();
            assert!(back[1].0 > back[0].0 && back[0].0 > retry.0);
            assert!(back[2].1 < back[1].1 && back[3].0 < back[2].0);
            assert_eq!(back[3].1, choice.1);
        }
    }

    #[test]
    fn roots_precede_cycles_even_when_the_return_is_declared_first() {
        let edge = |from, to| Edge {
            from,
            to,
            arrow: true,
            style: crate::mermaid::LineStyle::Solid,
            label: None,
        };
        let graph = [
            edge(3, 1),
            edge(1, 3),
            edge(1, 2),
            edge(0, 1),
            edge(4, 5),
            edge(5, 6),
            edge(6, 4),
            edge(5, 5),
        ];
        assert_eq!(ranks(7, &graph), [0, 1, 2, 2, 0, 1, 2]);
    }

    #[test]
    fn long_edges_loops_and_parallel_arrows_clear_nodes_and_labels() {
        for dir in ["TD", "BT", "LR", "RL"] {
            let scene=cached(&format!("graph {dir}\nA --> B --> C --> D\nA -->|Shortcut| D\nD -.->|Check the original specification again| A\nB -->|Retry| B\nB -->|Second| C")).unwrap();
            check(
                &scene,
                &[(0, 1), (1, 2), (2, 3), (0, 3), (3, 0), (1, 1), (1, 2)],
                &[
                    "Shortcut",
                    "Check the original specification again",
                    "Retry",
                    "Second",
                ],
            );
            assert!(scene.shapes.iter().any(|s| matches!(
                s,
                Shape::Path {
                    arrow: true,
                    style: crate::mermaid::LineStyle::Dashed,
                    ..
                }
            )));
            let crossing = cached(&format!(
                "flowchart {dir}\nA;B;C;D;A -->|One| D;B -->|Two| C"
            ))
            .unwrap();
            check(&crossing, &[(0, 3), (1, 2)], &["One", "Two"]);
            let inner=cached(&format!("flowchart {dir}\nA --> B\nA --> C\nA --> D\nB --> E\nC --> F\nD --> G\nF -->|Go back| C\nC -->|Manual| C\nA -->|Direct| F")).unwrap();
            check(
                &inner,
                &[
                    (0, 1),
                    (0, 2),
                    (0, 3),
                    (1, 4),
                    (2, 5),
                    (3, 6),
                    (5, 2),
                    (2, 2),
                    (0, 5),
                ],
                &["Go back", "Manual", "Direct"],
            );
        }
    }
    #[test]
    fn routing_preserves_arrows_labels_branches_and_returns() {
        use crate::mermaid::LineStyle;
        for direction in ["TD", "BT", "RL", "LR"] {
            let diagram = format!("flowchart {direction}");
            let code = "A([Start]) --> B{Ready?}\nB ==>|Yes| C((1))\nB -.->|No| D[Check]\nD --> B\nD -->|Again| D\nC --- E([End])";
            let mut previous = None;
            for routing in [Routing::Orthogonal, Routing::Rounded, Routing::Curved] {
                let source = format!("{diagram}\n{}\n{code}", routing.comment().unwrap_or(""));
                let scene = cached(&source).unwrap();
                check(
                    &scene,
                    &[(0, 1), (1, 2), (1, 3), (3, 1), (3, 3), (2, 4)],
                    &["Yes", "No", "Again"],
                );
                let paths: Vec<_> = scene
                    .shapes
                    .iter()
                    .filter_map(|s| match s {
                        Shape::Path {
                            points,
                            arrow,
                            style,
                        } => Some((points, *arrow, *style)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(paths[1].2, LineStyle::Thick);
                assert_eq!(paths[2].2, LineStyle::Dashed);
                assert!(!paths[5].1);
                let curved = paths.iter().any(|(points, ..)| {
                    points
                        .windows(2)
                        .any(|p| p[0].0 != p[1].0 && p[0].1 != p[1].1)
                });
                assert_eq!(curved, routing != Routing::Orthogonal);
                let branch = paths[1].0;
                assert_ne!(previous.as_ref(), Some(branch));
                previous = Some(branch.clone());
            }
        }
    }

    #[test]
    fn generated_flows_keep_separate_labels_and_routes() {
        // Fixed seed for reproducible arrangements of loops and parallel edges.
        let mut state = 142151u64;
        for i in 0..220 {
            let mut next = || {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                (state >> 32) as usize
            };
            let n = 2 + next() % 10;
            let mut code = format!("flowchart {}\n", if i % 2 == 0 { "LR" } else { "TD" });
            for j in 0..n {
                code.push_str(&format!("N{j};"));
            }
            let mut edges = vec![];
            let mut labels = vec![];
            for j in 0..(3 + next() % 18) {
                let (a, b) = (next() % n, next() % n);
                let l = format!("Label {j}");
                code.push_str(&format!("N{a} -->|{l}| N{b};"));
                edges.push((a, b));
                labels.push(l);
            }
            let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
            let scene = super::super::parse(&code).unwrap();
            check(&scene, &edges, &labels);
            // Also exercise dense layouts with each smoothing method.
            let (head, lines) = code.split_once('\n').unwrap();
            for route in [Routing::Rounded, Routing::Curved] {
                let source = format!("{head}\n{}\n{lines}", route.comment().unwrap());
                check(&super::super::parse(&source).unwrap(), &edges, &labels);
            }
        }
    }
}
