//! Reads a Precision Touchpad's own reports through Raw Input, so fingers are seen before Windows turns them into a pointer.
use trackpad_core::gesture::Contact;
use std::ffi::c_void;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::{HANDLE, HWND, NTSTATUS};
use windows::Win32::UI::Input::*;

const GENERIC: u16 = 0x01;
const DIGITIZER: u16 = 0x0D;
const TOUCHPAD: u16 = 0x05;
const X: u16 = 0x30;
const Y: u16 = 0x31;
const TIP: u16 = 0x42;
const CONFIDENCE: u16 = 0x47;
const CONTACT_ID: u16 = 0x51;
const CONTACT_COUNT: u16 = 0x54;
const OK: NTSTATUS = HIDP_STATUS_SUCCESS;

pub fn register(hwnd: HWND) -> windows::core::Result<()> {
    let dev = RAWINPUTDEVICE { usUsagePage: DIGITIZER, usUsage: TOUCHPAD, dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, hwndTarget: hwnd };
    unsafe { RegisterRawInputDevices(&[dev], size_of::<RAWINPUTDEVICE>() as u32) }
}

struct Axis { min: i32, max: i32, mm: f32 }
impl Axis {
    fn new(c: &HIDP_VALUE_CAPS, fallback_mm: f32) -> Axis {
        // Unit exponent is a signed 4-bit number; the unit's low byte is 0x11 for centimetres and 0x13 for inches.
        let exp = match c.UnitsExp & 0xF { e @ 0..=7 => e as i32, e => e as i32 - 16 };
        let unit = match c.Units & 0xFF { 0x11 => 10.0, 0x13 => 25.4, _ => 0.0 };
        let mm = (c.PhysicalMax - c.PhysicalMin) as f32 * unit * 10f32.powi(exp);
        Axis { min: c.LogicalMin, max: c.LogicalMax, mm: if (30.0..400.0).contains(&mm) { mm } else { fallback_mm } }
    }
    fn mm(&self, v: u32) -> f32 {
        (v as i32 - self.min) as f32 / (self.max - self.min).max(1) as f32 * self.mm
    }
}

pub struct Pad {
    pub handle: isize,
    preparsed: Vec<u64>,
    fingers: Vec<u16>,
    x: Axis,
    y: Axis,
    has_confidence: bool,
    // A pad may spread one moment over several reports: the first carries the count, the rest say zero.
    expected: usize,
    seen: usize,
    contacts: Vec<Contact>,
}

pub struct Report { pub contacts: Vec<Contact>, pub button: bool }

