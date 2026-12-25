//! Recognises edge slides, corner taps and multi-finger gestures in a stream of touch frames.
use crate::config::Tuning;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub id: u32, pub x: f32, pub y: f32,
    /// False when the pad takes it for a palm. A thumb lying flat on an edge often looks like one.
    pub sure: bool,
}

/// Every finger on the pad at one moment, in millimetres from its top-left corner.
#[derive(Clone, Debug, Default)]
pub struct Frame { pub ms: u64, pub contacts: Vec<Contact>, pub button: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Left, Right, Top, Bottom }
impl Edge {
    pub fn name(self) -> &'static str {
        match self { Edge::Left => "left", Edge::Right => "right", Edge::Top => "top", Edge::Bottom => "bottom" }
    }
    pub fn vertical(self) -> bool { matches!(self, Edge::Left | Edge::Right) }
    pub fn trigger(self) -> String { format!("edge.{}", self.name()) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    SlideStart(Edge),
    /// Travel in millimetres, positive going up or right.
    SlideMove(Edge, f32),
    SlideEnd(Edge),
    Trigger(String),
    /// The tap that just ended was ours: the click Windows is about to make for it should be dropped.
    SwallowClick,
}

enum State {
    Idle,
    /// One finger landed on an edge or in a corner and hasn't shown yet what it wants.
    Edge { id: u32, at: (f32, f32), ms: u64, edges: Vec<Edge>, corner: Option<&'static str>, corner_live: bool, travel: f32 },
    Slide { id: u32, edge: Edge, last: f32 },
    Free { ms: u64 },
    Multi { ms: u64, n: usize, start: Vec<Contact>, moved: f32, done: bool },
    /// Finished with this touch; wait until every finger is up.
    Spent,
}

pub struct Recognizer {
    pub w: f32,
    pub h: f32,
    pub tuning: Tuning,
    state: State,
    /// A corner tap waiting to see whether a second one follows.
    tapped: Option<(&'static str, u64)>,
    /// Palms on the pad right now, left out until they lift.
    palms: Vec<u32>,
}

type Bound<'a> = &'a dyn Fn(&str) -> bool;
const LAND_TOGETHER_MS: u64 = 180;
const TAP_MS: u64 = 300;
const TAP_MM: f32 = 3.0;
const SWIPE_MM: f32 = 12.0;
/// How far a slanted start may go before it has to look like a slide.
const UNCLEAR_MM: f32 = 14.0;
/// How far from where a slide was a finger with a new number still counts as the same one.
const SAME_MM: f32 = 10.0;

impl Recognizer {
    pub fn new(w: f32, h: f32, tuning: Tuning) -> Self {
        Recognizer { w, h, tuning, state: State::Idle, tapped: None, palms: vec![] }
    }
    /// The pointer should stay put: a slide is running or may be about to.
    pub fn holds_pointer(&self) -> bool { matches!(self.state, State::Edge { .. } | State::Slide { .. }) }
    pub fn idle(&self) -> bool { matches!(self.state, State::Idle) && self.tapped.is_none() }

