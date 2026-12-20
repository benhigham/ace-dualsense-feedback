//! Windows calls: the controller over HID, ACE's telemetry pages, speech and exit handling.
//! Carried over from the trigger-feel prototype (issues #9 and #15). Issue #10 reads more of the
//! physics page, polls it on its own thread, and gives the audio thread real-time priority.

use crate::report::{self, Input, OFF, Out, TAG};
use crate::tele::{Derive, Frame};
use std::time::{Duration, Instant};
use crate::Controller;
use std::sync::mpsc;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Speech::ISpVoice;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::core::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// ---------- HID ----------

struct Found {
    path: String,
    output_len: usize,
}

fn device_paths() -> Vec<String> {
    let mut found = vec![];
    unsafe {
        let guid = HidD_GetHidGuid();
        let Ok(set) = SetupDiGetClassDevsW(Some(&guid), None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) else {
            return found;
        };
        for index in 0.. {
            let mut iface =
                SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(set, None, &guid, index, &mut iface).is_err() {
                break;
            }
            let mut buf = [0u64; 256];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let size = size_of_val(&buf) as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &iface, Some(detail), size, None, None).is_ok() {
                let path = PCWSTR(&raw const (*detail).DevicePath as *const u16);
                found.push(path.to_string().unwrap_or_default());
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    found
}

fn open(path: &str, access: u32) -> Result<HANDLE> {
    let p = wide(path);
    unsafe {
        CreateFileW(
            PCWSTR(p.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
}

/// USB DualSense (and Edge) controllers. Bluetooth is out of scope for v1.
fn find() -> Option<Found> {
    for path in device_paths() {
        let Ok(h) = open(&path, 0) else { continue };
        let mut hit = None;
        unsafe {
            let mut attr = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
            let sony = HidD_GetAttributes(h, &mut attr) != 0
                && attr.VendorID == 0x054C
                && [0x0CE6, 0x0DF2].contains(&attr.ProductID);
            let mut pre = PHIDP_PREPARSED_DATA::default();
            if sony && HidD_GetPreparsedData(h, &mut pre) != 0 {
                let mut caps = HIDP_CAPS::default();
                let _ = HidP_GetCaps(pre, &mut caps);
                let _ = HidD_FreePreparsedData(pre);
                // 64 bytes in is USB; Bluetooth reports are longer.
                if caps.UsagePage == 1 && caps.Usage == 5 && caps.InputReportByteLength == 64 {
                    hit = Some(Found { path: path.clone(), output_len: caps.OutputReportByteLength as usize });
                }
            }
            let _ = CloseHandle(h);
        }
        if hit.is_some() {
            return hit;
        }
    }
    None
}

struct Pad {
    reader: HANDLE,
    writer: HANDLE,
    output_len: usize,
}
unsafe impl Send for Pad {}

impl Controller for Pad {
    fn read(&mut self) -> std::result::Result<Input, String> {
        let mut buf = [0u8; 64];
        loop {
            let mut n = 0;
            unsafe { ReadFile(self.reader, Some(&mut buf), Some(&mut n), None) }.map_err(|e| e.to_string())?;
            if let Some(i) = report::parse(&buf[..n as usize]) {
                return Ok(i);
            }
        }
    }
    fn write(&mut self, out: &Out) -> std::result::Result<(), String> {
        let mut buf = out.bytes().to_vec();
        buf.resize(self.output_len.max(48), 0);
        unsafe { WriteFile(self.writer, Some(&buf), None, None) }.map_err(|e| e.to_string())
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.reader);
            let _ = CloseHandle(self.writer);
        }
    }
}

pub fn connect() -> Option<Box<dyn Controller>> {
    let f = find()?;
    let reader = open(&f.path, GENERIC_READ.0).ok()?;
    unsafe {
        let _ = HidD_SetNumInputBuffers(reader, 512);
    }
    let Ok(writer) = open(&f.path, GENERIC_READ.0 | GENERIC_WRITE.0) else {
        unsafe {
            let _ = CloseHandle(reader);
        }
        return None;
    };
    Some(Box::new(Pad { reader, writer, output_len: f.output_len }))
}

/// Find the controller afresh and send trigger-off. Used on exit and by the watchdog.
pub fn release() -> bool {
    let Some(f) = find() else { return false };
    let Ok(h) = open(&f.path, GENERIC_READ.0 | GENERIC_WRITE.0) else { return false };
    let out = Out { tag: TAG | 0xFFFF, left: OFF, right: OFF, ..Out::released() };
    let mut buf = out.bytes().to_vec();
    buf.resize(f.output_len.max(48), 0);
    let ok = unsafe { WriteFile(h, Some(&buf), None, None) }.is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    ok
}

// ---------- Exit and crashes ----------

/// Start a hidden copy of this program that releases the triggers when we end, however we end.
pub fn start_watchdog() {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().unwrap();
    let _ = std::process::Command::new(exe)
        .args(["--watchdog", &std::process::id().to_string()])
        .creation_flags(0x0800_0000) // no window, so closing ours doesn't close it
        .spawn();
}

pub fn run_watchdog(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
        }
    }
    release();
}

unsafe extern "system" fn on_close(_kind: u32) -> BOOL {
    release();
    std::process::exit(0)
}

pub fn console_setup() {
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(on_close), true);
        // Clicking a console window normally freezes the program. Turn that off.
        if let Ok(h) = GetStdHandle(STD_INPUT_HANDLE) {
            let mut mode = CONSOLE_MODE(0);
            if GetConsoleMode(h, &mut mode).is_ok() {
                let _ = SetConsoleMode(h, CONSOLE_MODE(mode.0 & !0x0040 | 0x0080));
            }
        }
    }
}