impl Pad {
    pub fn open(handle: HANDLE) -> Option<Pad> {
        unsafe {
            let mut size = 0u32;
            GetRawInputDeviceInfoW(Some(handle), RIDI_PREPARSEDDATA, None, &mut size);
            if size == 0 { return None }
            let mut preparsed = vec![0u64; (size as usize).div_ceil(8)];
            let got = GetRawInputDeviceInfoW(Some(handle), RIDI_PREPARSEDDATA, Some(preparsed.as_mut_ptr() as *mut c_void), &mut size);
            if got == u32::MAX || got == 0 { return None }
            let pp = PHIDP_PREPARSED_DATA(preparsed.as_ptr() as isize);
            let mut caps = HIDP_CAPS::default();
            if HidP_GetCaps(pp, &mut caps) != OK || caps.UsagePage != DIGITIZER || caps.Usage != TOUCHPAD { return None }

            let mut n = caps.NumberInputValueCaps;
            let mut values = vec![HIDP_VALUE_CAPS::default(); n as usize];
            if n == 0 || HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut n, pp) != OK { return None }
            values.truncate(n as usize);
            let usage = |c: &HIDP_VALUE_CAPS| if c.IsRange { c.Anonymous.Range.UsageMin } else { c.Anonymous.NotRange.Usage };
            let find = |page, u| values.iter().filter(move |c| c.UsagePage == page && usage(c) == u);
            let mut fingers: Vec<u16> = find(DIGITIZER, CONTACT_ID).map(|c| c.LinkCollection).collect();
            fingers.sort_unstable();
            fingers.dedup();
            if fingers.is_empty() { return None }
            let x = Axis::new(find(GENERIC, X).next()?, 150.0);
            let y = Axis::new(find(GENERIC, Y).next()?, 90.0);

            let mut n = caps.NumberInputButtonCaps;
            let mut buttons = vec![HIDP_BUTTON_CAPS::default(); n as usize];
            let ok = n > 0 && HidP_GetButtonCaps(HidP_Input, buttons.as_mut_ptr(), &mut n, pp) == OK;
            let has_confidence = ok && buttons.iter().take(n as usize).any(|b| b.UsagePage == DIGITIZER && if b.IsRange {
                (b.Anonymous.Range.UsageMin..=b.Anonymous.Range.UsageMax).contains(&CONFIDENCE)
            } else { b.Anonymous.NotRange.Usage == CONFIDENCE });
            Some(Pad { handle: handle.0 as isize, preparsed, fingers, x, y, has_confidence, expected: 0, seen: 0, contacts: vec![] })
        }
    }
    pub fn size_mm(&self) -> (f32, f32) { (self.x.mm, self.y.mm) }

    fn value(&self, report: &[u8], page: u16, link: u16, usage: u16) -> Option<u32> {
        let mut v = 0;
        let pp = PHIDP_PREPARSED_DATA(self.preparsed.as_ptr() as isize);
        (unsafe { HidP_GetUsageValue(HidP_Input, page, Some(link), usage, &mut v, pp, report) } == OK).then_some(v)
    }
    fn pressed(&self, report: &mut [u8], page: u16, link: u16) -> Vec<u16> {
        let mut list = [0u16; 32];
        let mut n = list.len() as u32;
        let pp = PHIDP_PREPARSED_DATA(self.preparsed.as_ptr() as isize);
        if unsafe { HidP_GetUsages(HidP_Input, page, Some(link), list.as_mut_ptr(), &mut n, pp, report) } != OK { return vec![] }
        list[..n as usize].to_vec()
    }

    /// Feed one HID report; returns the whole moment once every finger of it has arrived.
    fn report(&mut self, report: &mut [u8]) -> Option<Report> {
        let count = self.value(report, DIGITIZER, 0, CONTACT_COUNT)? as usize;
        if count > 0 {
            self.expected = count;
            self.seen = 0;
            self.contacts.clear();
        } else if self.seen >= self.expected {
            return None;
        }
        for link in self.fingers.clone() {
            if self.seen >= self.expected { break }
            self.seen += 1;
            let on = self.pressed(report, DIGITIZER, link);
            if !on.contains(&TIP) { continue }
            let sure = !self.has_confidence || on.contains(&CONFIDENCE);
            let (Some(id), Some(x), Some(y)) = (self.value(report, DIGITIZER, link, CONTACT_ID),
                self.value(report, GENERIC, link, X), self.value(report, GENERIC, link, Y)) else { continue };
            self.contacts.push(Contact { id, x: self.x.mm(x), y: self.y.mm(y), sure });
        }
        if self.seen < self.expected { return None }
        let button = !self.pressed(report, 0x09, 0).is_empty();
        Some(Report { contacts: std::mem::take(&mut self.contacts), button })
    }
}

/// Unpack a WM_INPUT message into its device and raw reports.
pub fn read(input: HRAWINPUT) -> Option<(HANDLE, Vec<Vec<u8>>)> {
    unsafe {
        let head = size_of::<RAWINPUTHEADER>() as u32;
        let mut size = 0;
        GetRawInputData(input, RID_INPUT, None, &mut size, head);
        if size == 0 { return None }
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        if GetRawInputData(input, RID_INPUT, Some(buf.as_mut_ptr() as *mut c_void), &mut size, head) == u32::MAX { return None }
        let raw = &*(buf.as_ptr() as *const RAWINPUT);
        if raw.header.dwType != RIM_TYPEHID.0 { return None }
        let hid = &raw.data.hid;
        let (len, n) = (hid.dwSizeHid as usize, hid.dwCount as usize);
        let start = hid.bRawData.as_ptr() as usize - buf.as_ptr() as usize;
        if len == 0 || start + len * n > size as usize { return None }
        let bytes = std::slice::from_raw_parts(buf.as_ptr() as *const u8, size as usize);
        Some((raw.header.hDevice, bytes[start..start + len * n].chunks(len).map(<[u8]>::to_vec).collect()))
    }
}

pub fn feed(pad: &mut Pad, reports: Vec<Vec<u8>>) -> Vec<Report> {
    reports.into_iter().filter_map(|mut r| pad.report(&mut r)).collect()
}

/// Every Precision Touchpad connected right now.
pub fn find_all() -> Vec<Pad> {
    unsafe {
        let item = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0;
        GetRawInputDeviceList(None, &mut n, item);
        let mut list = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut n, item);
        if got == u32::MAX { return vec![] }
        list.iter().take(got as usize).filter(|d| d.dwType == RIM_TYPEHID).filter_map(|d| Pad::open(d.hDevice)).collect()
    }
}
