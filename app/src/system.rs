//! Windows, programs and the built-in actions.
use crate::{keys, levels};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn exe_of(pid: u32) -> String {
    if pid == 0 { return String::new() }
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if !ok { return String::new() }
        String::from_utf16_lossy(&buf[..n as usize]).rsplit('\\').next().unwrap_or("").to_string()
    }
}
pub fn foreground() -> (HWND, String) {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        (h, exe_of(pid))
    }
}

/// Programs with a window open, for the app picker.
pub fn open_apps() -> Vec<String> {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let list = &mut *(lp.0 as *mut Vec<String>);
        if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let name = exe_of(pid);
            if !name.is_empty() && !list.iter().any(|n| n.eq_ignore_ascii_case(&name)) { list.push(name) }
        }
        true.into()
    }
    let mut list: Vec<String> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize)); }
    list.sort_by_key(|s| s.to_lowercase());
    list
}

pub fn open(target: &str, args: &str) -> Result<(), String> {
    if target.trim().is_empty() { return Err("Nothing to open".into()) }
    let (t, a) = (HSTRING::from(target.trim()), HSTRING::from(args));
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), &t, &a, PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("Windows couldn't open {target}")) }
}

pub fn command(line: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", line]).creation_flags(NO_WINDOW)
        .spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// What a built-in action has to say on the overlay, if anything.
pub enum Said { Nothing, Muted(bool), MicMuted(bool), Pinned(bool) }

/// Built-in actions that are just a shortcut under a friendlier name.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("play_pause", "playpause"), ("next", "nexttrack"), ("previous", "prevtrack"), ("stop", "stop"),
    ("task_view", "win+tab"), ("show_desktop", "win+d"), ("screenshot", "win+shift+s"), ("quick_settings", "win+a"),
    ("notifications", "win+n"), ("search", "win+s"), ("settings", "win+i"), ("explorer", "win+e"), ("emoji", "win+."),
    ("clipboard", "win+v"), ("snap_left", "win+left"), ("snap_right", "win+right"),
    ("desktop_left", "ctrl+win+left"), ("desktop_right", "ctrl+win+right"), ("desktop_new", "ctrl+win+d"), ("desktop_close", "ctrl+win+f4"),
    ("close_window", "alt+f4"), ("new_tab", "ctrl+t"), ("close_tab", "ctrl+w"), ("reopen_tab", "ctrl+shift+t"),
    ("next_tab", "ctrl+tab"), ("previous_tab", "ctrl+shift+tab"), ("back", "browserback"), ("forward", "browserforward"),
    ("copy", "ctrl+c"), ("paste", "ctrl+v"), ("undo", "ctrl+z"), ("redo", "ctrl+y"),
];

pub fn builtin(name: &str, hwnd: HWND) -> Result<Said, String> {
    if let Some((_, k)) = SHORTCUTS.iter().find(|s| s.0 == name) {
        keys::press(k);
        return Ok(Said::Nothing);
    }
    let err = |e: windows::core::Error| e.message();
    unsafe {
        match name {
            "mute" => return levels::toggle_mute(false).map(Said::Muted),
            "mic_mute" => return levels::toggle_mute(true).map(Said::MicMuted),
            "middle_click" => keys::middle_click(),
            "lock" => windows::Win32::System::Shutdown::LockWorkStation().map_err(err)?,
            "sleep" => { windows::Win32::System::Power::SetSuspendState(false, false, false); }
            "display_off" => { PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(0xF170), LPARAM(2)).map_err(err)?; }
            "minimize" => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
            "maximize" => { let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); }
            "always_on_top" => {
                let on = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0;
                SetWindowPos(hwnd, Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).map_err(err)?;
                return Ok(Said::Pinned(on));
            }
            _ => return Err(format!("Unknown action: {name}")),
        }
    }
    Ok(Said::Nothing)
}
