//! Tonausgabe umschalten (Fernseher-Lautsprecher, Headset, Soundbar …): Liste der aktiven Wiedergabegeräte und
//! „Standardgerät setzen“. Windows hat dafür keine offizielle Schnittstelle – das tut seit Vista die interne
//! IPolicyConfig (dieselbe, die die Systemsteuerung und Werkzeuge wie EarTrumpet benutzen). Schlägt sie fehl,
//! bleibt einfach alles, wie es war.

// IPolicyConfig behält die Namen aus Windows (GetMixFormat …)
#![allow(non_snake_case)]

#[allow(unused_imports)]
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR, PWSTR};
#[allow(unused_imports)]
use windows_core as _;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED, STGM_READ};

#[derive(Clone, Debug, PartialEq)]
pub struct Device { pub id: String, pub name: String }

/// PKEY_Device_FriendlyName („Lautsprecher (Realtek)“, „SAMSUNG (NVIDIA High Definition Audio)“)
const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// Reihenfolge der Methoden zählt (Vtable) – nur SetDefaultEndpoint wird benutzt
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self, id: PCWSTR, fmt: *mut *mut core::ffi::c_void) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, default: i32, fmt: *mut *mut core::ffi::c_void) -> HRESULT;
    fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, a: *mut core::ffi::c_void, b: *mut core::ffi::c_void) -> HRESULT;
    fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
    fn GetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    fn SetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    fn GetPropertyValue(&self, id: PCWSTR, key: *const core::ffi::c_void, v: *mut core::ffi::c_void) -> HRESULT;
    fn SetPropertyValue(&self, id: PCWSTR, key: *const core::ffi::c_void, v: *mut core::ffi::c_void) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
}

fn take(p: PWSTR) -> String {
    if p.is_null() { return String::new(); }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)); }
    s
}

fn enumerator() -> Option<IMMDeviceEnumerator> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
    }
}

/// Aktive Wiedergabegeräte
pub fn outputs() -> Vec<Device> {
    let Some(e) = enumerator() else { return vec![] };
    let mut out = vec![];
    unsafe {
        let Ok(list) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return out };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(d) = list.Item(i) else { continue };
            let id = take(d.GetId().unwrap_or(PWSTR::null()));
            if id.is_empty() { continue; }
            let name = d.OpenPropertyStore(STGM_READ).ok()
                .and_then(|ps| ps.GetValue(&FRIENDLY_NAME).ok())
                .and_then(|v| PropVariantToStringAlloc(&v).ok())
                .map(take)
                .unwrap_or_else(|| "Unbekanntes Gerät".into());
            out.push(Device { id, name });
        }
    }
    out
}

/// Id des aktuellen Standardgeräts
pub fn default_id() -> Option<String> {
    let e = enumerator()?;
    unsafe { e.GetDefaultAudioEndpoint(eRender, eConsole).ok().map(|d| take(d.GetId().unwrap_or(PWSTR::null()))) }
}

/// Gerät für alles zum Standard machen (Wiedergabe, Kommunikation)
pub fn set_default(id: &str) -> bool {
    if crate::launch::dry() { return true; }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(pc) = CoCreateInstance::<_, IPolicyConfig>(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) else { return false };
        let w: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        // eConsole, eMultimedia, eCommunications
        (0..3).all(|role| pc.SetDefaultEndpoint(PCWSTR(w.as_ptr()), role).is_ok())
    }
}

/// Kurzer Name für die Anzeige: „Lautsprecher (Realtek(R) Audio)“ → „Lautsprecher“, „SAMSUNG (NVIDIA …)“ → „SAMSUNG“
pub fn short(name: &str) -> String {
    let n = name.split(" (").next().unwrap_or(name).trim();
    if n.is_empty() { name.to_string() } else { n.to_string() }
}

// ---------------- In SofaOS: Lautstärke mit L2/R2, Tonausgabe in den Einstellungen ----------------

use crate::app::{App, View};
use crate::sound::Sfx;
use slint::{ComponentHandle, TimerMode};
use std::time::Duration;

impl App {
    /// L2/R2 in SofaOS (und im Umschalter, also auch über Spielen): Systemlautstärke in 4er-Schritten,
    /// oben erscheint kurz die Anzeige. In der Vorschau bleibt die echte Lautstärke unberührt.
    pub fn volume_step(&mut self, d: i32) {
        let dry = crate::launch::dry();
        let cur = if dry { self.osd_volume } else { crate::system::volume().unwrap_or(self.osd_volume) };
        let n = (((cur as f32 / 4.0).round() as i32) + d).clamp(0, 25) * 4;
        if !dry && n != cur { crate::system::set_volume(n); }
        self.osd_volume = n;
        self.ui.set_toast_shown(false);
        self.ui.set_volume(n);
        self.ui.set_volume_shown(true);
        let w = self.ui.as_weak();
        self.volume_timer.start(TimerMode::SingleShot, Duration::from_millis(1600), move || {
            if let Some(ui) = w.upgrade() { ui.set_volume_shown(false); }
        });
        // der Schritt klingt schon in der neuen Lautstärke
        self.sfx(if n == cur { Sfx::Edge } else { Sfx::Move });
        if self.view == View::Settings { self.sync_settings(); }
    }

    /// Wiedergabegeräte neu einlesen (beim Öffnen der Einstellungen)
    pub(crate) fn refresh_outputs(&mut self) {
        self.outputs = outputs();
        self.output_id = default_id().unwrap_or_default();
    }

    /// Namen für die Auswahl: kurz, außer zwei Geräte hießen dann gleich
    pub(crate) fn output_names(&self) -> Vec<String> {
        let short: Vec<String> = self.outputs.iter().map(|d| short(&d.name)).collect();
        short.iter().enumerate()
            .map(|(i, s)| if short.iter().filter(|x| *x == s).count() > 1 { self.outputs[i].name.clone() } else { s.clone() })
            .collect()
    }

    /// Gerät `i` zum Standard machen (gilt sofort für alle Programme)
    pub(crate) fn output_pick(&mut self, i: usize) {
        let Some(dev) = self.outputs.get(i).cloned() else { return };
        let name = self.output_names().get(i).cloned().unwrap_or_default();
        if set_default(&dev.id) {
            crate::log::line(&format!("Tonausgabe: {}", dev.name));
            self.output_id = dev.id;
            self.toast(&format!("Ton über {name}"));
        } else {
            self.toast("Die Tonausgabe ließ sich nicht umschalten");
        }
    }
}
