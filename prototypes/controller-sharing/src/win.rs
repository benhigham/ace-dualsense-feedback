//! Windows calls: HID, shared memory, processes, speech. Plus a simulated controller.

use crate::report::*;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Speech::ISpVoice;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::core::*;

static START: OnceLock<Instant> = OnceLock::new();
pub fn now() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

pub fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}:{:02}.{:03}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

pub fn stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// ---------- HID ----------

pub struct Found {
    pub path: String,
    pub product: u16,
    pub input_len: usize,
    pub output_len: usize,
    pub chain: Vec<String>, // device instance IDs, from the controller up towards the PC
}

fn device_paths() -> Vec<(String, u32)> {
    let mut found = vec![];
    unsafe {
        let guid = HidD_GetHidGuid();
        let Ok(set) =
            SetupDiGetClassDevsW(Some(&guid), None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)
        else {
            return found;
        };
        for index in 0.. {
            let mut iface = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(set, None, &guid, index, &mut iface).is_err() {
                break;
            }
            let mut buf = [0u64; 256];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut info = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            let size = size_of_val(&buf) as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &iface,
                Some(detail),
                size,
                None,
                Some(&mut info),
            )
            .is_ok()
            {
                let path = PCWSTR(&raw const (*detail).DevicePath as *const u16);
                found.push((path.to_string().unwrap_or_default(), info.DevInst));
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    found
}

fn parents(mut inst: u32) -> Vec<String> {
    let mut chain = vec![];
    for _ in 0..4 {
        let mut buf = [0u16; 256];
        unsafe {
            if CM_Get_Device_IDW(inst, &mut buf, 0) != CR_SUCCESS {
                break;
            }
            let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
            chain.push(String::from_utf16_lossy(&buf[..end]));
            let mut up = 0;
            if CM_Get_Parent(&mut up, inst, 0) != CR_SUCCESS {
                break;
            }
            inst = up;
        }
    }
    chain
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

pub fn find() -> Vec<Found> {
    let mut out = vec![];
    for (path, inst) in device_paths() {
        // Access 0 is enough to query a device, even one held exclusively by another program.
        let Ok(h) = open(&path, 0) else { continue };
        unsafe {
            let mut attr = HIDD_ATTRIBUTES {
                Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            let sony = HidD_GetAttributes(h, &mut attr) != 0
                && attr.VendorID == 0x054C
                && [0x0CE6, 0x0DF2].contains(&attr.ProductID);
            let mut pre = PHIDP_PREPARSED_DATA::default();
            if sony && HidD_GetPreparsedData(h, &mut pre) != 0 {
                let mut caps = HIDP_CAPS::default();
                let _ = HidP_GetCaps(pre, &mut caps);
                let _ = HidD_FreePreparsedData(pre);
                if caps.UsagePage == 1 && caps.Usage == 5 {
                    out.push(Found {
                        path,
                        product: attr.ProductID,
                        input_len: caps.InputReportByteLength as usize,
                        output_len: caps.OutputReportByteLength as usize,
                        chain: parents(inst),
                    });
                }
            }
            let _ = CloseHandle(h);
        }
    }
    out
}

/// One open handle. Each reader and writer opens its own, as separate programs would.
pub enum Pad {
    Real { h: HANDLE, output_len: usize },
    Sim(Arc<Mutex<Sim>>),
}
unsafe impl Send for Pad {}
unsafe impl Sync for Pad {}

impl Pad {
    pub fn reader(path: &str) -> Result<Pad> {
        let h = open(path, GENERIC_READ.0)?;
        unsafe { HidD_SetNumInputBuffers(h, 512) };
        Ok(Pad::Real { h, output_len: 0 })
    }
    pub fn writer(path: &str, output_len: usize) -> Result<Pad> {
        Ok(Pad::Real { h: open(path, GENERIC_READ.0 | GENERIC_WRITE.0)?, output_len })
    }
    pub fn read(&self, buf: &mut [u8; 64]) -> Result<usize> {
        match self {
            Pad::Real { h, .. } => {
                let mut n = 0;
                unsafe { ReadFile(*h, Some(buf), Some(&mut n), None)? };
                Ok(n as usize)
            }
            Pad::Sim(s) => {
                std::thread::sleep(Duration::from_millis(4));
                s.lock().unwrap().input(buf);
                Ok(64)
            }
        }
    }
    pub fn write(&self, out: &Out) -> Result<()> {
        match self {
            Pad::Real { h, output_len } => {
                let mut buf = out.bytes().to_vec();
                buf.resize((*output_len).max(48), 0);
                unsafe { WriteFile(*h, Some(&buf), None, None) }
            }
            Pad::Sim(s) => {
                s.lock().unwrap().output(out);
                Ok(())
            }
        }
    }
    /// Firmware version, from feature report 0x20.
    pub fn firmware(&self) -> Option<u16> {
        let Pad::Real { h, .. } = self else { return Some(0x0630) };
        let mut b = [0u8; 64];
        b[0] = 0x20;
        let ok = unsafe { HidD_GetFeature(*h, b.as_mut_ptr() as _, 64) };
        (ok != 0).then(|| u16::from_le_bytes([b[44], b[45]]))
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        if let Pad::Real { h, .. } = self {
            let _ = unsafe { CloseHandle(*h) };
        }
    }
}

/// A stand-in controller for checking this program without hardware. It assumes SDL is right that
/// a report without rumble flags stops rumble, so its answers mean nothing about the real one.
#[derive(Default)]
pub struct Sim {
    seq: u8,
    effect: u8,
    echo: u32,
    rumble: bool,
    noise: u32,
}

impl Sim {
    fn input(&mut self, b: &mut [u8; 64]) {
        b.fill(0);
        self.seq = self.seq.wrapping_add(1);
        b[0] = 1;
        b[7] = self.seq;
        let size = if self.rumble { 2000 } else { 20 };
        for axis in 0..3 {
            self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = ((self.noise >> 16) % size) as i16;
            b[22 + axis * 2..24 + axis * 2].copy_from_slice(&v.to_le_bytes());
        }
        b[28..32].copy_from_slice(&((now() * 3) as u32).to_le_bytes());
        b[44..48].copy_from_slice(&self.echo.to_le_bytes());
        b[48] = self.effect;
    }
    fn output(&mut self, o: &Out) {
        self.echo = o.tag;
        if o.flags0 & 0x04 != 0 {
            self.effect = self.effect & 0xF0 | effect_id(&o.right);
        }
        if o.flags0 & 0x08 != 0 {
            self.effect = self.effect & 0x0F | effect_id(&o.left) << 4;
        }
        self.rumble = (o.flags0 & 0x03 != 0 || o.flags2 & 0x04 != 0)
            && (if o.flags0 & 0x02 != 0 { o.motors != (0, 0) } else { self.rumble });
    }
}

// ---------- ACE ----------

pub struct Ace {
    h: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Ace {
    pub fn open() -> Option<Ace> {
        unsafe {
            let h = OpenFileMappingW(FILE_MAP_READ.0, false, w!("Local\\acevo_pmf_physics")).ok()?;
            let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
            if view.Value.is_null() {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Ace { h, view })
        }
    }
    /// Frame counter, gas, brake.
    pub fn read(&self) -> (i32, f32, f32) {
        let p = self.view.Value as *const u32;
        unsafe {
            (
                p.read_volatile() as i32,
                f32::from_bits(p.add(1).read_volatile()),
                f32::from_bits(p.add(2).read_volatile()),
            )
        }
    }
}

impl Drop for Ace {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.h);
        }
    }
}

// ---------- What else is running ----------

fn processes() -> Vec<String> {
    let mut names = vec![];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return names };
        let mut e =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            names.push(String::from_utf16_lossy(&e.szExeFile[..end]));
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    names
}

/// Running programs and services that might touch the controller.
pub fn suspects() -> String {
    const WATCH: [&str; 14] = [
        "steam.exe", "assettocorsa", "dsx", "dualsense", "raceelement", "race element", "ds4windows",
        "rewasd", "gameinput", "xbox", "gamebar", "gameoverlayui", "joyshock", "playstation",
    ];
    let mut seen: Vec<String> = processes()
        .into_iter()
        .filter(|p| WATCH.iter().any(|w| p.to_lowercase().contains(w)))
        .collect();
    seen.sort();
    seen.dedup();
    let services: Vec<_> = [
        "XboxService", "XboxGipSvc", "GameInputSvc", "GameInputRedistService", "HidHide", "ViGEmBus",
    ]
    .into_iter()
    .filter_map(|s| {
        let o = std::process::Command::new("sc").args(["query", s]).output().ok()?;
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        let state = if text.contains("RUNNING") {
            "running"
        } else if text.contains("STATE") {
            "stopped"
        } else {
            return None;
        };
        Some(format!("{s} {state}"))
    })
    .collect();
    format!("programs [{}], services [{}]", seen.join(", "), services.join(", "))
}

pub fn wait_for_exit(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
        }
    }
}

// ---------- Speech ----------

/// Speaks in the background, so instructions reach the driver while the game is full screen.
pub fn speaker() -> mpsc::Sender<String> {
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || unsafe {
        const SP_VOICE: GUID = GUID::from_u128(0x96749377_3391_11D2_9EE3_00C04F797396);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let voice: Option<ISpVoice> = CoCreateInstance(&SP_VOICE, None, CLSCTX_ALL).ok();
        if voice.is_none() {
            println!("  (no speech available; watch this window instead)");
        }
        for text in rx {
            if let Some(v) = &voice {
                let t = wide(&text);
                let _ = v.Speak(PCWSTR(t.as_ptr()), 0, None);
            }
        }
    });
    tx
}