pub fn open_browser(url: &str) {
    let _ = std::process::Command::new("cmd").args(["/c", "start", "", url]).spawn();
}

// ---------- ACE ----------

struct Page {
    h: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Page {
    fn open(name: &str) -> Option<Page> {
        let n = wide(name);
        unsafe {
            let h = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(n.as_ptr())).ok()?;
            let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
            if view.Value.is_null() {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Page { h, view })
        }
    }
    fn u32(&self, offset: usize) -> u32 {
        unsafe { (self.view.Value as *const u8).add(offset).cast::<u32>().read_volatile() }
    }
    fn f32(&self, offset: usize) -> f32 {
        f32::from_bits(self.u32(offset))
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.h);
        }
    }
}

/// ACE's physics and graphics pages. Offsets from the telemetry research (issue #2) and recordings (#7).
pub struct Ace {
    physics: Page,
    graphics: Page,
}

impl Ace {
    pub fn open() -> Option<Ace> {
        Some(Ace { physics: Page::open("Local\\acevo_pmf_physics")?, graphics: Page::open("Local\\acevo_pmf_graphics")? })
    }
    pub fn read(&self) -> Frame {
        let p = &self.physics;
        loop {
            let before = p.u32(0);
            let f = Frame {
                packet: before,
                status: self.graphics.u32(4),
                gas: p.f32(4),
                brake: p.f32(8),
                gear: p.u32(16) as i32,
                speed_kmh: p.f32(28),
                rpm: p.u32(20) as i32 as f32,
                // An electric car (engine_type 1) gets no engine build.
                max_rpm: if self.graphics.u32(2416) & 0xFF == 1 { 0.0 } else { p.u32(588) as i32 as f32 },
                angle: std::array::from_fn(|i| p.f32(656 + 4 * i)),
                acc_g: std::array::from_fn(|i| p.f32(44 + 4 * i)),
                suspension: std::array::from_fn(|i| p.f32(184 + 4 * i)),
                tc: p.f32(204) > 0.5,
                velocity: [p.f32(568), p.f32(576)],
                abs: p.f32(252) > 0.5,
                slip: std::array::from_fn(|i| p.f32(640 + 4 * i)),
                vib: std::array::from_fn(|i| p.f32(784 + 4 * i)),
            };
            // A copy taken while ACE was writing; about 1 in 5,000. Try again.
            if p.u32(0) == before {
                return f;
            }
        }
    }
}

/// Looks at ACE about every 4 ms, as the app will (ADR 0001), and keeps the live scene and trigger
/// telemetry up to date. About one physics frame in four is never seen.
pub fn telemetry_loop() {
    unsafe {
        windows::Win32::Media::timeBeginPeriod(1);
    }
    let a = crate::app();
    let mut ace: Option<Ace> = None;
    let mut derive = Derive::default();
    let (mut packet, mut changed, mut retry) = (0u32, Instant::now(), Instant::now() - Duration::from_secs(10));
    let set = |status: &str, tele: Option<crate::feel::Telemetry>, d: &Derive| {
        let mut l = a.live.lock().unwrap();
        (l.status, l.tele, l.scene, l.limit) = (status.into(), tele, d.scene, d.limit.0);
        (l.surface, l.change) = (d.surface(), d.change());
    };
    loop {
        std::thread::sleep(Duration::from_millis(3)); // plus up to 1 ms of timer slack
        if ace.is_none() {
            if retry.elapsed() < Duration::from_secs(1) {
                continue;
            }
            retry = Instant::now();
            ace = Ace::open();
            changed = Instant::now();
            if ace.is_none() {
                derive.quiet();
                set("waiting for ACE", None, &derive);
                continue;
            }
        }
        let f = ace.as_ref().unwrap().read();
        let fresh = f.packet != packet;
        if fresh {
            (packet, changed) = (f.packet, Instant::now());
            if f.status == 2 {
                {
                    let s = a.settings.lock().unwrap();
                    derive.learn = s.learn_limit;
                    if !s.learn_limit {
                        derive.limit.0 = s.limit_deg;
                    }
                }
                derive.update(&f);
            }
        }
        let still = changed.elapsed();
        // A force-closed ACE leaves its pages open and frozen. Let go of them, so they can close.
        if still > Duration::from_secs(3) {
            ace = None;
            derive.quiet();
            set("ACE stopped sending", None, &derive);
            continue;
        }
        let status = match f.status {
            2 if still < Duration::from_millis(150) => "live",
            2 => "ACE stalled",
            3 => "ACE paused",
            _ => "ACE not driving",
        };
        if status != "live" {
            derive.quiet();
        }
        if fresh || status != "live" {
            set(status, (status == "live").then(|| f.telemetry()), &derive);
        }
    }
}

/// The audio thread: tell Windows it's time-critical audio, and sleep in 1 ms steps.
pub fn realtime_thread() {
    unsafe {
        windows::Win32::Media::timeBeginPeriod(1);
        let mut task = 0u32;
        let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
    }
}

// ---------- Speech ----------

/// Speaks in the background, so the driver hears which preset is active while ACE is full screen.
pub fn speaker() -> mpsc::Sender<String> {
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || unsafe {
        const SP_VOICE: GUID = GUID::from_u128(0x96749377_3391_11D2_9EE3_00C04F797396);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let voice: Option<ISpVoice> = CoCreateInstance(&SP_VOICE, None, CLSCTX_ALL).ok();
        for text in rx {
            if let Some(v) = &voice {
                let t = wide(&text);
                // Purge anything still being spoken, so quick presses don't queue up.
                let _ = v.Speak(PCWSTR(t.as_ptr()), 3, None); // async, purge before speaking
            }
        }
    });
    tx
}
