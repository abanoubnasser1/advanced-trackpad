#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(not(windows))]
compile_error!("Advanced Trackpad runs on Windows only. The trackpad-core crate builds and tests anywhere.");

mod engine;
mod hook;
mod keys;
mod levels;
mod setup;
mod system;
mod touchpad;
mod update;

use engine::{Engine, Finger, Hud, Listener, PadInfo};
use trackpad_core::config::{Action, Config, Control};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, Wry};
use tauri_plugin_dialog::DialogExt;

struct App {
    cfg: Arc<RwLock<Config>>,
    path: PathBuf,
    pad: Mutex<PadInfo>,
    engine: Engine,
    toggle: CheckMenuItem<Wry>,
    ui: Arc<Ui>,
}

#[derive(Serialize)]
struct Snapshot { config: Config, defaults: Config, pad: PadInfo, autostart: bool, version: String, update: update::Status }

/// Written to a second file first, so a crash half-way can't lose the settings.
fn save(path: &PathBuf, c: &Config) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(c).unwrap()).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
}
fn load(path: &PathBuf) -> Config {
    let Ok(text) = std::fs::read_to_string(path) else { return Config::default() };
    Config::parse(&text).unwrap_or_else(|_| {
        // Unreadable settings are set aside, not thrown away.
        let _ = std::fs::rename(path, path.with_extension("broken.json"));
        Config::default()
    })
}
fn apply(app: &AppHandle, mut c: Config) -> Result<(), String> {
    let s = app.state::<App>();
    c.sanitise();
    save(&s.path, &c)?;
    let _ = s.toggle.set_checked(c.enabled);
    let old = std::mem::replace(&mut *s.cfg.write().unwrap(), c.clone());
    let new_look = old.hud != c.hud;
    let _ = app.emit("config", c);
    // Not on this thread: it can be the one the overlay's window belongs to, and would wait for itself.
    if new_look { let ui = s.ui.clone(); std::thread::spawn(move || ui.hud(Hud::Preview)); }
    Ok(())
}

