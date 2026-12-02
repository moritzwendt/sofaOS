//! PlayStation-Controller (DualSense, DualSense Edge, DualShock 4) direkt über HID – USB und Bluetooth.
//! XInput kennt nur Xbox-Controller; Sony-Controller meldet Windows als normales HID-Gerät.
//! Ein eigener Lese-Thread pro Controller hält immer den neuesten Zustand bereit.

use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::core::PCWSTR;

/// Rohzustand im DualShock-4-Schema (gilt für alle Sony-Berichte nach dem Auspacken)
#[derive(Clone, Copy, Default)]
pub struct Snap {
    pub lx: u8,
    pub ly: u8,
    pub rx: u8,
    pub ry: u8,
    /// Bits 0–3: Steuerkreuz (0 = oben … 7 = oben links, 8 = nichts), 4 □, 5 ✕, 6 ○, 7 △
    pub b0: u8,
    /// 0 L1, 1 R1, 2 L2, 3 R2, 4 Create/Share, 5 Options, 6 L3, 7 R3
    pub b1: u8,
    /// 0 PS, 1 Touchpad
    pub b2: u8,
    /// Akku in Prozent, falls der Bericht ihn enthält
    pub battery: Option<u8>,
}

pub struct Sony {
    pub name: &'static str,
    pub state: Arc<Mutex<Option<Snap>>>,
    pub alive: Arc<AtomicBool>,
}

const MODELS: [(u16, &str, bool); 5] = [
    (0x0CE6, "DualSense", true),
    (0x0DF2, "DualSense Edge", true),
    (0x05C4, "DualShock 4", false),
    (0x09CC, "DualShock 4", false),
    (0x0BA0, "DualShock 4", false),
];

fn hid_paths() -> Vec<Vec<u16>> {
    let mut out = vec![];
    unsafe {
        let guid = HidD_GetHidGuid();
        let Ok(set) = SetupDiGetClassDevsW(Some(&guid), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) else { return out };
        let mut i = 0;
        loop {
            let mut data = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(set, None, &guid, i, &mut data).is_err() {
                break;
            }
            i += 1;
            let mut need = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(set, &data, None, 0, Some(&mut need), None);
            if need < 8 {
                continue;
            }
            // Puffer mit passender Ausrichtung; cbSize ist die Größe der festen Struktur (8 auf x64)
            let mut buf = vec![0u64; (need as usize).div_ceil(8)];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &data, Some(detail), need, None, None).is_ok() {
                let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
                let mut v = vec![];
                let mut k = 0;
                while *p.add(k) != 0 { v.push(*p.add(k)); k += 1; }
                v.push(0);
                out.push(v);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

fn open(path: &[u16]) -> Option<HANDLE> {
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        CreateFileW(PCWSTR(path.as_ptr()), GENERIC_READ.0 | GENERIC_WRITE.0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)
            .or_else(|_| CreateFileW(PCWSTR(path.as_ptr()), GENERIC_READ.0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None))
            .ok()
    }
}

fn parse(r: &[u8], dualsense: bool, bluetooth: bool) -> Option<Snap> {
    // Statusbyte: Bits 0–3 Ladestand (0–10), Bits 4–7 Ladezustand (0 Akku, 1 lädt, 2 voll)
    let pct = |b: u8| match b >> 4 { 2 => 100, _ => ((b & 0x0F) as u16 * 10 + 5).min(100) as u8 };
    if std::env::var_os("SOFAOS_HIDDUMP").is_some() {
        eprintln!("HID {:02X?} … status54={:02X?}", &r[..r.len().min(12)], r.get(54));
    }
    // DualShock-4-Schema ab Offset o: Sticks o..o+3, Tasten o+4..o+6
    let simple = |o: usize| (r.len() > o + 6).then(|| Snap { lx: r[o], ly: r[o + 1], rx: r[o + 2], ry: r[o + 3], b0: r[o + 4], b1: r[o + 5], b2: r[o + 6], battery: None });
    match (*r.first()?, dualsense) {
        // DualSense per USB: Sticks 1–4, Trigger 5–6, Zähler 7, Tasten 8–10, Akku 53
        (0x01, true) if !bluetooth => (r.len() > 10).then(|| Snap { lx: r[1], ly: r[2], rx: r[3], ry: r[4], b0: r[8], b1: r[9], b2: r[10], battery: r.get(53).map(|b| pct(*b)) }),
        // DualSense per Bluetooth, erweiterter Bericht: wie USB, ein Byte versetzt
        (0x31, true) => (r.len() > 11).then(|| Snap { lx: r[2], ly: r[3], rx: r[4], ry: r[5], b0: r[9], b1: r[10], b2: r[11], battery: r.get(54).map(|b| pct(*b)) }),
        // einfacher Bericht (DualShock 4 USB/Bluetooth, DualSense Bluetooth vor der Umschaltung)
        (0x01, _) => simple(1),
        // DualShock 4 per Bluetooth, erweiterter Bericht
        (0x11, false) => simple(3),
        _ => None,
    }
}

/// Ersten angeschlossenen Sony-Controller öffnen und einen Lese-Thread starten.
pub fn find() -> Option<Sony> {
    for path in hid_paths() {
        let Some(h) = open(&path) else { continue };
        let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        let ok = unsafe { HidD_GetAttributes(h, &mut a) } != 0;
        let model = MODELS.iter().find(|m| ok && a.VendorID == 0x054C && m.0 == a.ProductID);
        let Some(&(_, name, dualsense)) = model else {
            unsafe { let _ = CloseHandle(h); }
            continue;
        };
        let bluetooth = String::from_utf16_lossy(&path).to_lowercase().contains("00001124-0000-1000-8000-00805f9b34fb");
        // Kalibrierung lesen schaltet per Bluetooth auf die erweiterten Berichte um
        let mut f = [0u8; 64];
        f[0] = if dualsense { 0x05 } else { 0x02 };
        unsafe { HidD_GetFeature(h, f.as_mut_ptr() as *mut _, if dualsense { 41 } else { 37 }); }

        let state = Arc::new(Mutex::new(None));
        let alive = Arc::new(AtomicBool::new(true));
        let (st, al) = (state.clone(), alive.clone());
        let raw = h.0 as isize;
        thread::spawn(move || {
            let h = HANDLE(raw as *mut _);
            let mut buf = [0u8; 128];
            loop {
                let mut n = 0u32;
                if unsafe { ReadFile(h, Some(&mut buf), Some(&mut n), None) }.is_err() {
                    break;
                }
                if let Some(s) = parse(&buf[..n as usize], dualsense, bluetooth) {
                    if let Ok(mut g) = st.lock() { *g = Some(s); }
                }
            }
            al.store(false, Ordering::SeqCst);
            unsafe { let _ = CloseHandle(h); }
        });
        return Some(Sony { name, state, alive });
    }
    None
}