    fn corner(&self, c: Contact) -> Option<&'static str> {
        let s = self.tuning.corner_mm;
        match (c.x < s, c.x > self.w - s, c.y < s, c.y > self.h - s) {
            (true, _, true, _) => Some("tl"),
            (_, true, true, _) => Some("tr"),
            (true, _, _, true) => Some("bl"),
            (_, true, _, true) => Some("br"),
            _ => None,
        }
    }
    fn edges(&self, c: Contact) -> Vec<Edge> {
        let mm = |e: Edge| self.tuning.edge_mm.get(e.name()).copied().unwrap_or(7.0);
        [(Edge::Left, c.x), (Edge::Right, self.w - c.x), (Edge::Top, c.y), (Edge::Bottom, self.h - c.y)]
            .into_iter().filter(|(e, d)| *d <= mm(*e)).map(|(e, _)| e).collect()
    }
    fn land(&self, c: Contact, ms: u64, bound: Bound) -> State {
        let edges: Vec<Edge> = self.edges(c).into_iter().filter(|e| bound(&e.trigger())).collect();
        // A palm can't tap, and has to go further before it counts as a slide.
        let corner = self.corner(c).filter(|_| c.sure);
        let travel = self.tuning.activate_mm * if c.sure { 1.0 } else { 2.0 };
        let corner_live = corner.is_some_and(|k| ["tap", "double", "hold"].iter().any(|t| bound(&format!("corner.{k}.{t}"))));
        if edges.is_empty() && !corner_live { return State::Free { ms } }
        State::Edge { id: c.id, at: (c.x, c.y), ms, edges, corner, corner_live, travel }
    }
    /// The frame without palms, except one that landed alone on an edge: that's probably a thumb.
    fn fingers(&mut self, f: &Frame, bound: Bound) -> Vec<Contact> {
        self.palms.retain(|id| f.contacts.iter().any(|c| c.id == *id));
        let mine = match self.state { State::Edge { id, .. } | State::Slide { id, .. } => Some(id), _ => None };
        f.contacts.iter().copied().filter(|c| {
            if c.sure || mine == Some(c.id) { return true }
            if self.palms.contains(&c.id) { return false }
            let thumb = matches!(self.state, State::Idle) && f.contacts.len() == 1 && self.edges(*c).iter().any(|e| bound(&e.trigger()));
            if !thumb { self.palms.push(c.id) }
            thumb
        }).collect()
    }

    /// Time passing with nothing new from the pad: holds and pending single taps come due.
    pub fn tick(&mut self, ms: u64, bound: Bound) -> Vec<Event> {
        let mut out = vec![];
        if let Some((k, t)) = self.tapped {
            // While a finger is down again, this may still become a double tap.
            if ms.saturating_sub(t) > self.tuning.double_tap_ms && matches!(self.state, State::Idle) {
                self.tapped = None;
                let key = format!("corner.{k}.tap");
                if bound(&key) { out.push(Event::Trigger(key)) }
            }
        }
        if let State::Edge { ms: t, corner: Some(k), .. } = &self.state {
            let key = format!("corner.{k}.hold");
            if ms.saturating_sub(*t) >= self.tuning.hold_ms && bound(&key) {
                out.push(Event::Trigger(key));
                self.tapped = None;
                self.state = State::Spent;
            }
        }
        out
    }

