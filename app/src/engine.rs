//! Ties it together: touchpad reports in, gestures recognised, actions out.
use crate::{hook, keys, levels::Levels, system, touchpad};
use trackpad_core::config::{Action, Binding, Config, Control, Mods};
use trackpad_core::gesture::{Contact, Event, Frame, Recognizer};
use trackpad_core::slide::{Output, Slide};
use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::HRAWINPUT;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Hud {
    Level { control: Control, value: f32, app: String },
    Step { control: Control, dir: i32 },
    Toggle { name: String, on: bool },
    Error { text: String },
    /// Its settings changed: show how it looks now.
    Preview,
}
#[derive(Clone, Serialize)]
pub struct Finger { pub id: u32, pub x: f32, pub y: f32 }
#[derive(Clone, Default, Serialize)]
pub struct PadInfo { pub found: bool, pub w: f32, pub h: f32 }

pub trait Listener: Send + Sync + 'static {
    fn hud(&self, h: Hud);
    fn touch(&self, fingers: Vec<Finger>);
    fn gesture(&self, trigger: &str);
    fn pad(&self, p: PadInfo);
    fn toggle_enabled(&self);
}

#[derive(Clone)]
struct Target { hwnd: isize, exe: String }
enum Job { Out(Output, Target), SlideOver, Run(Action, Target) }

#[derive(Clone)]
pub struct Engine { jobs: Sender<Job> }
impl Engine {
    pub fn start(cfg: Arc<RwLock<Config>>, on: Arc<dyn Listener>, ready: Receiver<()>) -> Engine {
        let (jobs, rx) = channel();
        hook::start();
        let l = on.clone();
        std::thread::spawn(move || worker(rx, l));
        let tx = jobs.clone();
        std::thread::spawn(move || { let _ = ready.recv(); input(cfg, on, tx) });
        Engine { jobs }
    }
    /// Try an action from the settings window, after a moment to switch to another app.
    pub fn test(&self, a: Action) {
        let tx = self.jobs.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1200));
            let _ = tx.send(Job::Run(a, target()));
        });
    }
}

fn now() -> u64 { unsafe { GetTickCount64() } }
fn target() -> Target { let (h, exe) = system::foreground(); Target { hwnd: h.0 as isize, exe } }
fn mods() -> Mods {
    Mods { ctrl: keys::held(0x11), alt: keys::held(0x12), shift: keys::held(0x10), win: keys::held(0x5B) || keys::held(0x5C) }
}

/// Listens to the touchpad. Nothing slow happens on this thread.
fn input(cfg: Arc<RwLock<Config>>, on: Arc<dyn Listener>, jobs: Sender<Job>) {
    let hwnd = unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("Static"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)
    };
    let Ok(hwnd) = hwnd else { return };
    if let Err(e) = touchpad::register(hwnd) { on.hud(Hud::Error { text: e.message() }) }

    let mut pads = touchpad::find_all();
    let mut rec = Recognizer::new(150.0, 90.0, cfg.read().unwrap().tuning.clone());
    let mut active = 0isize;
    let mut slide: Option<(Slide, Target)> = None;
    let mut who = target();
    let mut last_frame = 0u64;
    let mut timer = false;
    let tell = |pads: &[touchpad::Pad]| on.pad(match pads.first() {
        Some(p) => PadInfo { found: true, w: p.size_mm().0, h: p.size_mm().1 },
        None => PadInfo::default(),
    });
    tell(&pads);

    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.as_bool() {
        let mut events = vec![];
        match m.message {
            WM_INPUT_DEVICE_CHANGE => { pads = touchpad::find_all(); tell(&pads) }
            WM_INPUT => {
                let Some((dev, reports)) = touchpad::read(HRAWINPUT(m.lParam.0 as *mut _)) else { continue };
                let Some(pad) = pads.iter_mut().find(|p| p.handle == dev.0 as isize) else { continue };
                let (w, h) = pad.size_mm();
                let frames = touchpad::feed(pad, reports);
                let c = cfg.read().unwrap();
                if rec.idle() {
                    // Settings and the front app are only looked at between touches, so nothing changes mid-gesture.
                    who = target();
                    if active != dev.0 as isize || rec.tuning != c.tuning {
                        rec = Recognizer::new(w, h, c.tuning.clone());
                        active = dev.0 as isize;
                    }
                }
                if active != dev.0 as isize { continue }
                let held = mods();
                let bound = |t: &str| c.find(t, held, &who.exe).is_some();
                for r in frames {
                    last_frame = now();
                    on.touch(r.contacts.iter().map(|c| Finger { id: c.id, x: c.x / w, y: c.y / h }).collect());
                    events.extend(rec.feed(&Frame { ms: last_frame, contacts: r.contacts as Vec<Contact>, button: r.button }, &bound));
                }
                if !timer { unsafe { SetTimer(Some(hwnd), 1, 30, None) }; timer = true }
            }
            WM_TIMER => {
                let c = cfg.read().unwrap();
                let held = mods();
                let bound = |t: &str| c.find(t, held, &who.exe).is_some();
                let t = now();
                events = rec.tick(t, &bound);
                // The pad went quiet with a finger down (unplugged, or the PC slept): never leave the pointer stuck.
                if t - last_frame > 1500 { events.extend(rec.feed(&Frame { ms: t, ..Frame::default() }, &|_| false)) }
                if rec.idle() { unsafe { let _ = KillTimer(Some(hwnd), 1); } timer = false }
            }
            _ => {}
        }
        if m.message == WM_INPUT || m.message == WM_TIMER {
            let c = cfg.read().unwrap();
            hook::hold_pointer(rec.holds_pointer() && c.tuning.freeze_pointer);
            for e in events {
                match e {
                    Event::SwallowClick => hook::drop_next_click(),
                    Event::SlideStart(edge) => {
                        let len = if edge.vertical() { rec.h } else { rec.w };
                        slide = c.find(&edge.trigger(), mods(), &who.exe).map(|(b, fine)| (Slide::new(b.clone(), fine, len), who.clone()));
                        on.gesture(&edge.trigger());
                    }
                    Event::SlideMove(_, mm) => if let Some((s, t)) = &mut slide {
                        for o in s.feed(mm) { let _ = jobs.send(Job::Out(o, t.clone())); }
                    },
                    Event::SlideEnd(_) => { slide = None; let _ = jobs.send(Job::SlideOver); }
                    Event::Trigger(k) => {
                        on.gesture(&k);
                        if let Some((Binding::Tap { action }, _)) = c.find(&k, mods(), &who.exe) {
                            let _ = jobs.send(Job::Run(action.clone(), who.clone()));
                        }
                    }
                }
            }
        }
        unsafe { DispatchMessageW(&m) };
    }
}

