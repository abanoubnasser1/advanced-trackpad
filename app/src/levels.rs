//! Things with a level: volumes, screen brightness and window opacity.
use trackpad_core::config::Control;
use serde::Deserialize;
use windows::core::Interface;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use wmi::WMIConnection;

type Res<T> = Result<T, String>;
fn e<E: std::fmt::Display>(x: E) -> String { x.to_string() }

fn device(flow: EDataFlow) -> Res<IMMDevice> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e)?;
        all.GetDefaultAudioEndpoint(flow, eConsole).map_err(e)
    }
}
fn endpoint(flow: EDataFlow) -> Res<IAudioEndpointVolume> { unsafe { device(flow)?.Activate(CLSCTX_ALL, None).map_err(e) } }

/// Returns the new state: true when muted.
pub fn toggle_mute(mic: bool) -> Res<bool> {
    unsafe {
        let v = endpoint(if mic { eCapture } else { eRender })?;
        let on = !v.GetMute().map_err(e)?.as_bool();
        v.SetMute(on, std::ptr::null()).map_err(e)?;
        Ok(on)
    }
}

/// The audio streams of a program, matched by file name because browsers play sound from a helper process.
fn app_streams(exe: &str) -> Res<Vec<ISimpleAudioVolume>> {
    unsafe {
        let m: IAudioSessionManager2 = device(eRender)?.Activate(CLSCTX_ALL, None).map_err(e)?;
        let list = m.GetSessionEnumerator().map_err(e)?;
        let mut out = vec![];
        for i in 0..list.GetCount().map_err(e)? {
            let Ok(s) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if crate::system::exe_of(s.GetProcessId().unwrap_or(0)).eq_ignore_ascii_case(exe) {
                if let Ok(v) = s.cast() { out.push(v) }
            }
        }
        if out.is_empty() { Err(format!("{exe} isn't playing any sound")) } else { Ok(out) }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WmiMonitorBrightness { current_brightness: u8 }
#[derive(Deserialize)]
struct WmiMonitorBrightnessMethods { #[serde(rename = "__Path")] path: String }
#[derive(serde::Serialize)]
#[serde(rename_all = "PascalCase")]
struct SetBrightness { timeout: u32, brightness: u8 }

/// External monitors that accept brightness over their cable (DDC/CI), used when there's no built-in screen.
fn each_external(mut f: impl FnMut(windows::Win32::Foundation::HANDLE) -> bool) -> bool {
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let mut p = Default::default();
        let _ = GetCursorPos(&mut p);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut n = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(mon, &mut n).is_err() || n == 0 { return false }
        let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
        if GetPhysicalMonitorsFromHMONITOR(mon, &mut list).is_err() { return false }
        let ok = list.iter().map(|m| f(m.hPhysicalMonitor)).fold(false, |a, b| a | b);
        let _ = DestroyPhysicalMonitors(&list);
        ok
    }
}

pub struct Levels { wmi: Option<WMIConnection>, last_brightness: Option<u8> }

impl Levels {
    /// COM has to be ready on this thread first.
    pub fn new() -> Self { Levels { wmi: WMIConnection::with_namespace_path("ROOT\\WMI").ok(), last_brightness: None } }

    pub fn get(&mut self, c: Control, exe: &str, hwnd: HWND) -> Res<f32> {
        unsafe {
            match c {
                Control::Volume => endpoint(eRender)?.GetMasterVolumeLevelScalar().map_err(e),
                Control::MicVolume => endpoint(eCapture)?.GetMasterVolumeLevelScalar().map_err(e),
                Control::AppVolume => app_streams(exe)?[0].GetMasterVolume().map_err(e),
                Control::Brightness => {
                    let built_in: Vec<WmiMonitorBrightness> = self.wmi.as_ref().and_then(|w| w.query().ok()).unwrap_or_default();
                    if let Some(b) = built_in.first() { return Ok(b.current_brightness as f32 / 100.0) }
                    let mut v = None;
                    each_external(|m| {
                        let (mut lo, mut now, mut hi) = (0, 0, 0);
                        let ok = windows::Win32::Devices::Display::GetMonitorBrightness(m, &mut lo, &mut now, &mut hi) != 0 && hi > lo;
                        if ok { v = Some((now - lo) as f32 / (hi - lo) as f32) }
                        ok
                    });
                    v.ok_or("This screen doesn't let Windows change its brightness".into())
                }
                Control::WindowOpacity => {
                    let layered = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0;
                    let mut a = 255u8;
                    if layered { let _ = GetLayeredWindowAttributes(hwnd, None, Some(&mut a), None); }
                    Ok(a as f32 / 255.0)
                }
                _ => Err("not a level".into()),
            }
        }
    }

    pub fn set(&mut self, c: Control, v: f32, exe: &str, hwnd: HWND) -> Res<()> {
        unsafe {
            match c {
                Control::Volume | Control::MicVolume => {
                    let ep = endpoint(if c == Control::Volume { eRender } else { eCapture })?;
                    ep.SetMasterVolumeLevelScalar(v, std::ptr::null()).map_err(e)?;
                    if v > 0.0 && ep.GetMute().map_err(e)?.as_bool() { ep.SetMute(false, std::ptr::null()).map_err(e)? }
                    Ok(())
                }
                Control::AppVolume => app_streams(exe)?.iter().try_for_each(|s| s.SetMasterVolume(v, std::ptr::null()).map_err(e)),
                Control::Brightness => {
                    let pct = (v * 100.0).round() as u8;
                    if self.last_brightness == Some(pct) { return Ok(()) }
                    self.last_brightness = Some(pct);
                    if let Some(w) = &self.wmi {
                        let screens: Vec<WmiMonitorBrightnessMethods> =
                            w.raw_query("SELECT __Path FROM WmiMonitorBrightnessMethods").unwrap_or_default();
                        if !screens.is_empty() {
                            for s in screens {
                                w.exec_instance_method::<WmiMonitorBrightnessMethods, ()>(s.path, "WmiSetBrightness", SetBrightness { timeout: 0, brightness: pct }).map_err(e)?;
                            }
                            return Ok(());
                        }
                    }
                    let ok = each_external(|m| {
                        use windows::Win32::Devices::Display::*;
                        let (mut lo, mut now, mut hi) = (0, 0, 0);
                        GetMonitorBrightness(m, &mut lo, &mut now, &mut hi) != 0
                            && SetMonitorBrightness(m, lo + ((hi - lo) as f32 * v).round() as u32) != 0
                    });
                    if ok { Ok(()) } else { Err("This screen doesn't let Windows change its brightness".into()) }
                }
                Control::WindowOpacity => {
                    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
                    // Never let a window vanish completely.
                    SetLayeredWindowAttributes(hwnd, COLORREF(0), (v.max(0.2) * 255.0) as u8, LWA_ALPHA).map_err(e)
                }
                _ => Err("not a level".into()),
            }
        }
    }
    pub fn forget(&mut self) { self.last_brightness = None }
}