    pub fn feed(&mut self, f: &Frame, bound: Bound) -> Vec<Event> {
        let mut out = self.tick(f.ms, bound);
        let f = &Frame { ms: f.ms, contacts: self.fingers(f, bound), button: f.button };
        if f.contacts.is_empty() {
            self.lift(f.ms, bound, &mut out);
            return out;
        }
        let n = f.contacts.len();
        if matches!(self.state, State::Idle) {
            self.state = if n == 1 { self.land(f.contacts[0], f.ms, bound) } else { State::Free { ms: f.ms } };
        }
        // A physical click is always just a click, unless a slide is already running.
        if f.button && !matches!(self.state, State::Slide { .. }) {
            self.state = State::Spent;
            self.tapped = None;
        }
        // More fingers: no longer an edge touch, maybe a multi-finger gesture.
        let landed = match &self.state { State::Edge { ms, .. } | State::Free { ms } => Some(*ms), _ => None };
        if let Some(t0) = landed {
            if n >= 3 && f.ms.saturating_sub(t0) <= LAND_TOGETHER_MS {
                self.state = State::Multi { ms: t0, n, start: f.contacts.clone(), moved: 0.0, done: false };
            } else if n >= 3 {
                self.state = State::Spent;
            } else if n == 2 && matches!(self.state, State::Edge { .. }) {
                self.state = State::Free { ms: t0 };
            }
        }

        match &mut self.state {
            State::Edge { id, at, edges, travel, .. } => {
                let Some(c) = f.contacts.iter().find(|c| c.id == *id) else { self.state = State::Spent; return out };
                let (dx, dy) = (c.x - at.0, c.y - at.1);
                let gone = dx.hypot(dy);
                if gone >= *travel {
                    let vertical = dy.abs() > dx.abs();
                    // Mostly along the edge, not cutting across it.
                    let straight = dx.abs().max(dy.abs()) > 1.5 * dx.abs().min(dy.abs());
                    // Fingers often land with a slant. Wait and see where it goes instead of giving up on the slide.
                    if !straight && !edges.is_empty() && gone < UNCLEAR_MM { return out }
                    self.tapped = None;
                    match edges.iter().copied().find(|e| straight && e.vertical() == vertical) {
                        Some(edge) => {
                            out.push(Event::SlideStart(edge));
                            self.state = State::Slide { id: c.id, edge, last: if vertical { c.y } else { c.x } };
                        }
                        None => self.state = State::Free { ms: 0 },
                    }
                }
            }
            State::Slide { id, edge, last } => match f.contacts.iter().find(|c| c.id == *id) {
                Some(c) => {
                    let d = if edge.vertical() { *last - c.y } else { c.x - *last };
                    if d != 0.0 {
                        *last += if edge.vertical() { -d } else { d };
                        out.push(Event::SlideMove(*edge, d));
                    }
                }
                // Some pads give a finger a new number half-way.
                None => match f.contacts[..] {
                    [c] if (if edge.vertical() { c.y } else { c.x } - *last).abs() < SAME_MM => {
                        *id = c.id;
                        *last = if edge.vertical() { c.y } else { c.x };
                    }
                    _ => { out.push(Event::SlideEnd(*edge)); self.state = State::Spent }
                },
            },
            State::Multi { ms, n: most, start, moved, done } => {
                if n > *most && f.ms.saturating_sub(*ms) <= LAND_TOGETHER_MS {
                    *most = n;
                    *start = f.contacts.clone();
                }
                let d: Vec<(f32, f32)> = f.contacts.iter()
                    .filter_map(|c| start.iter().find(|s| s.id == c.id).map(|s| (c.x - s.x, c.y - s.y))).collect();
                if !d.is_empty() {
                    let k = d.len() as f32;
                    let (dx, dy) = (d.iter().map(|v| v.0).sum::<f32>() / k, d.iter().map(|v| v.1).sum::<f32>() / k);
                    *moved = d.iter().map(|v| v.0.hypot(v.1)).fold(*moved, f32::max);
                    if !*done && n == *most && dx.hypot(dy) >= SWIPE_MM {
                        *done = true;
                        let dir = match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
                            (true, true, _) => "right", (true, false, _) => "left",
                            (false, _, true) => "down", (false, _, false) => "up",
                        };
                        let key = format!("swipe.{most}.{dir}");
                        if bound(&key) { out.push(Event::Trigger(key)) }
                    }
                }
            }
            _ => {}
        }
        out
    }