/// Carries out what the input thread asks for.
fn worker(rx: Receiver<Job>, on: Arc<dyn Listener>) {
    unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
    let mut levels = Levels::new();
    // The level being slid, kept as a fraction so tiny moves aren't lost to rounding. None = it failed, don't nag.
    let mut current: Option<(Control, Option<f32>)> = None;
    let mut next: Option<Job> = None;
    loop {
        let job = match next.take() { Some(j) => j, None => match rx.recv() { Ok(j) => j, Err(_) => return } };
        match job {
            Job::SlideOver => { current = None; levels.forget() }
            Job::Out(Output::Level(c, mut d), t) => {
                // Brightness is slow to set: fold whatever has queued up meanwhile into one change.
                while let Ok(j) = rx.try_recv() {
                    match j { Job::Out(Output::Level(c2, d2), _) if c2 == c => d += d2, other => { next = Some(other); break } }
                }
                let hwnd = HWND(t.hwnd as *mut _);
                let fail = |e: String| { on.hud(Hud::Error { text: e }); None };
                let from = match current { Some((c2, v)) if c2 == c => v, _ => levels.get(c, &t.exe, hwnd).map_or_else(fail, Some) };
                let to = from.and_then(|v| {
                    let v = (v + d).clamp(0.0, 1.0);
                    levels.set(c, v, &t.exe, hwnd).map_or_else(fail, |_| Some(v))
                });
                current = Some((c, to));
                if let Some(value) = to { on.hud(Hud::Level { control: c, value, app: t.exe }) }
            }
            Job::Out(Output::Steps(c, n), _) => { steps(c, n); on.hud(Hud::Step { control: c, dir: n.signum() }) }
            Job::Out(Output::Run(a), t) | Job::Run(a, t) => run(&a, &t, &*on, 0),
        }
    }
}

fn steps(c: Control, n: i32) {
    let each = |up: &str, down: &str| for _ in 0..n.abs().min(20) { keys::press(if n > 0 { up } else { down }); };
    match c {
        Control::ScrollV => keys::wheel(n * 40, false, false),
        Control::ScrollH => keys::wheel(n * 40, true, false),
        Control::Zoom => keys::wheel(n * 120, false, true),
        Control::Seek => each("right", "left"),
        Control::Tabs => each("ctrl+tab", "ctrl+shift+tab"),
        Control::Desktops => each("ctrl+win+right", "ctrl+win+left"),
        Control::Undo => each("ctrl+y", "ctrl+z"),
        Control::Tracks => each("nexttrack", "prevtrack"),
        _ => {}
    }
}

fn run(a: &Action, t: &Target, on: &dyn Listener, depth: u8) {
    let r = match a {
        Action::None => Ok(()),
        Action::Keys { keys: k } => if keys::press(k) { Ok(()) } else { Err(format!("Unknown shortcut: {k}")) },
        Action::Open { target, args } => system::open(target, args),
        Action::Command { line } => system::command(line),
        Action::Text { text } => { keys::text(text); Ok(()) }
        Action::Wait { ms } => { std::thread::sleep(Duration::from_millis((*ms).min(10_000))); Ok(()) }
        Action::System { name } if name == "toggle_app" => { on.toggle_enabled(); Ok(()) }
        Action::System { name } => system::builtin(name, HWND(t.hwnd as *mut _)).map(|s| match s {
            system::Said::Nothing => {}
            system::Said::Muted(m) => on.hud(Hud::Toggle { name: "sound".into(), on: !m }),
            system::Said::MicMuted(m) => on.hud(Hud::Toggle { name: "mic".into(), on: !m }),
            system::Said::Pinned(p) => on.hud(Hud::Toggle { name: "pin".into(), on: p }),
        }),
        Action::Macro { steps } if depth < 3 => { for s in steps { run(s, t, on, depth + 1) } Ok(()) }
        Action::Macro { .. } => Err("Macros can't be nested this deep".into()),
    };
    if let Err(text) = r { on.hud(Hud::Error { text }) }
}
