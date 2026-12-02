//! Windows-Systemfunktionen: Energie, Lautstärke, Medientasten, Arbeitsspeicher, Uhrzeit, Registry.

use std::os::windows::process::CommandExt;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::core::{HSTRING, PCWSTR};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn lock() {
    unsafe { let _ = LockWorkStation(); }
}

pub fn sleep() {
    unsafe { windows::Win32::System::Power::SetSuspendState(0, 0, 0); }
}

pub fn shutdown(restart: bool) {
    let _ = std::process::Command::new("shutdown")
        .args([if restart { "/r" } else { "/s" }, "/t", "0"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Medientaste senden (Spotify & Co. reagieren systemweit darauf).
pub fn media_key(vk: VIRTUAL_KEY) {
    let mk = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    let inputs = [mk(KEYBD_EVENT_FLAGS(0)), mk(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32); }
}
pub fn play_pause() { media_key(VK_MEDIA_PLAY_PAUSE); }
pub fn next_track() { media_key(VK_MEDIA_NEXT_TRACK); }
pub fn prev_track() { media_key(VK_MEDIA_PREV_TRACK); }

fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

/// Systemlautstärke 0..=100
pub fn volume() -> Option<i32> {
    let v = endpoint()?;
    unsafe { v.GetMasterVolumeLevelScalar().ok().map(|f| (f * 100.0).round() as i32) }
}

pub fn set_volume(pct: i32) {
    if let Some(v) = endpoint() {
        unsafe { let _ = v.SetMasterVolumeLevelScalar(pct.clamp(0, 100) as f32 / 100.0, std::ptr::null()); }
    }
}

/// Arbeitsspeicher (Working Set) dieses Prozesses in MB
pub fn memory_mb() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    unsafe {
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb).as_bool() {
            return c.WorkingSetSize as f64 / (1024.0 * 1024.0);
        }
    }
    0.0
}

/// Speicher an Windows zurückgeben, solange ein Spiel läuft (Seiten kommen bei Bedarf zurück).
pub fn trim_memory() {
    unsafe { let _ = K32EmptyWorkingSet(GetCurrentProcess()); }
}

/// „20:47“
pub fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

pub fn reg_string(sub: &str, value: &str) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(sub), &HSTRING::from(value), RRF_RT_REG_SZ,
            None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size))
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

pub fn reg_dword(sub: &str, value: &str) -> Option<u32> {
    let mut v = 0u32;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(sub), &HSTRING::from(value), RRF_RT_REG_DWORD,
            None, Some(&mut v as *mut u32 as *mut _), Some(&mut size))
    };
    (r == ERROR_SUCCESS).then_some(v)
}

#[allow(dead_code)]
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[allow(dead_code)]
pub fn pcwstr(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}