    fn lift(&mut self, ms: u64, bound: Bound, out: &mut Vec<Event>) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Slide { edge, .. } => out.push(Event::SlideEnd(edge)),
            State::Multi { ms: t, n, moved, done, .. } => {
                let key = format!("tap.{n}");
                if !done && moved < TAP_MM && ms.saturating_sub(t) <= TAP_MS && bound(&key) { out.push(Event::Trigger(key)) }
            }
            State::Edge { ms: t, corner: Some(k), corner_live: true, .. } if ms.saturating_sub(t) <= TAP_MS => {
                out.push(Event::SwallowClick);
                let (tap, double) = (format!("corner.{k}.tap"), format!("corner.{k}.double"));
                if !bound(&double) {
                    if bound(&tap) { out.push(Event::Trigger(tap)) }
                } else if self.tapped.is_some_and(|(p, at)| p == k && t.saturating_sub(at) <= self.tuning.double_tap_ms) {
                    self.tapped = None;
                    out.push(Event::Trigger(double));
                } else {
                    self.tapped = Some((k, ms));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: f32 = 150.0;
    const H: f32 = 90.0;
    fn rec() -> Recognizer { Recognizer::new(W, H, Tuning::default()) }
    fn all(_: &str) -> bool { true }
    fn fr(ms: u64, pts: &[(f32, f32)]) -> Frame {
        Frame { ms, button: false, contacts: pts.iter().enumerate().map(|(i, p)| Contact { id: i as u32, x: p.0, y: p.1, sure: true }).collect() }
    }
    fn run(r: &mut Recognizer, b: Bound, frames: &[Frame]) -> Vec<Event> { frames.iter().flat_map(|f| r.feed(f, b)).collect() }
    fn trig(s: &str) -> Event { Event::Trigger(s.into()) }

    #[test]
    fn right_edge_up_is_positive() {
        let mut r = rec();
        let fs: Vec<Frame> = (0..21).map(|i| fr(i * 8, &[(W - 2.0, 60.0 - i as f32)])).chain([fr(200, &[])]).collect();
        let ev = run(&mut r, &all, &fs);
        assert_eq!(ev[0], Event::SlideStart(Edge::Right));
        let total: f32 = ev.iter().map(|e| if let Event::SlideMove(_, d) = e { *d } else { 0.0 }).sum();
        assert!((total - 17.0).abs() < 0.01, "{total}");
        assert_eq!(*ev.last().unwrap(), Event::SlideEnd(Edge::Right));
        assert!(!r.holds_pointer());
    }
    #[test]
    fn crossing_from_centre_to_edge_does_nothing() {
        let mut r = rec();
        let fs: Vec<Frame> = (0..75).map(|i| fr(i * 8, &[(75.0 + i as f32, 45.0)])).chain((0..20).map(|i| fr(600 + i * 8, &[(149.0, 45.0 + i as f32)]))).collect();
        assert!(run(&mut r, &all, &fs).is_empty());
        assert!(!r.holds_pointer());
    }
    #[test]
    fn moving_inward_from_edge_releases_pointer() {
        let mut r = rec();
        run(&mut r, &all, &[fr(0, &[(148.0, 45.0)])]);
        assert!(r.holds_pointer());
        assert!(run(&mut r, &all, &[fr(10, &[(143.0, 45.5)])]).is_empty());
        assert!(!r.holds_pointer());
    }
    #[test]
    fn slanted_start_still_slides() {
        let p = [(148.0, 60.0), (146.0, 58.0), (145.0, 55.0), (145.0, 50.0), (145.0, 45.0)];
        let ev = run(&mut rec(), &all, &p.iter().enumerate().map(|(i, p)| fr(i as u64 * 8, &[*p])).collect::<Vec<_>>());
        assert_eq!(ev[0], Event::SlideStart(Edge::Right));
        // One that stays slanted is on its way into the pad.
        let mut r = rec();
        assert!(run(&mut r, &all, &(0..20).map(|i| fr(i * 8, &[(148.0 - i as f32, 60.0 - i as f32)])).collect::<Vec<_>>()).is_empty());
        assert!(!r.holds_pointer());
    }
    fn unsure(mut f: Frame, id: u32) -> Frame { f.contacts.iter_mut().filter(|c| c.id == id).for_each(|c| c.sure = false); f }
    #[test]
    fn flat_thumb_slides_an_edge() {
        let up = |i: u64| fr(i * 8, &[(147.0, 60.0 - i as f32)]);
        // Taken for a palm from the start, or half-way through.
        for from in [0, 8] {
            let ev = run(&mut rec(), &all, &(0..20).map(|i| if i >= from { unsure(up(i), 0) } else { up(i) }).collect::<Vec<_>>());
            assert_eq!(ev[0], Event::SlideStart(Edge::Right));
            assert!(ev.iter().filter(|e| matches!(e, Event::SlideMove(..))).count() >= 13 && !ev.contains(&Event::SlideEnd(Edge::Right)));
        }
    }
    #[test]
    fn palms_stay_out_of_the_way() {
        // One that slides in from the middle never becomes a slide, and one on an edge can't tap a corner.
        let mut r = rec();
        let fs: Vec<Frame> = (0..100).map(|i| unsure(fr(i * 8, &[if i < 74 { (75.0 + i as f32, 45.0) } else { (148.0, i as f32 - 29.0) }]), 0)).collect();
        assert!(run(&mut r, &all, &fs).is_empty());
        assert!(run(&mut rec(), &all, &[unsure(fr(0, &[(145.0, 5.0)]), 0), fr(60, &[])]).is_empty());
        // A finger slides an edge while a palm rests on the pad.
        let ev = run(&mut rec(), &all, &(0..20).map(|i| unsure(fr(i * 8, &[(70.0, 80.0), (147.0, 60.0 - i as f32)]), 0)).collect::<Vec<_>>());
        assert_eq!(ev[0], Event::SlideStart(Edge::Right));
    }
    #[test]
    fn slide_survives_a_new_finger_number() {
        let fs: Vec<Frame> = (0..20).map(|i| { let mut f = fr(i * 8, &[(147.0, 60.0 - i as f32)]); if i > 9 { f.contacts[0].id = 5 } f }).collect();
        assert!(!run(&mut rec(), &all, &fs).contains(&Event::SlideEnd(Edge::Right)));
    }
    #[test]
    fn unbound_edge_never_holds_pointer() {
        let mut r = rec();
        run(&mut r, &|_| false, &[fr(0, &[(148.0, 45.0)])]);
        assert!(!r.holds_pointer());
    }
    #[test]
    fn corner_direction_picks_the_edge() {
        for (to, edge) in [((148.0, 7.0), Edge::Right), ((142.0, 2.0), Edge::Top)] {
            let ev = run(&mut rec(), &all, &[fr(0, &[(148.0, 2.0)]), fr(8, &[to])]);
            assert_eq!(ev, vec![Event::SlideStart(edge)]);
        }
    }
    #[test]
    fn double_tap_corner() {
        let b = |k: &str| k == "corner.tr.double";
        let c = [(145.0, 5.0)];
        let ev = run(&mut rec(), &b, &[fr(0, &c), fr(60, &[]), fr(180, &c), fr(240, &[])]);
        assert_eq!(ev, vec![Event::SwallowClick, Event::SwallowClick, trig("corner.tr.double")]);
        let slow = run(&mut rec(), &b, &[fr(0, &c), fr(60, &[]), fr(700, &c), fr(760, &[])]);
        assert!(!slow.contains(&trig("corner.tr.double")));
    }
    #[test]
    fn single_tap_waits_only_when_double_is_bound() {
        let c = [(145.0, 5.0)];
        let ev = run(&mut rec(), &|k| k == "corner.tr.tap", &[fr(0, &c), fr(60, &[])]);
        assert_eq!(ev[1], trig("corner.tr.tap"));
        let mut r = rec();
        assert_eq!(run(&mut r, &all, &[fr(0, &c), fr(60, &[])]), vec![Event::SwallowClick]);
        assert!(r.tick(200, &all).is_empty());
        assert_eq!(r.tick(500, &all), vec![trig("corner.tr.tap")]);
        assert!(r.idle());
    }
    #[test]
    fn corner_hold_fires_once_on_tick() {
        let mut r = rec();
        run(&mut r, &all, &[fr(0, &[(5.0, 5.0)])]);
        assert_eq!(r.tick(600, &all), vec![trig("corner.tl.hold")]);
        assert!(r.tick(900, &all).is_empty());
        assert!(run(&mut r, &all, &[fr(950, &[])]).is_empty());
    }
    #[test]
    fn multi_finger_tap_and_swipe() {
        let p = [(40.0, 40.0), (60.0, 38.0), (80.0, 42.0)];
        let ev = run(&mut rec(), &all, &[fr(0, &p[..1]), fr(20, &p[..2]), fr(40, &p), fr(120, &p[..1]), fr(130, &[])]);
        assert_eq!(ev, vec![trig("tap.3")]);
        let q: Vec<_> = p.iter().map(|a| (a.0 - 15.0, a.1)).collect();
        let ev = run(&mut rec(), &all, &[fr(0, &p), fr(80, &q), fr(120, &[])]);
        assert_eq!(ev, vec![trig("swipe.3.left")]);
    }
    #[test]
    fn two_finger_scroll_on_edge_is_left_alone() {
        let mut r = rec();
        let fs: Vec<Frame> = (0..20).map(|i| fr(i * 8, &[(146.0, 60.0 - i as f32), (130.0, 60.0 - i as f32)])).collect();
        assert!(run(&mut r, &all, &fs).is_empty());
        assert!(!r.holds_pointer());
    }
    #[test]
    fn physical_click_cancels() {
        let mut r = rec();
        let mut f = fr(0, &[(145.0, 5.0)]);
        f.button = true;
        assert!(run(&mut r, &all, &[f, fr(50, &[])]).is_empty());
    }
}