#[tauri::command]
fn snapshot(app: AppHandle, s: State<App>) -> Snapshot {
    Snapshot {
        config: s.cfg.read().unwrap().clone(), defaults: Config::default(), pad: s.pad.lock().unwrap().clone(),
        autostart: setup::startup(), version: app.package_info().version.to_string(), update: update::status(&app),
    }
}
#[tauri::command]
fn set_config(app: AppHandle, config: Config) -> Result<(), String> { apply(&app, config) }
#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> { setup::set_startup(on) }
#[tauri::command]
fn open_apps() -> Vec<String> { system::open_apps() }
#[tauri::command]
fn try_action(s: State<App>, action: Action) { s.engine.test(action) }
#[tauri::command]
fn open_link(which: &str) -> Result<(), String> {
    system::open(match which {
        "touchpad" => "ms-settings:devices-touchpad",
        "site" => "https://abanoubnasser.com/AdvancedTrackpad",
        "me" => "https://abanoubnasser.com/",
        "source" => "https://github.com/abanoubnasser1/advanced-trackpad",
        _ => return Err("Unknown link".into()),
    }, "")
}
#[tauri::command]
async fn pick_program(app: AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_file().map(|f| f.to_string())
}
#[tauri::command]
async fn export_config(app: AppHandle) -> Result<bool, String> {
    let Some(f) = app.dialog().file().set_file_name("advanced-trackpad-settings.json").add_filter("JSON", &["json"]).blocking_save_file() else { return Ok(false) };
    let c = app.state::<App>().cfg.read().unwrap().clone();
    save(&f.into_path().map_err(|e| e.to_string())?, &c).map(|_| true)
}
/// Read a settings file and hand it to the settings window, which asks before using it: it can hold commands to run.
#[tauri::command]
async fn read_import(app: AppHandle) -> Result<Option<Config>, String> {
    let Some(f) = app.dialog().file().add_filter("JSON", &["json"]).blocking_pick_file() else { return Ok(None) };
    let text = std::fs::read_to_string(f.into_path().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Config::parse(&text).map(Some)
}

#[tauri::command(async)]
fn check_update(app: AppHandle) -> update::Status { update::check(&app) }
#[tauri::command(async)]
fn install_update(app: AppHandle) -> Result<(), String> { update::install(&app, true) }

#[tauri::command]
fn setup_info() -> setup::Info { setup::info() }
/// The page calls this once it has drawn itself. Until then the window would only be a black box.
#[tauri::command]
fn setup_ready(window: tauri::WebviewWindow) { let _ = window.show(); let _ = window.set_focus(); }
#[tauri::command(async)]
fn setup_install(desktop: bool, startup: bool) -> Result<(), String> { setup::install(Some((desktop, startup)), false) }
#[tauri::command(async)]
fn setup_remove(settings: bool) -> Result<(), String> { setup::remove(settings) }
#[tauri::command]
fn setup_close(app: AppHandle, open: bool, removed: bool) {
    if open { let _ = setup::open_installed(); }
    if removed { setup::delete_self_on_exit() }
    app.exit(0);
}

/// `hud_until`: when the overlay is due to go. None while it's hidden.
struct Ui { app: AppHandle, hud_until: Arc<Mutex<Option<Instant>>>, last_touch: Mutex<Instant> }
impl Listener for Ui {
    fn hud(&self, h: Hud) {
        let (show, position, scale) = {
            let s = self.app.state::<App>();
            let c = s.cfg.read().unwrap();
            (c.hud.show, c.hud.position.clone(), c.hud.scale)
        };
        // Scrolling shows its own result.
        let scroll = matches!(h, Hud::Step { control: Control::ScrollV | Control::ScrollH, .. });
        if !show || scroll { return }
        let Some(w) = self.app.get_webview_window("hud") else { return };
        let preview = matches!(h, Hud::Preview);
        let _ = w.emit("hud", h);
        let mut until = self.hud_until.lock().unwrap();
        let was = until.replace(Instant::now() + Duration::from_millis(1400));
        // Already up: it only had to be given more time.
        if was.is_some() && !preview { return }
        place_hud(&w, &position, scale);
        if was.is_some() { return }
        let until = self.hud_until.clone();
        std::thread::spawn(move || loop {
            let mut due = until.lock().unwrap();
            let left = due.map_or(Duration::ZERO, |t| t.saturating_duration_since(Instant::now()));
            if left.is_zero() { hide_hud(&w); *due = None; return }
            drop(due);
            std::thread::sleep(left);
        });
    }
    fn touch(&self, fingers: Vec<Finger>) {
        // Only the settings window draws fingers; don't send any while it's closed.
        let Some(w) = self.app.get_webview_window("settings") else { return };
        let mut last = self.last_touch.lock().unwrap();
        if !fingers.is_empty() && last.elapsed() < Duration::from_millis(14) { return }
        *last = Instant::now();
        let _ = w.emit("touch", fingers);
    }
    fn gesture(&self, trigger: &str) {
        if let Some(w) = self.app.get_webview_window("settings") { let _ = w.emit("gesture", trigger); }
    }
    fn pad(&self, p: PadInfo) {
        *self.app.state::<App>().pad.lock().unwrap() = p.clone();
        let _ = self.app.emit("pad", p);
    }
    fn toggle_enabled(&self) { toggle(&self.app) }
}
fn toggle(app: &AppHandle) {
    let mut c = app.state::<App>().cfg.read().unwrap().clone();
    c.enabled = !c.enabled;
    let _ = apply(app, c);
}

/// Lets the overlay play its tick without being clicked first. Both windows must be given the same arguments.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";
const HUD: (f64, f64) = (340.0, 110.0);
/// On the screen the pointer is on, shown without taking the focus from the app in front.
fn place_hud(w: &tauri::WebviewWindow, position: &str, scale: f32) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
    let mon = w.cursor_position().ok().and_then(|p| w.monitor_from_point(p.x, p.y).ok().flatten()).or(w.primary_monitor().ok().flatten());
    if let Some(m) = mon {
        let k = m.scale_factor() * scale as f64;
        let (ww, hh) = (HUD.0 * k, HUD.1 * k);
        let (o, s) = (m.position(), m.size());
        let gap = 56.0 * m.scale_factor();
        let x = match position { "left" => gap, "right" => s.width as f64 - ww - gap, _ => (s.width as f64 - ww) / 2.0 };
        let y = match position { "top" => gap / 2.0, "left" | "right" | "center" => (s.height as f64 - hh) / 2.0, _ => s.height as f64 - hh - gap };
        let _ = w.set_size(tauri::PhysicalSize::new(ww as u32, hh as u32));
        let _ = w.set_position(tauri::PhysicalPosition::new(o.x + x as i32, o.y + y as i32));
    }
    if let Ok(h) = w.hwnd() { unsafe { let _ = ShowWindow(windows::Win32::Foundation::HWND(h.0 as _), SW_SHOWNOACTIVATE); } }
}

