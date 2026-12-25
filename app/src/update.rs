//! Keeps the program up to date from its GitHub releases: looks every few hours, downloads a newer setup file,
//! checks it against the fingerprint GitHub lists, and runs it once nobody is using the PC.
use crate::{setup, App};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use trackpad_core::version::newer;

const LATEST: &str = "https://api.github.com/repos/abanoubnasser1/advanced-trackpad/releases/latest";
const FILES: &str = "https://github.com/abanoubnasser1/advanced-trackpad/releases/download/";
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// Sooner after a failure: the PC may just have been offline.
const RETRY: Duration = Duration::from_secs(600);
const AWAY: Duration = Duration::from_secs(120);
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `state` is one of: "", checking, current, ready, installing, failed.
#[derive(Clone, Default, Serialize)]
pub struct Status { pub state: &'static str, pub version: String, pub error: String, #[serde(skip)] file: Option<PathBuf> }
#[derive(Default)]
pub struct Updates { status: Mutex<Status>, busy: Mutex<()> }

#[derive(Deserialize)]
struct Release { tag_name: String, assets: Vec<Asset> }
#[derive(Deserialize)]
struct Asset { name: String, browser_download_url: String, digest: Option<String> }

fn get(url: &str, limit: u64) -> Result<Option<Vec<u8>>, String> {
    use ureq::tls::{TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder().https_only(true).timeout_global(Some(Duration::from_secs(300)))
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build()).build().into();
    match agent.get(url).header("User-Agent", "advanced-trackpad").call() {
        Ok(mut r) => r.body_mut().with_config().limit(limit).read_to_vec().map(Some).map_err(|e| e.to_string()),
        Err(ureq::Error::StatusCode(404)) => Ok(None), // nothing released yet
        Err(e) => Err(e.to_string()),
    }
}

fn folder() -> Result<PathBuf, String> { Ok(setup::cache()?.join("updates")) }
fn fetch() -> Result<Option<(String, PathBuf)>, String> {
    let Some(body) = get(LATEST, 4 << 20)? else { return Ok(None) };
    let r: Release = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    if !newer(&r.tag_name, VERSION) { return Ok(None) }
    // A release that was only just made may not have its file yet.
    let Some(a) = r.assets.into_iter().find(|a| a.name.starts_with("Advanced-Trackpad-Setup-") && a.name.ends_with(".exe")) else { return Ok(None) };
    if !a.browser_download_url.starts_with(FILES) { return Err("The download isn't where it should be".into()) }
    let want = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or("The download has no fingerprint to check")?.to_lowercase();
    let bytes = get(&a.browser_download_url, 200 << 20)?.ok_or("The download is missing")?;
    let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if got != want { return Err("The download was damaged on the way".into()) }
    let dir = folder()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let version = r.tag_name.trim_start_matches(['v', 'V']).to_string();
    let file = dir.join("Advanced-Trackpad-Setup.exe");
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    Ok(Some((version, file)))
}

fn set(app: &AppHandle, s: Status) {
    *app.state::<Updates>().status.lock().unwrap() = s.clone();
    let _ = app.emit("update", s);
}
pub fn status(app: &AppHandle) -> Status { app.state::<Updates>().status.lock().unwrap().clone() }
pub fn check(app: &AppHandle) -> Status {
    let u = app.state::<Updates>();
    let _one = u.busy.lock().unwrap();
    if status(app).state == "ready" { return status(app) }
    set(app, Status { state: "checking", ..Default::default() });
    set(app, match fetch() {
        Ok(Some((version, file))) => Status { state: "ready", version, file: Some(file), ..Default::default() },
        Ok(None) => Status { state: "current", ..Default::default() },
        Err(error) => Status { state: "failed", error, ..Default::default() },
    });
    status(app)
}
/// Hands over to the new version's setup, which closes this one.
pub fn install(app: &AppHandle, open: bool) -> Result<(), String> {
    let s = status(app);
    let file = s.file.clone().ok_or("There's no update to install")?;
    let mut c = std::process::Command::new(file);
    c.args(["--silent", "--update"]);
    if open { c.arg("--open"); }
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    set(app, Status { state: "installing", ..s });
    // When it works, setup closes this program before it finishes. Still being here means that it didn't.
    let app = app.clone();
    std::thread::spawn(move || {
        let error = match child.wait().ok().and_then(|c| c.code()) {
            Some(0) => return,
            Some(setup::BLOCKED) => format!("(os error {})", setup::BLOCKED),
            c => format!("Setup stopped ({})", c.unwrap_or(-1)),
        };
        set(&app, Status { state: "failed", error, ..Default::default() });
    });
    Ok(())
}

fn idle() -> Duration {
    use windows::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}};
    let mut l = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut l).as_bool() { Duration::from_millis(GetTickCount().wrapping_sub(l.dwTime) as u64) } else { Duration::ZERO } }
}

pub fn start(app: AppHandle) {
    // A copy that isn't the installed one (a developer's build) leaves itself alone.
    let installed = std::env::current_exe().ok().zip(setup::installed_exe().ok()).is_some_and(|(a, b)| a == b);
    if !installed { return }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        let _ = std::fs::remove_dir_all(setup::scratch());
        // If a version was tried and this one is still running, it isn't tried again by itself.
        let tried = setup::cache().map(|c| c.join("update-tried.txt")).unwrap_or_default();
        let mut last: Option<Instant> = None;
        loop {
            if app.state::<App>().cfg.read().unwrap().auto_update {
                let gap = if status(&app).state == "failed" { RETRY } else { EVERY };
                if last.is_none_or(|t| t.elapsed() > gap) { check(&app); last = Some(Instant::now()); }
                let s = status(&app);
                if s.state == "ready" && idle() > AWAY && app.get_webview_window("settings").is_none()
                    && std::fs::read_to_string(&tried).unwrap_or_default() != s.version {
                    let _ = std::fs::write(&tried, &s.version);
                    let _ = install(&app, false);
                }
            }
            std::thread::sleep(Duration::from_secs(20));
        }
    });
}
