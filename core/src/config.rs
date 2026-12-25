//! Settings, stored as JSON. Bindings are keyed by trigger, optionally with a held modifier:
//! `edge.right`, `edge.right+ctrl`, `corner.tr.double`, `tap.3`, `swipe.4.left`.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    None,
    /// A shortcut such as `ctrl+shift+t`.
    Keys { keys: String },
    /// A program, file, folder or web address.
    Open { target: String, #[serde(default)] args: String },
    /// A PowerShell command, run without a window.
    Command { line: String },
    /// Text typed as if from the keyboard.
    Text { text: String },
    /// One of the built-in actions, by name.
    System { name: String },
    Wait { ms: u64 },
    Macro { steps: Vec<Action> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    Volume, AppVolume, MicVolume, Brightness, WindowOpacity,
    ScrollV, ScrollH, Zoom, Seek, Tabs, Desktops, Undo, Tracks,
}

impl Control {
    /// Controls that set a level between 0 and 100%, as opposed to repeating a step.
    pub fn is_level(self) -> bool {
        matches!(self, Control::Volume | Control::AppVolume | Control::MicVolume | Control::Brightness | Control::WindowOpacity)
    }
    /// Finger travel for one step, in millimetres.
    pub fn step_mm(self) -> f32 {
        match self {
            Control::ScrollV | Control::ScrollH => 1.0,
            Control::Zoom | Control::Seek | Control::Undo => 6.0,
            Control::Tabs => 9.0,
            Control::Desktops => 22.0,
            Control::Tracks => 15.0,
            _ => 1.0,
        }
    }
    /// Fires at most once per slide.
    pub fn once(self) -> bool { matches!(self, Control::Tracks) }
}

fn one() -> f32 { 1.0 }
fn yes() -> bool { true }
fn custom_step() -> f32 { 10.0 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Binding {
    /// Explicitly nothing. In an app profile this switches the global binding off.
    Off,
    Slide { control: Control, #[serde(default = "one")] speed: f32, #[serde(default)] invert: bool },
    /// An edge with an action of your own in each direction. `forward` is up or right.
    SlideActions {
        forward: Action, backward: Action,
        #[serde(default)] once: bool,
        #[serde(default = "custom_step")] step_mm: f32,
    },
    Tap { action: Action },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// Program file names, such as `chrome.exe`.
    pub apps: Vec<String>,
    /// Advanced Trackpad does nothing at all while one of these apps is in front.
    #[serde(default)] pub paused: bool,
    #[serde(default)] pub bindings: BTreeMap<String, Binding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub edge_mm: BTreeMap<String, f32>,
    pub corner_mm: f32,
    pub activate_mm: f32,
    pub double_tap_ms: u64,
    pub hold_ms: u64,
    pub freeze_pointer: bool,
}
impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            edge_mm: ["left", "right", "top", "bottom"].iter().map(|e| (e.to_string(), 7.0)).collect(),
            corner_mm: 14.0, activate_mm: 2.5, double_tap_ms: 300, hold_ms: 550, freeze_pointer: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hud { pub show: bool, pub position: String, pub scale: f32, pub accent: String, pub tick: f32, /** 0 is solid. */ pub transparency: f32 }
impl Default for Hud {
    fn default() -> Self {
        Hud { show: true, position: "bottom".into(), scale: 1.0, accent: "#ffffff".into(), tick: 0.0, transparency: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(default = "yes")] pub enabled: bool,
    #[serde(default = "yes")] pub auto_update: bool,
    pub language: String,
    pub tuning: Tuning,
    pub hud: Hud,
    pub bindings: BTreeMap<String, Binding>,
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        let slide = |c| Binding::Slide { control: c, speed: 1.0, invert: false };
        let sys = |n: &str| Binding::Tap { action: Action::System { name: n.into() } };
        let bindings = [
            ("edge.right", slide(Control::Volume)),
            ("edge.left", slide(Control::Brightness)),
            ("edge.top", slide(Control::Seek)),
            ("edge.bottom", slide(Control::Tracks)),
            ("edge.right+ctrl", slide(Control::AppVolume)),
            ("corner.tr.double", sys("mute")),
        ].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        Config { enabled: true, auto_update: true, language: String::new(), tuning: Tuning::default(), hud: Hud::default(), bindings, profiles: vec![] }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods { pub ctrl: bool, pub alt: bool, pub shift: bool, pub win: bool }
impl Mods {
    fn suffix(self) -> String {
        let mut s = String::new();
        for (on, n) in [(self.ctrl, "+ctrl"), (self.alt, "+alt"), (self.shift, "+shift"), (self.win, "+win")] {
            if on { s.push_str(n) }
        }
        s
    }
}

impl Config {
    pub fn profile_for(&self, exe: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.apps.iter().any(|a| a.eq_ignore_ascii_case(exe)))
    }
    pub fn paused_for(&self, exe: &str) -> bool {
        !self.enabled || self.profile_for(exe).is_some_and(|p| p.paused)
    }
    /// The binding for a trigger: the app's own first, then the global one. With a modifier held, only a binding
    /// for that modifier counts, except Shift alone, which falls back to the plain slide in fine steps.
    pub fn find(&self, trigger: &str, mods: Mods, exe: &str) -> Option<(&Binding, bool)> {
        if self.paused_for(exe) { return None }
        let look = |key: &str| {
            let own = self.profile_for(exe).and_then(|p| p.bindings.get(key));
            own.or_else(|| self.bindings.get(key))
        };
        let key = format!("{trigger}{}", mods.suffix());
        let shift_only = mods == Mods { shift: true, ..Mods::default() };
        let (b, fine) = match look(&key) {
            Some(b) => (b, false),
            None if shift_only && trigger.starts_with("edge.") => (look(trigger)?, true),
            None => return None,
        };
        (!matches!(b, Binding::Off)).then_some((b, fine))
    }
    /// Pull values a hand-edited or imported file may have wrong back into a usable range.
    pub fn sanitise(&mut self) {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let t = &mut self.tuning;
        for e in ["left", "right", "top", "bottom"] {
            let v = t.edge_mm.entry(e.into()).or_insert(7.0);
            *v = fix(*v, 2.0, 25.0, 7.0);
        }
        t.corner_mm = fix(t.corner_mm, 5.0, 35.0, 14.0);
        t.activate_mm = fix(t.activate_mm, 1.0, 10.0, 2.5);
        t.double_tap_ms = t.double_tap_ms.clamp(150, 800);
        t.hold_ms = t.hold_ms.clamp(300, 2000);
        self.hud.scale = fix(self.hud.scale, 0.6, 2.0, 1.0);
        self.hud.tick = fix(self.hud.tick, 0.0, 1.0, 0.0);
        // Never let it vanish completely.
        self.hud.transparency = fix(self.hud.transparency, 0.0, 0.8, 0.0);
        let maps = std::iter::once(&mut self.bindings).chain(self.profiles.iter_mut().map(|p| &mut p.bindings));
        for b in maps.flat_map(|m| m.values_mut()) {
            match b {
                Binding::Slide { speed, .. } => *speed = fix(*speed, 0.1, 5.0, 1.0),
                Binding::SlideActions { step_mm, .. } => *step_mm = fix(*step_mm, 2.0, 60.0, 10.0),
                _ => {}
            }
        }
    }
    pub fn parse(json: &str) -> Result<Config, String> {
        let mut c: Config = serde_json::from_str(json).map_err(|e| e.to_string())?;
        c.sanitise();
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false, win: false };

    #[test]
    fn defaults_round_trip() {
        let c = Config::default();
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()).unwrap(), c);
        assert_eq!(Config::parse("{}").unwrap(), c);
    }
    #[test]
    fn app_profile_wins_then_falls_back_and_off_switches_off() {
        let mut c = Config::default();
        let zoom = Binding::Slide { control: Control::Zoom, speed: 1.0, invert: false };
        c.profiles.push(Profile { name: "Ps".into(), apps: vec!["Photoshop.exe".into()], paused: false,
            bindings: [("edge.right".to_string(), zoom.clone()), ("edge.left".to_string(), Binding::Off)].into() });
        assert_eq!(c.find("edge.right", NONE, "photoshop.EXE"), Some((&zoom, false)));
        assert_eq!(c.find("edge.left", NONE, "photoshop.exe"), None);
        assert!(c.find("edge.bottom", NONE, "photoshop.exe").is_some());
        c.profiles[0].paused = true;
        assert!(c.find("edge.bottom", NONE, "photoshop.exe").is_none());
        assert!(c.find("edge.bottom", NONE, "x.exe").is_some());
    }
    #[test]
    fn modifiers_pick_their_own_layer() {
        let c = Config::default();
        let ctrl = Mods { ctrl: true, ..NONE };
        let shift = Mods { shift: true, ..NONE };
        assert!(matches!(c.find("edge.right", ctrl, "").unwrap().0, Binding::Slide { control: Control::AppVolume, .. }));
        assert!(c.find("edge.left", ctrl, "").is_none());
        assert!(c.find("edge.left", shift, "").unwrap().1);
        assert!(c.find("corner.tr.double", shift, "").is_none());
    }
    #[test]
    fn bad_numbers_are_clamped() {
        let c = Config::parse(r#"{"tuning":{"corner_mm":900,"edge_mm":{"left":-4}},"hud":{"scale":0,"transparency":1}}"#).unwrap();
        assert_eq!((c.tuning.corner_mm, c.tuning.edge_mm["left"], c.tuning.edge_mm["top"], c.hud.scale, c.hud.transparency), (35.0, 2.0, 7.0, 0.6, 0.8));
    }
}