/// Not `w.hide()`: Tauri didn't show this window itself, takes it for hidden already, and would do nothing.
fn hide_hud(w: &tauri::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if let Ok(h) = w.hwnd() { unsafe { let _ = ShowWindow(windows::Win32::Foundation::HWND(h.0 as _), SW_HIDE); } }
}

fn settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    // Building a window from a menu or tray callback on Windows can lock up, so it's done from a thread of its own.
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html".into()))
            .additional_browser_args(BROWSER_ARGS)
            .title("Advanced Trackpad").inner_size(1080.0, 720.0).min_inner_size(940.0, 600.0)
            .decorations(false).shadow(true).background_color(tauri::window::Color(0, 0, 0, 255)).center().build();
    });
}

/// The setup window, which is also the one that removes the program.
fn run_setup() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![setup_info, setup_ready, setup_install, setup_remove, setup_close, open_link])
        .setup(|app| {
            let w = WebviewWindowBuilder::new(app, "setup", WebviewUrl::App("setup.html".into())).additional_browser_args(BROWSER_ARGS).data_directory(setup::scratch())
                .title("Advanced Trackpad setup").inner_size(760.0, 500.0).resizable(false).maximizable(false).decorations(false).shadow(true)
                .background_color(tauri::window::Color(0, 0, 0, 255)).center().visible(false).build()?;
            // If the page never gets that far, show the window anyway rather than leave someone waiting for nothing.
            std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(45)); let _ = w.show(); });
            Ok(())
        })
        .run(tauri::generate_context!()).expect("The setup window couldn't open");
}

fn main() {
    // Setup asks its fresh copy to start and stop, to see whether Windows allows it.
    if setup::arg("--probe") { return }
    let mode = setup::mode();
    if mode != setup::Mode::App && setup::arg("--silent") {
        let r = match mode {
            setup::Mode::Install => setup::install((!setup::arg("--update")).then_some((true, true)), setup::arg("--open")),
            _ => setup::remove(false).map(|_| setup::delete_self_on_exit()),
        };
        std::process::exit(setup::exit_code(&r));
    }
    if !setup::has_webview() { return }
    if mode != setup::Mode::App { return run_setup() }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| settings(app)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            snapshot, set_config, set_autostart, open_apps, try_action, open_link, pick_program, export_config, read_import,
            check_update, install_update
        ])
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let path = dir.join("settings.json");
            let first_run = !path.exists();
            let cfg = Arc::new(RwLock::new(load(&path)));
            // Saved right away, or every quiet start would look like the first one and open the settings.
            if first_run { let _ = save(&path, &cfg.read().unwrap()); }

            let toggle_item = CheckMenuItem::with_id(app, "toggle", "Enabled", true, cfg.read().unwrap().enabled, None::<&str>)?;
            let menu = Menu::with_items(app, &[
                &MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?, &toggle_item,
                &PredefinedMenuItem::separator(app)?, &MenuItem::with_id(app, "quit", "Quit Advanced Trackpad", true, None::<&str>)?,
            ])?;
            TrayIconBuilder::with_id("tray").icon(app.default_window_icon().unwrap().clone()).tooltip("Advanced Trackpad").menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "settings" => settings(app),
                    "toggle" => toggle(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    settings(t.app_handle())
                })
                .build(app)?;

            let hud = WebviewWindowBuilder::new(app, "hud", WebviewUrl::App("hud.html".into()))
                .additional_browser_args(BROWSER_ARGS).title("Advanced Trackpad overlay").inner_size(HUD.0, HUD.1).decorations(false).transparent(true).shadow(false).resizable(false)
                .always_on_top(true).skip_taskbar(true).focused(false).focusable(false).visible(false).build()?;
            let _ = hud.set_ignore_cursor_events(true);

            let ui = Arc::new(Ui { app: app.handle().clone(), hud_until: Arc::default(), last_touch: Mutex::new(Instant::now()) });
            // The engine reports to App straight away, so App has to be in place before its threads look for it.
            let (ready, wait) = std::sync::mpsc::channel::<()>();
            let engine = Engine::start(cfg.clone(), ui.clone(), wait);
            app.manage(App { cfg, path, pad: Mutex::default(), engine, toggle: toggle_item, ui });
            let _ = ready.send(());
            app.manage(update::Updates::default());
            update::start(app.handle().clone());

            if !setup::arg("--quiet") || (first_run && !setup::arg("--installed")) { settings(app.handle()) }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Advanced Trackpad couldn't start")
        .run(|_, e| {
            // Closing the settings window leaves Advanced Trackpad running in the tray.
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = e { api.prevent_exit() }
        });
}
