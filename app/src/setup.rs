//! Installing and removing. The download is the program itself: run from a file with "setup" in its name it shows
//! ui/setup.html, copies itself to the user's own programs folder and starts from there. No administrator rights.
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HANDLE};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

const NAME: &str = "Advanced Trackpad";
const EXE: &str = "advanced-trackpad.exe";
pub const ID: &str = "com.abanoubnasser.advanced-trackpad";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Advanced Trackpad";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { App, Install, Remove }
pub fn arg(name: &str) -> bool { std::env::args().skip(1).any(|a| a == name) }
pub fn mode() -> Mode {
    if arg("--uninstall") { return Mode::Remove }
    let name = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())).unwrap_or_default();
    if name.contains("setup") { Mode::Install } else { Mode::App }
}

fn known(id: &GUID) -> Result<PathBuf, String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None::<HANDLE>).map_err(|e| e.message())?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from).map_err(|e| e.to_string())
    }
}
fn local() -> Result<PathBuf, String> { known(&FOLDERID_LocalAppData) }
fn dir() -> Result<PathBuf, String> { Ok(local()?.join("Programs").join(NAME)) }
/// What Windows answers when Smart App Control, or a company's own rules, won't let a program run.
pub const BLOCKED: i32 = 4551;
pub fn exit_code(r: &Result<(), String>) -> i32 {
    match r { Ok(()) => 0, Err(e) if e.contains("os error 4551") => BLOCKED, Err(_) => 1 }
}
pub fn installed_exe() -> Result<PathBuf, String> { Ok(dir()?.join(EXE)) }
/// Downloads and the browser's cache; nothing the user made.
pub fn cache() -> Result<PathBuf, String> { Ok(local()?.join(ID)) }
/// The setup window keeps its browser files apart from the program's, which may be running.
pub fn scratch() -> PathBuf { std::env::temp_dir().join("advanced-trackpad-setup") }
fn link(folder: &GUID) -> Result<PathBuf, String> { Ok(known(folder)?.join(format!("{NAME}.lnk"))) }

fn write(key: &str, name: &str, value: &str) -> Result<(), String> {
    let w: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(w.as_ptr() as _), (w.len() * 2) as u32) }.ok().map_err(|e| e.message())
}
fn write_number(key: &str, name: &str, value: u32) -> Result<(), String> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some(&value as *const u32 as _), 4) }.ok().map_err(|e| e.message())
}
fn read(key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 512];
    let mut n = (b.len() * 2) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}

/// Starting with Windows, for this user only. Task Manager can switch the entry off without removing it.
pub fn startup() -> bool {
    let mut b = [0u8; 12];
    let mut n = b.len() as u32;
    let known = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN_APPROVED), &HSTRING::from(NAME), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.is_ok();
    read(RUN, NAME).is_some() && !(known && b[0] & 1 == 1)
}
pub fn set_startup(on: bool) -> Result<(), String> {
    unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN_APPROVED), &HSTRING::from(NAME)); }
    if on { return write(RUN, NAME, &format!("\"{}\" --quiet", installed_exe()?.display())) }
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(NAME)) };
    if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { r.ok().map_err(|e| e.message()) }
}

fn shortcut(at: &Path, target: &Path) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let make = || -> windows::core::Result<()> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(target.as_os_str()))?;
            l.SetWorkingDirectory(&HSTRING::from(target.parent().unwrap_or(target).as_os_str()))?;
            l.SetDescription(&HSTRING::from("Controls on the edges of your touchpad"))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_os_str()), true)
        };
        make().map_err(|e| e.message())
    }
}

