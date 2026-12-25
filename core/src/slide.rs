//! Turns finger travel into level changes or whole steps.
use crate::config::{Action, Binding, Control};

#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    /// Change a level by this fraction of its full range.
    Level(Control, f32),
    /// Repeat a control this many times; the sign is the direction.
    Steps(Control, i32),
    Run(Action),
}

pub struct Slide { binding: Binding, fine: bool, edge_len: f32, left: f32, fired: bool }

impl Slide {
    pub fn new(binding: Binding, fine: bool, edge_len_mm: f32) -> Self {
        Slide { binding, fine, edge_len: edge_len_mm.max(20.0), left: 0.0, fired: false }
    }
    fn steps(&mut self, mm: f32, step: f32, once: bool) -> i32 {
        if once && self.fired { return 0 }
        self.left += mm;
        let n = (self.left / step).trunc() as i32;
        self.left -= n as f32 * step;
        if n != 0 { self.fired = true }
        if once { n.signum() } else { n }
    }
    /// `mm` is positive going up or right.
    pub fn feed(&mut self, mm: f32) -> Vec<Output> {
        let mm = if self.fine { mm / 4.0 } else { mm };
        match self.binding.clone() {
            Binding::Slide { control, speed, invert } => {
                let mm = mm * speed * if invert { -1.0 } else { 1.0 };
                if control.is_level() {
                    // 80% of the edge covers the whole range, so nobody has to reach both ends.
                    vec![Output::Level(control, mm / (self.edge_len * 0.8))]
                } else {
                    match self.steps(mm, control.step_mm(), control.once()) {
                        0 => vec![],
                        n => vec![Output::Steps(control, n)],
                    }
                }
            }
            Binding::SlideActions { forward, backward, once, step_mm } => {
                let n = self.steps(mm, step_mm, once);
                let a = if n > 0 { forward } else { backward };
                (0..n.abs()).map(|_| Output::Run(a.clone())).collect()
            }
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slide(c: Control, invert: bool) -> Slide { Slide::new(Binding::Slide { control: c, speed: 1.0, invert }, false, 100.0) }

    #[test]
    fn level_covers_range_in_80_percent_of_edge() {
        let mut s = slide(Control::Volume, false);
        let sum: f32 = (0..80).flat_map(|_| s.feed(1.0)).map(|o| match o { Output::Level(_, d) => d, _ => panic!() }).sum();
        assert!((sum - 1.0).abs() < 1e-4);
    }
    #[test]
    fn small_moves_add_up_to_steps() {
        let mut s = slide(Control::Tabs, false);
        let n: usize = (0..28).map(|_| s.feed(1.0).len()).sum();
        assert_eq!(n, 3);
    }
    #[test]
    fn tracks_fire_once_and_invert_works() {
        let mut s = slide(Control::Tracks, true);
        assert_eq!(s.feed(40.0), vec![Output::Steps(Control::Tracks, -1)]);
        assert_eq!(s.feed(40.0), vec![]);
    }
    #[test]
    fn custom_actions_by_direction() {
        let k = |s: &str| Action::Keys { keys: s.into() };
        let b = Binding::SlideActions { forward: k("a"), backward: k("b"), once: false, step_mm: 10.0 };
        let mut s = Slide::new(b, false, 100.0);
        assert_eq!(s.feed(21.0), vec![Output::Run(k("a")), Output::Run(k("a"))]);
        assert_eq!(s.feed(-12.0), vec![Output::Run(k("b"))]);
    }
}
