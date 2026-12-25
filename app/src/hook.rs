//! Keeps the pointer still during a slide and drops the click Windows makes for a corner tap.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::*;

static HOLD: AtomicBool = AtomicBool::new(false);
static DROP_CLICK_UNTIL: AtomicU64 = AtomicU64::new(0);
static DROP_UP: AtomicBool = AtomicBool::new(false);

pub fn hold_pointer(on: bool) { HOLD.store(on, Relaxed) }
pub fn drop_next_click() { DROP_CLICK_UNTIL.store(unsafe { GetTickCount64() } + 350, Relaxed) }

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lp.0 as *const MSLLHOOKSTRUCT);
        if info.flags & LLMHF_INJECTED == 0 {
            let drop = match wp.0 as u32 {
                WM_MOUSEMOVE => HOLD.load(Relaxed),
                WM_LBUTTONDOWN if GetTickCount64() < DROP_CLICK_UNTIL.load(Relaxed) => {
                    DROP_CLICK_UNTIL.store(0, Relaxed);
                    DROP_UP.store(true, Relaxed);
                    true
                }
                WM_LBUTTONUP => DROP_UP.swap(false, Relaxed),
                _ => false,
            };
            if drop { return LRESULT(1) }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// The hook gets a thread to itself: anything slow here would make every mouse on the PC lag.
pub fn start() {
    std::thread::spawn(|| unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        if SetWindowsHookExW(WH_MOUSE_LL, Some(hook), Some(module.into()), 0).is_err() { return }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
    });
}