/// Closes every running copy but this one.
fn stop_running() {
    let _ = Command::new("taskkill").args(["/F", "/IM", EXE, "/FI", &format!("PID ne {}", std::process::id())]).creation_flags(NO_WINDOW).output();
}
fn insist<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..30 {
        if let Ok(v) = f() { return Ok(v) }
        std::thread::sleep(Duration::from_millis(200));
    }
    f()
}
fn start(args: &[&str]) -> Result<(), String> {
    let exe = installed_exe()?;
    Command::new(&exe).args(args).current_dir(exe.parent().unwrap()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Info { remove: bool, version: &'static str, installed: Option<String>, desktop: bool, startup: bool }
pub fn info() -> Info {
    let installed = installed_exe().ok().filter(|p| p.exists()).and_then(|_| read(UNINSTALL, "DisplayVersion"));
    let fresh = installed.is_none();
    Info {
        remove: mode() == Mode::Remove, version: env!("CARGO_PKG_VERSION"), installed,
        desktop: fresh || link(&FOLDERID_Desktop).is_ok_and(|p| p.exists()), startup: fresh || startup(),
    }
}

/// `choices` is (desktop icon, start with Windows). An update passes None, and leaves both as they are.
pub fn install(choices: Option<(bool, bool)>, open: bool) -> Result<(), String> {
    let (dir, exe) = (dir()?, installed_exe()?);
    let new = exe.with_extension("new");
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Read and written rather than copied: a copy would keep the "came from the internet" mark, and Windows would
    // ask about it at every start.
    let bytes = std::fs::read(me).map_err(|e| e.to_string())?;
    std::fs::write(&new, &bytes).map_err(|e| e.to_string())?;
    // Smart App Control can let the setup file run and still refuse the copy. Finding out before anything is
    // replaced keeps a working version working.
    if let Err(e) = Command::new(&new).arg("--probe").current_dir(&dir).status() {
        let _ = insist(|| std::fs::remove_file(&new));
        let _ = std::fs::remove_dir(&dir); // only goes if it's empty
        return Err(e.to_string());
    }
    stop_running();
    if let Err(e) = insist(|| std::fs::rename(&new, &exe)) {
        let _ = std::fs::remove_file(&new);
        if exe.exists() { let _ = start(&["--quiet"]); }
        return Err(e.to_string());
    }
    let path = exe.to_string_lossy();
    for (k, v) in [
        ("DisplayName", NAME), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", "Abanoub Nasser"), ("DisplayIcon", &path),
        ("InstallLocation", &dir.to_string_lossy()), ("URLInfoAbout", "https://abanoubnasser.com/AdvancedTrackpad"),
        ("UninstallString", &format!("\"{path}\" --uninstall")), ("QuietUninstallString", &format!("\"{path}\" --uninstall --silent")),
    ] { write(UNINSTALL, k, v)?; }
    write_number(UNINSTALL, "EstimatedSize", (bytes.len() / 1024) as u32)?;
    write_number(UNINSTALL, "NoModify", 1)?;
    write_number(UNINSTALL, "NoRepair", 1)?;
    let mut args = vec!["--installed"];
    if !open { args.push("--quiet") }
    if let Some((desktop, with_windows)) = choices {
        shortcut(&link(&FOLDERID_Programs)?, &exe)?;
        let icon = link(&FOLDERID_Desktop)?;
        if desktop { shortcut(&icon, &exe)? } else { let _ = std::fs::remove_file(icon); }
        set_startup(with_windows)?;
    }
    start(&args)
}

pub fn open_installed() -> Result<(), String> { start(&[]) }

pub fn remove(settings: bool) -> Result<(), String> {
    stop_running();
    for f in [&FOLDERID_Programs, &FOLDERID_Desktop] { let _ = std::fs::remove_file(link(f)?); }
    let _ = set_startup(false);
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL)); }
    let c = cache()?;
    if c.exists() { let _ = insist(|| std::fs::remove_dir_all(&c)); }
    if settings {
        let s = known(&FOLDERID_RoamingAppData)?.join(ID);
        if s.exists() { std::fs::remove_dir_all(s).map_err(|e| e.to_string())? }
    }
    Ok(())
}
/// A program can't delete its own file while it runs, so a command that waits for it to close does.
/// The paths go in as variables, so nothing in a folder's name can be read as a command.
pub fn delete_self_on_exit() {
    let (Ok(dir), Ok(exe)) = (dir(), installed_exe()) else { return };
    let _ = Command::new("cmd").raw_arg(r#"/D /C "ping -n 4 127.0.0.1 >nul & del /F /Q "%AT_EXE%" & rmdir "%AT_DIR%" & rmdir /S /Q "%AT_TMP%"""#)
        .env("AT_EXE", exe).env("AT_DIR", dir).env("AT_TMP", scratch()).current_dir(std::env::temp_dir()).creation_flags(NO_WINDOW).spawn();
}

/// Everything here draws with WebView2. Windows 11 has it; an old Windows 10 may not.
pub fn has_webview() -> bool {
    if tauri::webview_version().is_ok() { return true }
    use windows::Win32::UI::WindowsAndMessaging::*;
    let text = HSTRING::from("Advanced Trackpad needs Microsoft's free WebView2, and this PC doesn't have it.\n\nDownload it from Microsoft now? Install it, then open this file again.");
    let yes = unsafe { MessageBoxW(None, &text, &HSTRING::from(NAME), MB_YESNO | MB_ICONINFORMATION) } == IDYES;
    if yes { unsafe { ShellExecuteW(None, windows::core::w!("open"), windows::core::w!("https://go.microsoft.com/fwlink/p/?LinkId=2124703"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL); } }
    false
}
