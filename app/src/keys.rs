//! Sending keys, text and wheel turns.
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub fn vk(name: &str) -> Option<u16> {
    let n = name.trim().to_ascii_lowercase();
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_alphanumeric() { return Some(c.to_ascii_uppercase() as u16) }
    }
    if let Some(f) = n.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&f) { return Some(0x6F + f) }
    }
    Some(match n.as_str() {
        "ctrl" => 0x11, "alt" => 0x12, "shift" => 0x10, "win" => 0x5B,
        "enter" => 0x0D, "tab" => 0x09, "esc" => 0x1B, "space" => 0x20, "backspace" => 0x08, "delete" => 0x2E, "insert" => 0x2D,
        "left" => 0x25, "up" => 0x26, "right" => 0x27, "down" => 0x28,
        "home" => 0x24, "end" => 0x23, "pageup" => 0x21, "pagedown" => 0x22, "printscreen" => 0x2C, "capslock" => 0x14,
        ";" => 0xBA, "=" | "plus" => 0xBB, "," => 0xBC, "-" => 0xBD, "." => 0xBE, "/" => 0xBF, "`" => 0xC0,
        "[" => 0xDB, "\\" => 0xDC, "]" => 0xDD, "'" => 0xDE,
        "volumemute" => 0xAD, "nexttrack" => 0xB0, "prevtrack" => 0xB1, "stop" => 0xB2, "playpause" => 0xB3,
        "browserback" => 0xA6, "browserforward" => 0xA7,
        _ => return None,
    })
}

fn key(vk: u16, up: bool) -> INPUT {
    let extended = matches!(vk, 0x21..=0x28 | 0x2C..=0x2E | 0x5B | 0x5C | 0xA6..=0xB7);
    let mut f = KEYBD_EVENT_FLAGS(0);
    if up { f |= KEYEVENTF_KEYUP }
    if extended { f |= KEYEVENTF_EXTENDEDKEY }
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: f, time: 0, dwExtraInfo: 0 } } }
}
fn send(v: &[INPUT]) { unsafe { SendInput(v, size_of::<INPUT>() as i32) }; }

pub fn held(vk: u16) -> bool { unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 } }

/// Modifiers the person is holding for a layer (Ctrl + slide) are lifted around the keys we send, then put back.
fn with_mods_lifted(keep: &[u16], events: Vec<INPUT>) {
    let pairs = [(0xA2, 0x11), (0xA3, 0x11), (0xA4, 0x12), (0xA5, 0x12), (0xA0, 0x10), (0xA1, 0x10), (0x5B, 0x5B), (0x5C, 0x5B)];
    let lifted: Vec<u16> = pairs.iter().filter(|(k, base)| held(*k) && !keep.contains(base)).map(|p| p.0).collect();
    let mut all: Vec<INPUT> = vec![];
    // A bare Alt or Win going up opens a menu; a dummy key in between stops that.
    if lifted.iter().any(|k| matches!(k, 0xA4 | 0xA5 | 0x5B | 0x5C)) { all.extend([key(0xE8, false), key(0xE8, true)]) }
    all.extend(lifted.iter().map(|k| key(*k, true)));
    all.extend(events);
    all.extend(lifted.iter().map(|k| key(*k, false)));
    send(&all);
}

/// Returns false when the shortcut has a name we don't know.
pub fn press(combo: &str) -> bool {
    let Some(codes) = combo.split('+').map(vk).collect::<Option<Vec<u16>>>() else { return false };
    let mut ev: Vec<INPUT> = codes.iter().map(|k| key(*k, false)).collect();
    ev.extend(codes.iter().rev().map(|k| key(*k, true)));
    with_mods_lifted(&[], ev);
    true
}

pub fn text(s: &str) {
    let ev = s.replace("\r\n", "\n").encode_utf16().flat_map(|u| {
        if u == 10 { return [key(0x0D, false), key(0x0D, true)] }
        [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|f| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: f, time: 0, dwExtraInfo: 0 } },
        })
    }).collect();
    with_mods_lifted(&[], ev);
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}
pub fn wheel(amount: i32, horizontal: bool, ctrl: bool) {
    let turn = mouse(if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL }, amount);
    let ev = if ctrl { vec![key(0x11, false), turn, key(0x11, true)] } else { vec![turn] };
    with_mods_lifted(&[], ev);
}
pub fn middle_click() { send(&[mouse(MOUSEEVENTF_MIDDLEDOWN, 0), mouse(MOUSEEVENTF_MIDDLEUP, 0)]) }
